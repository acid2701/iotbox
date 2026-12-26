use serde::Serialize;
use std::collections::VecDeque;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LcdOutput {
    pub lines: [String; 2],
    pub backlight: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lcd2004Output {
    pub lines: [String; 4],
    pub backlight: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OledOutput {
    pub on: bool,
    pub inverted: bool,
    pub fb_base64: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tm1637Output {
    pub digits: [u8; 4],
    pub on: bool,
    pub brightness: u8,
}

/// Decoder 2-wire open-drain TM1637 (4-digit 7-segment).
#[derive(Clone, Debug)]
pub struct Tm1637Decoder {
    pub digits: [u8; 4],
    pub on: bool,
    pub brightness: u8,
    addr: usize,
    auto_inc: bool,
    expect_data: bool,
}

impl Default for Tm1637Decoder {
    fn default() -> Self {
        Self {
            digits: [0; 4],
            on: true,
            brightness: 7,
            addr: 0,
            auto_inc: true,
            expect_data: false,
        }
    }
}

impl Tm1637Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn push_byte(&mut self, byte: u8) {
        // Setelah perintah alamat 0xC0..0xC3, seluruh byte sampai STOP adalah data segmen (termasuk bit-7 colon/DP)
        if self.expect_data {
            if self.addr < 4 {
                self.digits[self.addr] = byte;
            }
            if self.auto_inc {
                self.addr = (self.addr + 1).min(4);
            }
            return;
        }
        match byte & 0xC0 {
            0x40 => {
                // 0x40 = auto-increment write, 0x44 = fixed address write
                self.auto_inc = (byte & 0x04) == 0;
                self.expect_data = false;
            }
            0xC0 => {
                self.addr = (byte & 0x03) as usize;
                self.expect_data = true;
            }
            0x80 => {
                self.on = (byte & 0x08) != 0;
                self.brightness = byte & 0x07;
                self.expect_data = false;
            }
            _ => {
                if self.expect_data && self.addr < 4 {
                    self.digits[self.addr] = byte;
                    if self.auto_inc {
                        self.addr = (self.addr + 1).min(4);
                    }
                }
            }
        }
    }

    pub fn end_frame(&mut self) {
        self.expect_data = false;
    }

    pub fn output(&self) -> Tm1637Output {
        Tm1637Output {
            digits: self.digits,
            on: self.on,
            brightness: self.brightness,
        }
    }
}

/// Konversi hari sejak epoch Unix (1970-01-01) menjadi (year, month, day) Gregorian.
fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u8, d as u8)
}

fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn to_bcd(v: u8) -> u8 {
    ((v / 10) << 4) | (v % 10)
}

fn from_bcd(v: u8) -> u8 {
    ((v >> 4) * 10) + (v & 0x0F)
}

/// Emulator register I2C RTC DS3231 (0x68).
#[derive(Clone, Debug)]
pub struct RtcDs3231State {
    pub base_unix_secs: u64,
    pub start_cycle: u64,
    pub reg_ptr: u8,
    pub temp_c: f32,
}

impl Default for RtcDs3231State {
    fn default() -> Self {
        Self {
            // Default 2026-12-25 12:00:00 bila browser belum menyinkronkan waktu
            base_unix_secs: 1_798_200_000,
            start_cycle: 0,
            reg_ptr: 0,
            temp_c: 25.25,
        }
    }
}

impl RtcDs3231State {
    pub fn set_unix_secs(&mut self, unix_secs: u64, current_cycle: u64) {
        self.base_unix_secs = unix_secs;
        self.start_cycle = current_cycle;
    }

    fn current_secs(&self, cycles: u64) -> u64 {
        self.base_unix_secs + cycles.saturating_sub(self.start_cycle) / 16_000_000
    }

    pub fn write_transaction(&mut self, bytes: &[u8], cycles: u64) {
        if bytes.is_empty() {
            return;
        }
        self.reg_ptr = bytes[0];
        if bytes[0] == 0x00 && bytes.len() >= 8 {
            let sec = from_bcd(bytes[1] & 0x7F).min(59) as u64;
            let min = from_bcd(bytes[2] & 0x7F).min(59) as u64;
            let hour = from_bcd(bytes[3] & 0x3F).min(23) as u64;
            let day = from_bcd(bytes[5] & 0x3F).clamp(1, 31);
            let mon = from_bcd(bytes[6] & 0x1F).clamp(1, 12);
            let yr = 2000 + from_bcd(bytes[7]) as i32;
            let days = days_from_civil(yr, mon, day).max(0) as u64;
            self.base_unix_secs = days * 86_400 + hour * 3600 + min * 60 + sec;
            self.start_cycle = cycles;
        }
    }

    pub fn read_next_reg(&mut self, cycles: u64) -> u8 {
        let total = self.current_secs(cycles);
        let days = (total / 86_400) as i64;
        let sod = total % 86_400;
        let sec = (sod % 60) as u8;
        let min = ((sod / 60) % 60) as u8;
        let hour = (sod / 3600) as u8;
        let (yr, mon, day) = civil_from_days(days);
        let dow = (((days + 4).rem_euclid(7)) as u8) + 1;
        let val = match self.reg_ptr {
            0x00 => to_bcd(sec),
            0x01 => to_bcd(min),
            0x02 => to_bcd(hour),
            0x03 => dow,
            0x04 => to_bcd(day),
            0x05 => to_bcd(mon),
            0x06 => to_bcd((yr - 2000).clamp(0, 99) as u8),
            0x0F => 0x00, // OSF = 0 (waktu valid)
            0x11 => (self.temp_c.floor() as i8) as u8,
            0x12 => {
                let frac_q = ((self.temp_c - self.temp_c.floor()) * 4.0).round() as u8;
                (frac_q & 0x03) << 6
            }
            _ => 0x00,
        };
        self.reg_ptr = self.reg_ptr.wrapping_add(1);
        val
    }

