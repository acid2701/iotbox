use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LcdOutput {
    pub lines: [String; 2],
    pub backlight: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OledOutput {
    pub on: bool,
    pub inverted: bool,
    pub fb_base64: String,
}

/// Decoder PCF8574 (I2C 0x27 / 0x3F) -> HD44780 16x2 4-bit mode.
#[derive(Clone, Debug)]
pub struct Lcd1602Decoder {
    ddram: [u8; 80],
    cursor: usize,
    high_nibble: Option<u8>,
    last_en: bool,
    pub backlight: bool,
    four_bit_mode: bool,
}

impl Default for Lcd1602Decoder {
    fn default() -> Self {
        Self {
            ddram: [b' '; 80],
            cursor: 0,
            high_nibble: None,
            last_en: false,
            backlight: true,
            four_bit_mode: true,
        }
    }
}

impl Lcd1602Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn write_i2c_byte(&mut self, byte: u8) {
        self.backlight = (byte & 0x08) != 0;
        let en = (byte & 0x04) != 0;
        let rw = (byte & 0x02) != 0;
        let rs = (byte & 0x01) != 0;
        let nibble = (byte >> 4) & 0x0F;

        // Latch terjadi pada transisi turun pin EN (1 -> 0)
        if self.last_en && !en && !rw {
            if !self.four_bit_mode {
                if !rs && nibble == 0x02 {
                    self.four_bit_mode = true;
                }
            } else if let Some(hi) = self.high_nibble.take() {
                let value = (hi << 4) | nibble;
                if rs {
                    self.write_data(value);
                } else {
                    self.write_cmd(value);
                }
            } else {
                // Sequence init 0x03 tetap diabaikan sebagai nibble atas
                self.high_nibble = Some(nibble);
            }
        }
        self.last_en = en;
    }

    fn write_cmd(&mut self, cmd: u8) {
        if cmd == 0x01 {
            self.ddram = [b' '; 80];
            self.cursor = 0;
        } else if cmd == 0x02 || cmd == 0x03 {
            self.cursor = 0;
        } else if (cmd & 0xF0) == 0x20 {
            self.four_bit_mode = true;
        } else if (cmd & 0xF0) == 0x30 {
            // Reset nibble saat inisialisasi HD44780
            self.high_nibble = None;
        } else if (cmd & 0x80) != 0 {
            let addr = (cmd & 0x7F) as usize;
            self.cursor = if addr >= 0x40 {
                (40 + (addr - 0x40)).min(79)
            } else {
                addr.min(39)
            };
        }
    }

    fn write_data(&mut self, ch: u8) {
        let printable = if (0x20..=0x7E).contains(&ch) { ch } else { b' ' };
        if self.cursor < 80 {
            self.ddram[self.cursor] = printable;
        }
        self.cursor = (self.cursor + 1) % 80;
    }

    pub fn output(&self) -> LcdOutput {
        let row0 = String::from_utf8_lossy(&self.ddram[0..16]).into_owned();
        let row1 = String::from_utf8_lossy(&self.ddram[40..56]).into_owned();
        LcdOutput {
            lines: [row0, row1],
            backlight: self.backlight,
        }
    }
}

/// Decoder OLED SSD1306 128x64 I2C (0x3C / 0x3D).
#[derive(Clone, Debug)]
pub struct Ssd1306Decoder {
    gddram: [u8; 1024],
    pub on: bool,
    pub inverted: bool,
    addr_mode: u8, // 0=horiz, 1=vert, 2=page
    col_start: usize,
    col_end: usize,
    page_start: usize,
    page_end: usize,
    col: usize,
    page: usize,
    cmd_queue: [u8; 3],
    cmd_need: usize,
    cmd_len: usize,
    cmd_op: u8,
    pub dirty: bool,
    cached_b64: String,
}

impl Default for Ssd1306Decoder {
    fn default() -> Self {
        Self {
            gddram: [0u8; 1024],
            on: false,
            inverted: false,
            addr_mode: 0,
            col_start: 0,
            col_end: 127,
            page_start: 0,
            page_end: 7,
            col: 0,
            page: 0,
            cmd_queue: [0; 3],
            cmd_need: 0,
            cmd_len: 0,
            cmd_op: 0,
            dirty: false,
            cached_b64: String::new(),
        }
    }
}