    pub fn format_hms(&self, cycles: u64) -> String {
        let sod = self.current_secs(cycles) % 86_400;
        format!("{:02}:{:02}:{:02}", sod / 3600, (sod / 60) % 60, sod % 60)
    }
}

/// Emulator register I2C MPU6050 (0x68 / 0x69) berbasis pitch & roll.
#[derive(Clone, Debug)]
pub struct Mpu6050State {
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub pwr_mgmt_1: u8,
    pub reg_ptr: u8,
}

impl Default for Mpu6050State {
    fn default() -> Self {
        Self {
            pitch_deg: 0.0,
            roll_deg: 0.0,
            pwr_mgmt_1: 0x00,
            reg_ptr: 0,
        }
    }
}

impl Mpu6050State {
    pub fn write_transaction(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.reg_ptr = bytes[0];
        if bytes[0] == 0x6B && bytes.len() >= 2 {
            self.pwr_mgmt_1 = bytes[1];
        }
    }

    pub fn read_next_reg(&mut self) -> u8 {
        let p = (self.pitch_deg.clamp(-90.0, 90.0)).to_radians();
        let r = (self.roll_deg.clamp(-90.0, 90.0)).to_radians();
        let ax = (p.sin() * 16_384.0).round().clamp(-32_768.0, 32_767.0) as i16;
        let ay = (r.sin() * p.cos() * 16_384.0).round().clamp(-32_768.0, 32_767.0) as i16;
        let az = (p.cos() * r.cos() * 16_384.0).round().clamp(-32_768.0, 32_767.0) as i16;
        let temp_raw = ((25.0f32 - 36.53) * 340.0).round() as i16;

        let val = match self.reg_ptr {
            0x3B => ax.to_be_bytes()[0],
            0x3C => ax.to_be_bytes()[1],
            0x3D => ay.to_be_bytes()[0],
            0x3E => ay.to_be_bytes()[1],
            0x3F => az.to_be_bytes()[0],
            0x40 => az.to_be_bytes()[1],
            0x41 => temp_raw.to_be_bytes()[0],
            0x42 => temp_raw.to_be_bytes()[1],
            0x43..=0x48 => 0x00,
            0x6B => self.pwr_mgmt_1,
            0x75 => 0x68,
            _ => 0x00,
        };
        self.reg_ptr = self.reg_ptr.wrapping_add(1);
        val
    }
}

/// Bangun deretan tepi (offset_cycles, level_high) 40-bit protokol DHT11.
pub fn build_dht11_waveform(humidity: u8, temp: u8) -> Vec<(u64, bool)> {
    let checksum = humidity.wrapping_add(temp);
    let data = [humidity, 0u8, temp, 0u8, checksum];
    let mut edges = Vec::with_capacity(84);
    let mut t = 30 * 16u64; // jeda setelah host melepas pin
    edges.push((t, false));
    t += 80 * 16;
    edges.push((t, true));
    t += 80 * 16;
    for byte in data {
        for bit_i in (0..8).rev() {
            let bit = (byte >> bit_i) & 1;
            edges.push((t, false));
            t += 50 * 16;
            edges.push((t, true));
            t += (if bit == 1 { 70 } else { 28 }) * 16;
        }
    }
    edges.push((t, false));
    t += 50 * 16;
    edges.push((t, true));
    edges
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

    pub fn output_20x4(&self) -> Lcd2004Output {
        // Pemetaan alamat DDRAM HD44780 20x4 standar: baris 0=0x00, 1=0x40, 2=0x14, 3=0x54
        let r0 = String::from_utf8_lossy(&self.ddram[0..20]).into_owned();
        let r1 = String::from_utf8_lossy(&self.ddram[40..60]).into_owned();
        let r2 = String::from_utf8_lossy(&self.ddram[20..40]).into_owned();
        let r3 = String::from_utf8_lossy(&self.ddram[60..80]).into_owned();
        Lcd2004Output {
            lines: [r0, r1, r2, r3],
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

    #[test]
    fn tm1637_decodes_digits_and_brightness() {
        let mut dec = Tm1637Decoder::default();
        dec.push_byte(0x40);
        dec.end_frame();
        dec.push_byte(0xC0);
        dec.push_byte(0x3F); // 0
        dec.push_byte(0x06 | 0x80); // 1 + colon
        dec.push_byte(0x5B); // 2
        dec.push_byte(0x4F); // 3
        dec.end_frame();
        dec.push_byte(0x8C); // ON, brightness 4
        dec.end_frame();
        let out = dec.output();
        assert!(out.on);
        assert_eq!(out.brightness, 4);
        assert_eq!(out.digits, [0x3F, 0x86, 0x5B, 0x4F]);
    }

    #[test]
    fn ds3231_reads_and_adjusts_bcd_time() {
        let mut rtc = RtcDs3231State::default();
        // Set 2026-12-25 08:30:45
        rtc.write_transaction(&[0x00, 0x45, 0x30, 0x08, 0x05, 0x25, 0x12, 0x26], 0);
        assert_eq!(rtc.format_hms(0), "08:30:45");
        assert_eq!(rtc.format_hms(16_000_000 * 15), "08:31:00");
        rtc.write_transaction(&[0x00], 0);
        assert_eq!(rtc.read_next_reg(0), 0x45);
        assert_eq!(rtc.read_next_reg(0), 0x30);
        assert_eq!(rtc.read_next_reg(0), 0x08);
        rtc.write_transaction(&[0x0F], 0);
        assert_eq!(rtc.read_next_reg(0), 0x00);
    }

    #[test]
    fn mpu6050_exposes_whoami_and_tilted_accel() {
        let mut mpu = Mpu6050State::default();
        mpu.write_transaction(&[0x75]);
        assert_eq!(mpu.read_next_reg(), 0x68);
        mpu.pitch_deg = 90.0;
        mpu.roll_deg = 0.0;
        mpu.write_transaction(&[0x3B]);
        let ax = i16::from_be_bytes([mpu.read_next_reg(), mpu.read_next_reg()]);
        let _ay = i16::from_be_bytes([mpu.read_next_reg(), mpu.read_next_reg()]);
        let az = i16::from_be_bytes([mpu.read_next_reg(), mpu.read_next_reg()]);
        assert!((ax - 16_384).abs() <= 1);
        assert!(az.abs() <= 2);
    }

    #[test]
    fn dht11_waveform_contains_40_bits_and_checksum() {
        let edges = build_dht11_waveform(60, 27);
        assert_eq!(edges.len(), 84);
        assert!(!edges[0].1);
        assert!(edges[1].1);
        // Bit ke-0 (MSB humidity 60 = 0b0011_1100): high pulse 28 us (448 cycles)
        let first_bit_low = edges[2].0;
        let first_bit_high = edges[3].0;
        let next_bit_low = edges[4].0;
        assert_eq!(first_bit_high - first_bit_low, 50 * 16);
        assert_eq!(next_bit_low - first_bit_high, 28 * 16);
    }

    #[test]
    fn max7219_decodes_rows_and_intensity() {
        let mut m = Max7219Decoder::default();
        m.write_word(0x0C, 0x01); // wake from shutdown
        m.write_word(0x0A, 0x0C); // intensity 12
        m.write_word(0x01, 0b1010_0101);
        m.write_word(0x08, 0xFF);
        let out = m.output();
        assert!(out.on);
        assert_eq!(out.intensity, 12);
        assert_eq!(out.rows[0], 0b1010_0101);
        assert_eq!(out.rows[7], 0xFF);
    }

    #[test]
    fn mfrc522_reads_version_crc_and_uid() {
        let mut r = Mfrc522State::default();
        r.set_uid_hex("DE AD BE EF");
        r.card_present = true;
        // Read VersionReg (0x37): SPI addr = ((0x37 << 1) & 0x7E) | 0x80
        let _ = r.spi_byte(((0x37 << 1) & 0x7E) | 0x80);
        assert_eq!(r.spi_byte(0x00), 0x92);
        r.cs_high();
        // REQA (0x26) via Transceive
        r.write_reg(0x01, 0x0C); // PCD_Transceive
        r.write_reg(0x0A, 0x80); // flush FIFO
        r.write_reg(0x09, 0x26); // REQA
        r.write_reg(0x0D, 0x87); // StartSend + 7 valid bits
        assert_eq!(r.read_reg(0x0A), 2);
        assert_eq!(r.read_reg(0x09), 0x04);
        assert_eq!(r.read_reg(0x09), 0x00);
        // Anticollision CL1 (0x93 0x20)
        r.write_reg(0x0A, 0x80);
        r.write_reg(0x09, 0x93);
        r.write_reg(0x09, 0x20);
        r.write_reg(0x0D, 0x80);
        assert_eq!(r.read_reg(0x0A), 5);
        assert_eq!(r.read_reg(0x09), 0xDE);
        assert_eq!(r.read_reg(0x09), 0xAD);
        assert_eq!(r.read_reg(0x09), 0xBE);
        assert_eq!(r.read_reg(0x09), 0xEF);
        assert_eq!(r.read_reg(0x09), 0xDE ^ 0xAD ^ 0xBE ^ 0xEF);
    }
}

/// Output JSON LED Matrix MAX7219 8x8.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixOutput {
    pub rows: [u8; 8],
    pub intensity: u8,
    pub on: bool,
}

/// Decoder register geser 16-bit MAX7219 (kompatibel LedControl.h & SPI).
#[derive(Clone, Debug)]
pub struct Max7219Decoder {
    rows: [u8; 8],
    intensity: u8,
    shutdown: bool,
    display_test: bool,
    shift_reg: u16,
}

impl Default for Max7219Decoder {
    fn default() -> Self {
        Self {
            rows: [0; 8],
            intensity: 8,
            shutdown: true,
            display_test: false,
            shift_reg: 0,
        }
    }
}

impl Max7219Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn shift_bit(&mut self, high: bool) {
        self.shift_reg = (self.shift_reg << 1) | u16::from(high);
    }

    pub fn latch(&mut self) {
        let addr = ((self.shift_reg >> 8) & 0x0F) as u8;
        let data = (self.shift_reg & 0xFF) as u8;
        self.write_word(addr, data);
    }

    pub fn write_word(&mut self, addr: u8, data: u8) {
        match addr {
            0x01..=0x08 => {
                self.rows[(addr - 1) as usize] = data;
            }
            0x0A => self.intensity = data & 0x0F,
            0x0C => self.shutdown = (data & 0x01) == 0,
            0x0F => self.display_test = (data & 0x01) != 0,
            _ => {}
        }
    }

    pub fn output(&self) -> MatrixOutput {
        MatrixOutput {
            rows: if self.display_test { [0xFF; 8] } else { self.rows },
            intensity: self.intensity,
            on: !self.shutdown || self.display_test,
        }
    }
}

/// Output JSON RFID RC522.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RfidOutput {
    pub card_present: bool,
    pub uid_hex: String,
    pub active_reads: u32,
}