impl Ssd1306Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn write_transaction(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut i = 0usize;
        while i < bytes.len() {
            let ctrl = bytes[i];
            i += 1;
            let is_data = (ctrl & 0x40) != 0;
            let cont = (ctrl & 0x80) != 0;
            if is_data {
                while i < bytes.len() {
                    self.write_data(bytes[i]);
                    i += 1;
                    if cont {
                        break;
                    }
                }
            } else {
                while i < bytes.len() {
                    self.write_cmd(bytes[i]);
                    i += 1;
                    if cont {
                        break;
                    }
                }
            }
        }
    }

    fn write_cmd(&mut self, b: u8) {
        if self.cmd_need > 0 {
            if self.cmd_len < self.cmd_queue.len() {
                self.cmd_queue[self.cmd_len] = b;
                self.cmd_len += 1;
            }
            if self.cmd_len >= self.cmd_need {
                self.finish_multi_cmd();
            }
            return;
        }
        match b {
            0xAE => self.on = false,
            0xAF => self.on = true,
            0xA6 => self.inverted = false,
            0xA7 => self.inverted = true,
            0x20 | 0x81 | 0x8D | 0xA8 | 0xD3 | 0xD5 | 0xD9 | 0xDA | 0xDB => {
                self.cmd_op = b;
                self.cmd_need = 1;
                self.cmd_len = 0;
            }
            0x21 | 0x22 => {
                self.cmd_op = b;
                self.cmd_need = 2;
                self.cmd_len = 0;
            }
            0x00..=0x0F => {
                self.col = (self.col & 0xF0) | (b as usize);
            }
            0x10..=0x1F => {
                self.col = (self.col & 0x0F) | (((b & 0x0F) as usize) << 4);
            }
            0xB0..=0xB7 => {
                self.page = (b & 0x07) as usize;
            }
            _ => {}
        }
    }

    fn finish_multi_cmd(&mut self) {
        match self.cmd_op {
            0x20 => {
                self.addr_mode = self.cmd_queue[0] & 0x03;
            }
            0x21 => {
                self.col_start = (self.cmd_queue[0] as usize).min(127);
                self.col_end = (self.cmd_queue[1] as usize).min(127);
                self.col = self.col_start;
            }
            0x22 => {
                self.page_start = (self.cmd_queue[0] as usize).min(7);
                self.page_end = (self.cmd_queue[1] as usize).min(7);
                self.page = self.page_start;
            }
            _ => {}
        }
        self.cmd_need = 0;
        self.cmd_len = 0;
    }

    fn write_data(&mut self, b: u8) {
        let idx = self.page * 128 + self.col;
        if idx < self.gddram.len() && self.gddram[idx] != b {
            self.gddram[idx] = b;
            self.dirty = true;
        }
        match self.addr_mode {
            0 => {
                // Horizontal addressing
                if self.col >= self.col_end {
                    self.col = self.col_start;
                    self.page = if self.page >= self.page_end {
                        self.page_start
                    } else {
                        self.page + 1
                    };
                } else {
                    self.col += 1;
                }
            }
            1 => {
                // Vertical addressing
                if self.page >= self.page_end {
                    self.page = self.page_start;
                    self.col = if self.col >= self.col_end {
                        self.col_start
                    } else {
                        self.col + 1
                    };
                } else {
                    self.page += 1;
                }
            }
            _ => {
                // Page addressing
                self.col = if self.col >= 127 { 0 } else { self.col + 1 };
            }
        }
    }

    pub fn output(&mut self) -> OledOutput {
        if self.dirty || self.cached_b64.is_empty() {
            self.cached_b64 = base64_encode(&self.gddram);
            self.dirty = false;
        }
        OledOutput {
            on: self.on,
            inverted: self.inverted,
            fb_base64: self.cached_b64.clone(),
        }
    }
}

/// Konversi lebar pulsa Servo (544..2400 us, standar Arduino Servo.h) menjadi sudut 0..180.
pub fn servo_pulse_us_to_angle(pulse_us: f64) -> Option<f32> {
    if !(400.0..=2650.0).contains(&pulse_us) {
        return None;
    }
    let angle = ((pulse_us - 544.0) / (2400.0 - 544.0) * 180.0).clamp(0.0, 180.0);
    Some(angle as f32)
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send_4bit(dec: &mut Lcd1602Decoder, value: u8, rs: bool) {
        let flags = if rs { 0x09 } else { 0x08 }; // BL=1, RS optional
        let hi = (value & 0xF0) | flags;
        let lo = ((value & 0x0F) << 4) | flags;
        dec.write_i2c_byte(hi | 0x04);
        dec.write_i2c_byte(hi);
        dec.write_i2c_byte(lo | 0x04);
        dec.write_i2c_byte(lo);
    }

    #[test]
    fn lcd1602_decodes_two_lines() {
        let mut lcd = Lcd1602Decoder::default();
        send_4bit(&mut lcd, 0x01, false); // clear
        for ch in b"Halo IoT!" {
            send_4bit(&mut lcd, *ch, true);
        }
        send_4bit(&mut lcd, 0xC0, false); // baris ke-2
        for ch in b"Baris 2" {
            send_4bit(&mut lcd, *ch, true);
        }
        let out = lcd.output();
        assert!(out.lines[0].starts_with("Halo IoT!"));
        assert!(out.lines[1].starts_with("Baris 2"));
        assert!(out.backlight);
    }

    #[test]
    fn ssd1306_sets_pixels_and_encodes_base64() {
        let mut oled = Ssd1306Decoder::default();
        oled.write_transaction(&[0x00, 0xAF, 0x20, 0x00, 0x21, 0x00, 0x7F, 0x22, 0x00, 0x07]);
        oled.write_transaction(&[0x40, 0xFF, 0x01, 0xAA]);
        let out = oled.output();
        assert!(out.on);
        assert_eq!(out.fb_base64.len(), 1368); // ceil(1024/3)*4
        assert!(out.fb_base64.starts_with("/wGq"));
    }

    #[test]
    fn servo_pulse_conversion_bounds() {
        assert!((servo_pulse_us_to_angle(544.0).unwrap() - 0.0).abs() < 0.1);
        assert!((servo_pulse_us_to_angle(1472.0).unwrap() - 90.0).abs() < 0.5);
        assert!((servo_pulse_us_to_angle(2400.0).unwrap() - 180.0).abs() < 0.1);
        assert!(servo_pulse_us_to_angle(100.0).is_none());
    }
}