/// Hitung CRC-A ISO/IEC 14443-3 (dipakai MFRC522 PCD_CalcCRC).
pub fn iso14443a_crc(data: &[u8]) -> [u8; 2] {
    let mut crc: u16 = 0x6363;
    for &b in data {
        let mut x = b ^ (crc as u8);
        x ^= x << 4;
        let x16 = x as u16;
        crc = (crc >> 8) ^ (x16 << 8) ^ (x16 << 3) ^ (x16 >> 4);
    }
    [(crc & 0xFF) as u8, ((crc >> 8) & 0xFF) as u8]
}

/// Emulator SPI register MFRC522 minimal agar MFRC522.h dapat deteksi & baca UID kartu.
#[derive(Clone, Debug)]
pub struct Mfrc522State {
    regs: [u8; 64],
    fifo: VecDeque<u8>,
    pub uid: [u8; 4],
    pub card_present: bool,
    pub active_reads: u32,
    spi_header: Option<u8>,
}

impl Default for Mfrc522State {
    fn default() -> Self {
        let mut s = Self {
            regs: [0; 64],
            fifo: VecDeque::new(),
            uid: [0xDE, 0xAD, 0xBE, 0xEF],
            card_present: false,
            active_reads: 0,
            spi_header: None,
        };
        s.regs[0x37] = 0x92; // VersionReg v2.0
        s
    }
}

impl Mfrc522State {
    pub fn reset(&mut self) {
        let uid = self.uid;
        let present = self.card_present;
        *self = Self::default();
        self.uid = uid;
        self.card_present = present;
    }

    pub fn set_uid_hex(&mut self, hex_str: &str) {
        let clean: String = hex_str.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        let mut next = [0xDEu8, 0xAD, 0xBE, 0xEF];
        for (i, slot) in next.iter_mut().enumerate() {
            if let Some(sub) = clean.get(i * 2..i * 2 + 2) {
                if let Ok(v) = u8::from_str_radix(sub, 16) {
                    *slot = v;
                }
            }
        }
        self.uid = next;
    }

    pub fn uid_hex_spaced(&self) -> String {
        format!("{:02X} {:02X} {:02X} {:02X}", self.uid[0], self.uid[1], self.uid[2], self.uid[3])
    }

    pub fn cs_high(&mut self) {
        self.spi_header = None;
    }

    pub fn spi_byte(&mut self, tx: u8) -> u8 {
        match self.spi_header {
            None => {
                self.spi_header = Some(tx);
                0x00
            }
            Some(hdr) => {
                let is_read = (hdr & 0x80) != 0;
                let reg = ((hdr >> 1) & 0x3F) as usize;
                if is_read {
                    let val = self.read_reg(reg);
                    // Pada pembacaan beruntun MFRC522, byte tx berikutnya adalah header/0x00
                    if tx == 0x00 {
                        self.spi_header = None;
                    } else {
                        self.spi_header = Some(tx);
                    }
                    val
                } else {
                    self.write_reg(reg, tx);
                    // Tetap di register yang sama untuk burst write ke FIFODataReg (0x09)
                    if reg != 0x09 {
                        self.spi_header = None;
                    }
                    0x00
                }
            }
        }
    }

    pub fn read_reg(&mut self, reg: usize) -> u8 {
        match reg & 0x3F {
            0x09 => self.fifo.pop_front().unwrap_or(0),
            0x0A => self.fifo.len().min(64) as u8,
            0x37 => 0x92,
            r => self.regs[r],
        }
    }

    pub fn write_reg(&mut self, reg: usize, val: u8) {
        let r = reg & 0x3F;
        match r {
            0x01 => {
                // CommandReg
                let cmd = val & 0x0F;
                self.regs[0x01] = cmd;
                if cmd == 0x0F {
                    // SoftReset
                    self.reset();
                } else if cmd == 0x03 {
                    // CalcCRC
                    let data: Vec<u8> = self.fifo.iter().copied().collect();
                    let crc = iso14443a_crc(&data);
                    self.regs[0x22] = crc[0]; // CRCResultRegL
                    self.regs[0x21] = crc[1]; // CRCResultRegH
                    self.regs[0x05] |= 0x04; // DivIrqReg CRCIRq
                } else if cmd == 0x0C {
                    self.regs[0x01] = 0x0C;
                }
            }
            0x04 => {
                // ComIrqReg: Set1=1 set bit, Set1=0 clear bit
                if (val & 0x80) != 0 {
                    self.regs[0x04] |= val & 0x7F;
                } else {
                    self.regs[0x04] &= !(val & 0x7F);
                }
            }
            0x05 => {
                if (val & 0x80) != 0 {
                    self.regs[0x05] |= val & 0x7F;
                } else {
                    self.regs[0x05] &= !(val & 0x7F);
                }
            }
            0x09 => {
                if self.fifo.len() < 64 {
                    self.fifo.push_back(val);
                }
            }
            0x0A => {
                if (val & 0x80) != 0 {
                    self.fifo.clear();
                }
            }
            0x0D => {
                self.regs[0x0D] = val;
                if (val & 0x80) != 0 && (self.regs[0x01] & 0x0F) == 0x0C {
                    self.run_transceive();
                }
            }
            _ => self.regs[r] = val,
        }
    }

    fn run_transceive(&mut self) {
        self.regs[0x0D] &= !0x80; // clear StartSend
        self.regs[0x06] = 0x00; // ErrorReg
        self.regs[0x0C] = 0x00; // ControlReg (RxLastBits = 0)
        if !self.card_present {
            self.regs[0x04] |= 0x01; // TimerIRq timeout
            self.fifo.clear();
            return;
        }
        let req: Vec<u8> = self.fifo.drain(..).collect();
        if req.is_empty() {
            self.regs[0x04] |= 0x01;
            return;
        }
        match req[0] {
            0x26 | 0x52 => {
                // REQA / WUPA -> ATQA
                self.fifo.extend([0x04, 0x00]);
                self.regs[0x04] |= 0x30; // RxIRq | IdleIRq
            }
            0x93 if req.get(1) == Some(&0x20) => {
                // Anticollision CL1 -> UID[4] + BCC
                let bcc = self.uid[0] ^ self.uid[1] ^ self.uid[2] ^ self.uid[3];
                self.fifo.extend([self.uid[0], self.uid[1], self.uid[2], self.uid[3], bcc]);
                self.regs[0x04] |= 0x30;
                self.active_reads = self.active_reads.wrapping_add(1);
            }
            0x93 if req.get(1) == Some(&0x70) => {
                // Select CL1 -> SAK (0x08 MIFARE 1K) + CRC_A
                let crc = iso14443a_crc(&[0x08]);
                self.fifo.extend([0x08, crc[0], crc[1]]);
                self.regs[0x04] |= 0x30;
            }
            0x50 => {
                // HLTA -> tidak ada balasan
                self.regs[0x04] |= 0x01;
            }
            _ => {
                // Fallback status OK (auth/lainnya)
                self.regs[0x08] |= 0x08; // MFCrypto1On
                self.regs[0x04] |= 0x30;
            }
        }
    }

    pub fn output(&self) -> RfidOutput {
        RfidOutput {
            card_present: self.card_present,
            uid_hex: self.uid_hex_spaced(),
            active_reads: self.active_reads,
        }
    }
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 0x3F) as usize] as char } else { '=' });
    }
    out
}


/// Bangun urutan tepi gelombang single-wire 40-bit DHT22 / AM2302 (16 MHz).
pub fn build_dht22_waveform(humidity_pct: f32, temp_c: f32) -> Vec<(u64, bool)> {
    let h_raw = (humidity_pct.clamp(0.0, 100.0) * 10.0).round() as u16;
    let t_abs = (temp_c.clamp(-40.0, 80.0).abs() * 10.0).round() as u16;
    let t_raw = if temp_c < 0.0 { t_abs | 0x8000 } else { t_abs };
    let b0 = (h_raw >> 8) as u8;
    let b1 = (h_raw & 0xFF) as u8;
    let b2 = (t_raw >> 8) as u8;
    let b3 = (t_raw & 0xFF) as u8;
    let checksum = b0.wrapping_add(b1).wrapping_add(b2).wrapping_add(b3);
    let data = [b0, b1, b2, b3, checksum];
    let mut edges = Vec::with_capacity(84);
    let mut t = 30 * 16u64;
    edges.push((t, false));
    t += 80 * 16;
    edges.push((t, true));
    t += 80 * 16;
    for byte in data {
        for bit_i in (0..8).rev() {
            let bit = (byte >> bit_i) & 1;
            edges.push((t, false));
            t += 50 * 16;
            edges.push((t, true));
            t += (if bit == 1 { 70 } else { 28 }) * 16;
        }
    }
    edges.push((t, false));
    t += 50 * 16;
    edges.push((t, true));
    edges
}

/// Model register I2C BME280 (0x76 / 0x77) dengan kalibrasi linier tepat sesuai rumus Bosch.
#[derive(Clone, Debug)]
pub struct Bme280State {
    pub temp_c: f32,
    pub humidity_pct: f32,
    pub pressure_hpa: f32,
    reg_ptr: u8,
    ctrl_hum: u8,
    ctrl_meas: u8,
    config: u8,
}

impl Default for Bme280State {
    fn default() -> Self {
        Self {
            temp_c: 26.5,
            humidity_pct: 58.0,
            pressure_hpa: 1013.25,
            reg_ptr: 0xD0,
            ctrl_hum: 0x01,
            ctrl_meas: 0x27,
            config: 0x00,
        }
    }
}

impl Bme280State {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn write_transaction(&mut self, buf: &[u8]) {
        if buf.is_empty() {
            return;
        }
        self.reg_ptr = buf[0];
        let mut reg = buf[0];
        for &val in &buf[1..] {
            match reg {
                0xE0 if val == 0xB6 => self.reset(),
                0xF2 => self.ctrl_hum = val,
                0xF4 => self.ctrl_meas = val,
                0xF5 => self.config = val,
                _ => {}
            }
            reg = reg.wrapping_add(1);
        }
    }

    fn adc_values(&self) -> (u32, u32, u16) {
        // Kalibrasi sederhana: dig_T1=0, dig_T2=16384 (0x4000), dig_T3=0
        // => var1 = (adc_T / 16384) * 16384 = adc_T, t_fine = adc_T >> 11 * ...
        // Rumus Bosch exact: var1 = (((adc_T>>3) - (T1<<1)) * T2) >> 11; t_fine = var1
        // T = (t_fine * 5 + 128) >> 8  (satuan 0.01 C)
        // Dengan T1=0, T2=2048: var1 = adc_T>>3 => adc_T = (t_fine << 3)
        let t_centi = (self.temp_c.clamp(-40.0, 85.0) * 100.0).round() as i32;
        let t_fine = ((t_centi << 8) - 128) / 5;
        let adc_t = (t_fine.clamp(0, 0xFFFFF >> 3) << 3) as u32;
        // Untuk tekanan: dig_P1=32768 (0x8000), dig_P2..P9 = 0
        // Menggunakan offset sederhana berbasis t_fine=128000 (~25C) agar 1013.25 hPa akurat pada Adafruit_BME280
        // p_raw: pada Bosch, jika P1=32768 dan P2..P9=0, var1 = t_fine - 128000.
        // P = ((1048576 - adc_P) * 6250) / 32768 * ... = exact linear mapping:
        let p_pa = (self.pressure_hpa.clamp(300.0, 1100.0) * 100.0).round() as i64;
        // Inverse untuk P1=32768, P2..P9=0, var2=0, var1 = 65536 (set di rumus? Pakai exact var1 = ((32768 + 0)*32768)>>15 = 32768):
        // p = 1048576 - adc_P; p = (p * 6250) / 32768 => adc_P = 1048576 - (p_pa * 32768 / 6250)
        // Catatan: karena p_pa <= 110000, p_pa * 32768 / 6250 <= 576716 < 1048576 (selalu positif & presisi!)
        let adc_p = (1_048_576i64 - (p_pa * 32_768 / 6_250)).clamp(0, 0xFFFFF) as u32;
        // Untuk kelembaban: dig_H1=0, dig_H2=16384 (0x4000) -> h = (adc_H * 1024) / 16384 ...
        // Cukup pakai skala linear standar 1024 Q22.10: adc_H ~ hum * 1024
        let adc_h = (self.humidity_pct.clamp(0.0, 100.0) * 1024.0).round().clamp(0.0, 65535.0) as u16;
        (adc_t, adc_p, adc_h)
    }

    pub fn read_next_reg(&mut self) -> u8 {
        let reg = self.reg_ptr;
        self.reg_ptr = self.reg_ptr.wrapping_add(1);
        let (adc_t, adc_p, adc_h) = self.adc_values();
        match reg {
            // Kalibrasi T: T1=0, T2=2048, T3=0
            0x88 | 0x89 => 0x00,
            0x8A => 0x00,
            0x8B => 0x08, // T2 = 2048 (0x0800 LE)
            0x8C | 0x8D => 0x00,
            // Kalibrasi P: P1=32768 (0x8000 LE), P2..P9=0
            0x8E => 0x00,
            0x8F => 0x80,
            0x90..=0x9F => 0x00,
            0xA1 => 0x00, // dig_H1 = 0
            0xD0 => 0x60, // chip ID BME280
            0xE1 => 0x00,
            0xE2 => 0x40, // dig_H2 = 16384 (0x4000 LE)
            0xE3..=0xE7 => 0x00,
            0xF2 => self.ctrl_hum,
            0xF3 => 0x00, // status ready
            0xF4 => self.ctrl_meas,
            0xF5 => self.config,
            0xF7 => ((adc_p >> 12) & 0xFF) as u8,
            0xF8 => ((adc_p >> 4) & 0xFF) as u8,
            0xF9 => ((adc_p & 0x0F) << 4) as u8,
            0xFA => ((adc_t >> 12) & 0xFF) as u8,
            0xFB => ((adc_t >> 4) & 0xFF) as u8,
            0xFC => ((adc_t & 0x0F) << 4) as u8,
            0xFD => ((adc_h >> 8) & 0xFF) as u8,
            0xFE => (adc_h & 0xFF) as u8,
            _ => 0x00,
        }
    }
}

/// Model I2C sensor cahaya BH1750 (0x23 / 0x5C).
#[derive(Clone, Debug)]
pub struct Bh1750State {
    pub lux: f32,
    pub powered: bool,
    pub mode: u8,
    read_idx: u8,
}

impl Default for Bh1750State {
    fn default() -> Self {
        Self {
            lux: 320.0,
            powered: true,
            mode: 0x10,
            read_idx: 0,
        }
    }
}

impl Bh1750State {
    pub fn reset(&mut self) {
        self.mode = 0x10;
        self.read_idx = 0;
    }

    pub fn write_transaction(&mut self, buf: &[u8]) {
        for &cmd in buf {
            match cmd {
                0x00 => self.powered = false,
                0x01 => self.powered = true,
                0x07 => self.reset(),
                0x10 | 0x11 | 0x13 | 0x20 | 0x21 | 0x23 => {
                    self.powered = true;
                    self.mode = cmd;
                    self.read_idx = 0;
                }
                _ => {}
            }
        }
    }

    pub fn read_next_byte(&mut self) -> u8 {
        if !self.powered {
            return 0x00;
        }
        let raw = (self.lux.clamp(0.0, 54_612.0) * 1.2).round() as u16;
        let b = if (self.read_idx & 1) == 0 {
            (raw >> 8) as u8
        } else {
            (raw & 0xFF) as u8
        };
        self.read_idx = self.read_idx.wrapping_add(1);
        b
    }
}

/// Model I2C sensor arus & tegangan INA219 (0x40).
#[derive(Clone, Debug)]
pub struct Ina219State {
    pub bus_v: f32,
    pub current_ma: f32,
    pub config: u16,
    pub calibration: u16,
    reg_ptr: u8,
    read_hi: bool,
}

impl Default for Ina219State {
    fn default() -> Self {
        Self {
            bus_v: 5.0,
            current_ma: 250.0,
            config: 0x399F,
            calibration: 4096,
            reg_ptr: 0x00,
            read_hi: true,
        }
    }
}

impl Ina219State {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn write_transaction(&mut self, buf: &[u8]) {
        if buf.is_empty() {
            return;
        }
        self.reg_ptr = buf[0];
        self.read_hi = true;
        if buf.len() >= 3 {
            let val = ((buf[1] as u16) << 8) | (buf[2] as u16);
            match self.reg_ptr {
                0x00 => self.config = val,
                0x05 => self.calibration = val,
                _ => {}
            }
        }
    }

    fn current_reg_word(&self) -> u16 {
        let v = self.bus_v.clamp(0.0, 26.0);
        let i_ma = self.current_ma.clamp(-3200.0, 3200.0);
        // Asumsi shunt 0.1 ohm: V_shunt = I * 0.1 => dalam satuan 10 uV: i_ma * 10
        let shunt_raw = (i_ma * 10.0).round().clamp(-32768.0, 32767.0) as i16 as u16;
        // Bus voltage: LSB = 4 mV, geser kiri 3 bit (bit 1 = conversion ready)
        let bus_lsb = ((v * 1000.0) / 4.0).round().clamp(0.0, 8191.0) as u16;
        let bus_reg = (bus_lsb << 3) | 0x02;
        // Power LSB default ~2 mW (saat kalibrasi 4096, current LSB = 0.1 mA)
        let power_mw = (v * i_ma.abs()).round();
        let power_reg = (power_mw / 2.0).round().clamp(0.0, 65535.0) as u16;
        let cur_reg = (i_ma * 10.0).round().clamp(-32768.0, 32767.0) as i16 as u16;
        match self.reg_ptr {
            0x00 => self.config,
            0x01 => shunt_raw,
            0x02 => bus_reg,
            0x03 => power_reg,
            0x04 => cur_reg,
            0x05 => self.calibration,
            _ => 0x0000,
        }
    }

    pub fn read_next_byte(&mut self) -> u8 {
        let word = self.current_reg_word();
        if self.read_hi {
            self.read_hi = false;
            (word >> 8) as u8
        } else {
            self.read_hi = true;
            self.reg_ptr = self.reg_ptr.wrapping_add(1);
            (word & 0xFF) as u8
        }
    }
}

/// CRC-8 Dallas/Maxim (polinomial 0x8C terbalik) untuk DS18B20 1-Wire.
pub fn dallas_crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in bytes {
        let mut cur = b;
        for _ in 0..8 {
            let mix = (crc ^ cur) & 0x01;
            crc >>= 1;
            if mix != 0 {
                crc ^= 0x8C;
            }
            cur >>= 1;
        }
    }
    crc
}

/// Bangun 9-byte scratchpad DS18B20 lengkap dengan CRC-8 valid.
pub fn build_ds18b20_scratchpad(temp_c: f32) -> [u8; 9] {
    let raw = (temp_c.clamp(-55.0, 125.0) * 16.0).round() as i16 as u16;
    let mut sp = [
        (raw & 0xFF) as u8,
        (raw >> 8) as u8,
        0x4B, // TH
        0x46, // TL
        0x7F, // 12-bit resolution
        0xFF,
        0x0C,
        0x10,
        0x00,
    ];
    sp[8] = dallas_crc8(&sp[0..8]);
    sp
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpsOutput {
    pub lat: f32,
    pub lon: f32,
    pub sats: u8,
    pub fix: bool,
    pub last_nmea: String,
}

fn nmea_checksum(body: &str) -> u8 {
    body.bytes().fold(0u8, |acc, b| acc ^ b)
}

fn deg_to_nmea(deg: f32, is_lat: bool) -> (String, char) {
    let hemi = if is_lat {
        if deg >= 0.0 { 'N' } else { 'S' }
    } else if deg >= 0.0 {
        'E'
    } else {
        'W'
    };
    let abs = deg.abs();
    let d = abs.floor() as u32;
    let min = (abs - d as f32) * 60.0;
    let formatted = if is_lat {
        format!("{d:02}{min:07.4}")
    } else {
        format!("{d:03}{min:07.4}")
    };
    (formatted, hemi)
}

/// Bangun kalimat NMEA $GPRMC dan $GPGGA valid dengan checksum XOR.
pub fn build_nmea_pair(lat: f32, lon: f32, sats: u8, secs: u64) -> (String, String) {
    let hh = (secs / 3600) % 24;
    let mm = (secs / 60) % 60;
    let ss = secs % 60;
    let (lat_s, lat_h) = deg_to_nmea(lat.clamp(-90.0, 90.0), true);
    let (lon_s, lon_h) = deg_to_nmea(lon.clamp(-180.0, 180.0), false);
    let rmc_body = format!("GPRMC,{hh:02}{mm:02}{ss:02}.00,A,{lat_s},{lat_h},{lon_s},{lon_h},0.0,0.0,251226,,,A");
    let gga_body = format!("GPGGA,{hh:02}{mm:02}{ss:02}.00,{lat_s},{lat_h},{lon_s},{lon_h},1,{sats:02},0.9,15.0,M,0.0,M,,");
    let rmc = format!("${rmc_body}*{:02X}\r\n", nmea_checksum(&rmc_body));
    let gga = format!("${gga_body}*{:02X}\r\n", nmea_checksum(&gga_body));
    (rmc, gga)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct St7735Output {
    pub on: bool,
    pub inverted: bool,
    pub rev: u32,
    pub fb_rgb332_b64: String,
}

/// Decoder SPI layar warna TFT ST7735 128x160 (disimpan RGB332 agar snapshot ringan).
#[derive(Clone, Debug)]
pub struct St7735Decoder {
    pub on: bool,
    pub inverted: bool,
    pub rev: u32,
    cmd: u8,
    arg_buf: Vec<u8>,
    caset: (u8, u8),
    raset: (u8, u8),
    wx: u8,
    wy: u8,
    hi_byte: Option<u8>,
    fb: Vec<u8>, // 128 * 160 bytes RGB332
}

impl Default for St7735Decoder {
    fn default() -> Self {
        Self {
            on: false,
            inverted: false,
            rev: 0,
            cmd: 0,
            arg_buf: Vec::new(),
            caset: (0, 127),
            raset: (0, 159),
            wx: 0,
            wy: 0,
            hi_byte: None,
            fb: vec![0u8; 128 * 160],
        }
    }
}

impl St7735Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn write_spi(&mut self, byte: u8, is_data: bool) {
        if !is_data {
            self.cmd = byte;
            self.arg_buf.clear();
            self.hi_byte = None;
            match byte {
                0x01 => self.reset(),
                0x11 => {
                    self.on = true;
                    self.rev = self.rev.wrapping_add(1);
                }
                0x20 => {
                    self.inverted = false;
                    self.rev = self.rev.wrapping_add(1);
                }
                0x21 => {
                    self.inverted = true;
                    self.rev = self.rev.wrapping_add(1);
                }
                0x28 => {
                    self.on = false;
                    self.rev = self.rev.wrapping_add(1);
                }
                0x29 => {
                    self.on = true;
                    self.rev = self.rev.wrapping_add(1);
                }
                0x2C => {
                    self.wx = self.caset.0;
                    self.wy = self.raset.0;
                }
                _ => {}
            }
            return;
        }
        match self.cmd {
            0x2A => {
                self.arg_buf.push(byte);
                if self.arg_buf.len() >= 4 {
                    let xs = self.arg_buf[1].min(127);
                    let xe = self.arg_buf[3].min(127).max(xs);
                    self.caset = (xs, xe);
                    self.wx = xs;
                }
            }
            0x2B => {
                self.arg_buf.push(byte);
                if self.arg_buf.len() >= 4 {
                    let ys = self.arg_buf[1].min(159);
                    let ye = self.arg_buf[3].min(159).max(ys);
                    self.raset = (ys, ye);
                    self.wy = ys;
                }
            }
            0x2C => {
                if let Some(hi) = self.hi_byte.take() {
                    let px = ((hi as u16) << 8) | (byte as u16);
                    let r = ((px >> 11) & 0x1F) as u8;
                    let g = ((px >> 5) & 0x3F) as u8;
                    let b = (px & 0x1F) as u8;
                    let rgb332 = ((r >> 2) << 5) | ((g >> 3) << 2) | (b >> 3);
                    let idx = (self.wy as usize) * 128 + (self.wx as usize);
                    if idx < self.fb.len() && self.fb[idx] != rgb332 {
                        self.fb[idx] = rgb332;
                        self.rev = self.rev.wrapping_add(1);
                    }
                    if self.wx >= self.caset.1 {
                        self.wx = self.caset.0;
                        self.wy = if self.wy >= self.raset.1 {
                            self.raset.0
                        } else {
                            self.wy + 1
                        };
                    } else {
                        self.wx += 1;
                    }
                } else {
                    self.hi_byte = Some(byte);
                }
            }
            _ => {}
        }
    }

    pub fn output(&self) -> St7735Output {
        St7735Output {
            on: self.on,
            inverted: self.inverted,
            rev: self.rev,
            fb_rgb332_b64: b64_encode(&self.fb),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SdCardOutput {
    pub inserted: bool,
    pub initialized: bool,
    pub ops: u32,
}

/// Model SPI MicroSD Card (state machine init CMD0/CMD8/CMD55/ACMD41/CMD58).
#[derive(Clone, Debug)]
pub struct SdCardState {
    pub inserted: bool,
    pub initialized: bool,
    pub ops: u32,
    cmd_buf: [u8; 6],
    cmd_len: usize,
    app_cmd: bool,
    resp: VecDeque<u8>,
}

impl Default for SdCardState {
    fn default() -> Self {
        Self {
            inserted: true,
            initialized: false,
            ops: 0,
            cmd_buf: [0; 6],
            cmd_len: 0,
            app_cmd: false,
            resp: VecDeque::new(),
        }
    }
}

impl SdCardState {
    pub fn reset(&mut self) {
        self.initialized = false;
        self.cmd_len = 0;
        self.app_cmd = false;
        self.resp.clear();
    }

    pub fn spi_byte(&mut self, tx: u8) -> u8 {
        if !self.inserted {
            return 0xFF;
        }
        if let Some(b) = self.resp.pop_front() {
            return b;
        }
        if self.cmd_len == 0 && (tx & 0xC0) != 0x40 {
            return 0xFF;
        }
        self.cmd_buf[self.cmd_len] = tx;
        self.cmd_len += 1;
        if self.cmd_len == 6 {
            self.cmd_len = 0;
            let cmd = self.cmd_buf[0] & 0x3F;
            self.ops = self.ops.wrapping_add(1);
            if self.app_cmd {
                self.app_cmd = false;
                if cmd == 41 {
                    self.initialized = true;
                    self.resp.push_back(0x00); // Ready
                } else {
                    self.resp.push_back(0x01);
                }
            } else {
                match cmd {
                    0 => {
                        self.initialized = false;
                        self.resp.push_back(0x01); // Idle state
                    }
                    8 => self.resp.extend([0x01, 0x00, 0x00, 0x01, 0xAA]),
                    55 => {
                        self.app_cmd = true;
                        self.resp.push_back(0x01);
                    }
                    58 => self.resp.extend([0x00, 0xC0, 0xFF, 0x80, 0x00]), // SDHC ready
                    17 => {
                        // Read single block ACK + token + 512 byte zeros + dummy CRC
                        self.resp.push_back(0x00);
                        self.resp.push_back(0xFE);
                        for _ in 0..514 {
                            self.resp.push_back(0x00);
                        }
                    }
                    24 => self.resp.extend([0x00, 0x05]),
                    _ => self.resp.push_back(if self.initialized { 0x00 } else { 0x01 }),
                }
            }
            return self.resp.pop_front().unwrap_or(0xFF);
        }
        0xFF
    }

    pub fn output(&self) -> SdCardOutput {
        SdCardOutput {
            inserted: self.inserted,
            initialized: self.initialized,
            ops: self.ops,
        }
    }
}
