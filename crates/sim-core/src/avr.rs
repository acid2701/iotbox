use crate::debug::{disasm_avr, DebugState, LogicEvent, LogicTraceBatch, ProtoEvent};
use crate::peripherals::{
    build_dht11_waveform, build_dht22_waveform, build_ds18b20_scratchpad, build_nmea_pair, Bh1750State, Bme280State, Ina219State, Max7219Decoder, Mfrc522State, Mpu6050State, RtcDs3231State, SdCardState, St7735Decoder, Tm1637Decoder,
};
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McuKind {
    Atmega328p,
    Atmega2560,
}

impl McuKind {
    pub fn from_board_id(board: &str) -> Self {
        if board.contains("mega") {
            Self::Atmega2560
        } else {
            Self::Atmega328p
        }
    }

    pub fn flash_bytes(self) -> usize {
        match self {
            Self::Atmega328p => 32 * 1024,
            Self::Atmega2560 => 256 * 1024,
        }
    }

    pub fn sram_start(self) -> usize {
        match self {
            Self::Atmega328p => 0x0100,
            Self::Atmega2560 => 0x0200,
        }
    }

    pub fn ram_end(self) -> usize {
        match self {
            Self::Atmega328p => 0x0900, // 0x0100..0x08FF (2 KB SRAM)
            Self::Atmega2560 => 0x2200, // 0x0200..0x21FF (8 KB SRAM)
        }
    }

    fn pc_bytes(self) -> usize {
        match self {
            Self::Atmega328p => 2,
            Self::Atmega2560 => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PinElectricalState {
    pub is_output: bool,
    pub pullup: bool,
    /// Duty 0.0..=1.0 (digital LOW = 0.0, digital HIGH = 1.0, PWM = OCR/255)
    pub drive_level: f32,
}

#[derive(Clone, Copy)]
struct PortDesc {
    pin_addr: usize,
    ddr_addr: usize,
    port_addr: usize,
}

const PORT_B: PortDesc = PortDesc { pin_addr: 0x23, ddr_addr: 0x24, port_addr: 0x25 };
const PORT_C: PortDesc = PortDesc { pin_addr: 0x26, ddr_addr: 0x27, port_addr: 0x28 };
const PORT_D: PortDesc = PortDesc { pin_addr: 0x29, ddr_addr: 0x2A, port_addr: 0x2B };
const PORT_A: PortDesc = PortDesc { pin_addr: 0x20, ddr_addr: 0x21, port_addr: 0x22 };
const PORT_E: PortDesc = PortDesc { pin_addr: 0x2C, ddr_addr: 0x2D, port_addr: 0x2E };
const PORT_F: PortDesc = PortDesc { pin_addr: 0x2F, ddr_addr: 0x30, port_addr: 0x31 };
const PORT_G: PortDesc = PortDesc { pin_addr: 0x32, ddr_addr: 0x33, port_addr: 0x34 };
const PORT_H: PortDesc = PortDesc { pin_addr: 0x100, ddr_addr: 0x101, port_addr: 0x102 };
const PORT_J: PortDesc = PortDesc { pin_addr: 0x103, ddr_addr: 0x104, port_addr: 0x105 };
const PORT_K: PortDesc = PortDesc { pin_addr: 0x106, ddr_addr: 0x107, port_addr: 0x108 };
const PORT_L: PortDesc = PortDesc { pin_addr: 0x109, ddr_addr: 0x10A, port_addr: 0x10B };

const ALL_PORTS: [PortDesc; 11] = [
    PORT_A, PORT_B, PORT_C, PORT_D, PORT_E, PORT_F, PORT_G, PORT_H, PORT_J, PORT_K, PORT_L,
];

// Alamat register I/O & Extended I/O (dalam ruang data 0x0000..)
const TIFR0: usize = 0x35;
const TIFR1: usize = 0x36;
const TCCR0A: usize = 0x44;
const TCCR0B: usize = 0x45;
const TCNT0: usize = 0x46;
const OCR0A: usize = 0x47;
const OCR0B: usize = 0x48;
const SPSR: usize = 0x4D;
const SPDR: usize = 0x4E;
const RAMPZ: usize = 0x5B;
const EIND: usize = 0x5C;
const SPL: usize = 0x5D;
const SPH: usize = 0x5E;
const SREG: usize = 0x5F;
const TIMSK0: usize = 0x6E;
const TIMSK1: usize = 0x6F;
const ADCL: usize = 0x78;
const ADCH: usize = 0x79;
const ADCSRA: usize = 0x7A;
const ADCSRB: usize = 0x7B;
const ADMUX: usize = 0x7C;
const TCCR1A: usize = 0x80;
const TCCR1B: usize = 0x81;
const TCNT1L: usize = 0x84;
const TCNT1H: usize = 0x85;
const OCR1AL: usize = 0x88;
const OCR1AH: usize = 0x89;
const OCR1BL: usize = 0x8A;
const TCCR2A: usize = 0xB0;
const OCR2A: usize = 0xB3;
const OCR2B: usize = 0xB4;
const TWSR: usize = 0xB9;
const TWDR: usize = 0xBB;
const TWCR: usize = 0xBC;
const UCSR0A: usize = 0xC0;
const UCSR0B: usize = 0xC1;
const UBRR0L: usize = 0xC4;
const UBRR0H: usize = 0xC5;
const UDR0: usize = 0xC6;

#[derive(Clone, Debug)]
pub struct Hcsr04Link {
    pub trig_pin: usize,
    pub echo_pin: usize,
    pub distance_cm: f64,
    pub echo_start_cyc: u64,
    pub echo_end_cyc: u64,
}

#[derive(Clone, Debug)]
pub struct Dht11Link {
    pub uid: String,
    pub data_pin: usize,
    pub is_dht22: bool,
    pub temp_c: f32,
    pub humidity: f32,
    pub host_low_start: u64,
    pub was_out_low: bool,
    pub tx_start_cyc: u64,
    pub tx_edges: Vec<(u64, bool)>,
    pub tx_idx: usize,
}

#[derive(Clone, Debug)]
pub struct Ds18b20Link {
    pub uid: String,
    pub data_pin: usize,
    pub temp_c: f32,
    pub was_out_low: bool,
    pub low_start_cyc: u64,
    pub presence_end_cyc: u64,
    pub rx_byte: u8,
    pub rx_bits: u8,
    pub rom_skipped: bool,
    pub tx_bytes: Vec<u8>,
    pub tx_byte_idx: usize,
    pub tx_bit_idx: u8,
    pub tx_pulse_end_cyc: u64,
}

impl Ds18b20Link {
    pub fn new(uid: String, data_pin: usize, temp_c: f32) -> Self {
        Self {
            uid,
            data_pin,
            temp_c,
            was_out_low: false,
            low_start_cyc: 0,
            presence_end_cyc: 0,
            rx_byte: 0,
            rx_bits: 0,
            rom_skipped: false,
            tx_bytes: Vec::new(),
            tx_byte_idx: 0,
            tx_bit_idx: 0,
            tx_pulse_end_cyc: 0,
        }
    }

    pub fn reset_bus(&mut self) {
        self.rx_byte = 0;
        self.rx_bits = 0;
        self.rom_skipped = false;
        self.tx_bytes.clear();
        self.tx_byte_idx = 0;
        self.tx_bit_idx = 0;
        self.tx_pulse_end_cyc = 0;
    }
}

#[derive(Clone, Debug)]
pub struct Tcs3200Link {
    pub uid: String,
    pub s0_pin: Option<usize>,
    pub s1_pin: Option<usize>,
    pub s2_pin: Option<usize>,
    pub s3_pin: Option<usize>,
    pub oe_pin: Option<usize>,
    pub out_pin: Option<usize>,
    pub s0_rail_high: bool,
    pub s1_rail_high: bool,
    pub s2_rail_high: bool,
    pub s3_rail_high: bool,
    pub oe_rail_high: bool,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub out_high: bool,
    pub next_toggle_cyc: u64,
}

#[derive(Clone, Debug)]
pub struct GpsNeo6mLink {
    pub uid: String,
    pub lat: f32,
    pub lon: f32,
    pub sats: u8,
    pub uart_wired: bool,
    pub last_emit_cyc: u64,
    pub last_nmea: String,
}

#[derive(Clone, Debug)]
pub struct St7735Link {
    pub uid: String,
    pub cs_pin: usize,
    pub dc_pin: usize,
    pub rst_pin: Option<usize>,
    pub decoder: St7735Decoder,
}

#[derive(Clone, Debug)]
pub struct SdCardLink {
    pub uid: String,
    pub cs_pin: usize,
    pub state: SdCardState,
}

#[derive(Clone, Debug)]
pub struct Tm1637Link {
    pub uid: String,
    pub clk_pin: usize,
    pub dio_pin: usize,
    pub last_clk_high: bool,
    pub last_dio_high: bool,
    pub in_frame: bool,
    pub bit_idx: u8,
    pub cur_byte: u8,
    pub ack_pending: bool,
    pub ack_low: bool,
    pub decoder: Tm1637Decoder,
}

impl Tm1637Link {
    pub fn new(uid: String, clk_pin: usize, dio_pin: usize) -> Self {
        Self {
            uid,
            clk_pin,
            dio_pin,
            last_clk_high: true,
            last_dio_high: true,
            in_frame: false,
            bit_idx: 0,
            cur_byte: 0,
            ack_pending: false,
            ack_low: false,
            decoder: Tm1637Decoder::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct NeoPixelLink {
    pub uid: String,
    pub din_pin: usize,
    pub was_high: bool,
    pub rise_cyc: u64,
    pub fall_cyc: u64,
    pub cur_byte: u8,
    pub bit_cnt: u8,
    pub cur_grb: [u8; 3],
    pub byte_in_px: u8,
    pub pending: [[u8; 3]; 8],
    pub px_idx: usize,
    pub displayed: [[u8; 3]; 8],
}

impl NeoPixelLink {
    pub fn new(uid: String, din_pin: usize) -> Self {
        Self {
            uid,
            din_pin,
            was_high: false,
            rise_cyc: 0,
            fall_cyc: 0,
            cur_byte: 0,
            bit_cnt: 0,
            cur_grb: [0; 3],
            byte_in_px: 0,
            pending: [[0; 3]; 8],
            px_idx: 0,
            displayed: [[0; 3]; 8],
        }
    }

    pub fn latch_if_idle(&mut self, cycles: u64) {
        if self.px_idx > 0 && cycles.saturating_sub(self.fall_cyc) >= 800 {
            for i in 0..self.px_idx.min(8) {
                self.displayed[i] = self.pending[i];
            }
            self.px_idx = 0;
            self.bit_cnt = 0;
            self.cur_byte = 0;
            self.byte_in_px = 0;
        }
    }

    pub fn hex_colors(&self) -> Vec<String> {
        self.displayed
            .iter()
            .map(|&[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct Max7219Link {
    pub uid: String,
    pub din_pin: usize,
    pub clk_pin: usize,
    pub cs_pin: usize,
    pub last_clk_high: bool,
    pub last_cs_high: bool,
    pub decoder: Max7219Decoder,
}

impl Max7219Link {
    pub fn new(uid: String, din_pin: usize, clk_pin: usize, cs_pin: usize) -> Self {
        Self {
            uid,
            din_pin,
            clk_pin,
            cs_pin,
            last_clk_high: false,
            last_cs_high: true,
            decoder: Max7219Decoder::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Mfrc522Link {
    pub uid: String,
    pub cs_pin: usize,
    pub rst_pin: Option<usize>,
    pub state: Mfrc522State,
}

impl Mfrc522Link {
    pub fn new(uid: String, cs_pin: usize, rst_pin: Option<usize>) -> Self {
        Self {
            uid,
            cs_pin,
            rst_pin,
            state: Mfrc522State::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StepperLink {
    pub uid: String,
    pub pins: [usize; 4],
    pub last_coil: u8,
    pub step_pos: i32,
}

impl StepperLink {
    pub fn new(uid: String, pins: [usize; 4]) -> Self {
        Self {
            uid,
            pins,
            last_coil: 0,
            step_pos: 0,
        }
    }

    pub fn angle_deg(&self) -> f32 {
        // 28BYJ-48 ~64 half-steps per visual rotor revolution (keep crisp visible turn per command)
        ((self.step_pos as f32) * (360.0 / 64.0)).rem_euclid(360.0)
    }
}

#[derive(Clone, Debug)]
pub struct EncoderLink {
    pub uid: String,
    pub clk_pin: usize,
    pub dt_pin: usize,
    pub last_prop_step: i32,
    pub phase: u8,
    pub queue: VecDeque<u8>,
    pub next_edge_cyc: u64,
}

impl EncoderLink {
    pub fn new(uid: String, clk_pin: usize, dt_pin: usize, initial_step: i32) -> Self {
        Self {
            uid,
            clk_pin,
            dt_pin,
            last_prop_step: initial_step,
            phase: 0,
            queue: VecDeque::new(),
            next_edge_cyc: 0,
        }
    }

    pub fn push_delta(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        let dir: i8 = if delta > 0 { 1 } else { -1 };
        let steps = delta.unsigned_abs().min(20);
        for _ in 0..steps {
            // 1 detent = 4 quadrature transitions (0 -> 1 -> 2 -> 3 -> 0)
            for _ in 0..4 {
                self.phase = ((self.phase as i8 + dir).rem_euclid(4)) as u8;
                self.queue.push_back(self.phase);
            }
        }
    }

    pub fn levels(&self) -> (bool, bool) {
        // Gray code aktif-LOW: 00 -> HH, 01 -> LH, 10 -> LL, 11 -> HL
        match self.phase & 3 {
            0 => (true, true),
            1 => (false, true),
            2 => (false, false),
            _ => (true, false),
        }
    }
}

#[derive(Clone, Debug)]
pub struct WaterTankLink {
    pub uid: String,
    pub pump_pin: Option<usize>,
    pub lvl_pin: Option<usize>,
    pub level_pct: f32,
    pub last_prop_level: f32,
    pub pump_on: bool,
    pub last_cyc: u64,
}

#[derive(Clone)]
pub struct AvrMcu {
    pub kind: McuKind,
    flash: Arc<Vec<u16>>,
    data: Vec<u8>,
    pub pc: usize, // word address
    pub cycles: u64,
    timer0_accum: u32,
    timer1_accum: u32,
    twi_countdown: u16,
    twi_pending_status: u8,
    twi_addr: u8,
    twi_is_read: bool,
    twi_read_byte: u8,
    twi_last_0x68_target: u8, // 0=none, 1=ds3231, 2=mpu6050
    twi_tx_buf: Vec<u8>,
    pub i2c_transactions: Vec<(u8, Vec<u8>)>,
    pub has_lcd1602: bool,
    pub has_lcd2004: bool,
    pub has_oled_ssd1306: bool,
    pub has_ds3231: bool,
    pub has_mpu6050: bool,
    pub has_bme280: bool,
    pub has_bh1750: bool,
    pub has_ina219: bool,
    pub rtc_ds3231: RtcDs3231State,
    pub mpu6050: Mpu6050State,
    pub bme280: Bme280State,
    pub bh1750: Bh1750State,
    pub ina219: Ina219State,
    pub pin_last_high: [bool; 70],
    pub pin_rise_cycle: [u64; 70],
    pub pin_last_pulse_us: [f64; 70],
    pub hcsr04_links: Vec<Hcsr04Link>,
    pub dht11_links: Vec<Dht11Link>,
    pub tm1637_links: Vec<Tm1637Link>,
    pub neopixel_links: Vec<NeoPixelLink>,
    pub led_matrix_links: Vec<Max7219Link>,
    pub rfid_links: Vec<Mfrc522Link>,
    pub stepper_links: Vec<StepperLink>,
    pub encoder_links: Vec<EncoderLink>,
    pub water_tank_links: Vec<WaterTankLink>,
    pub ds18b20_links: Vec<Ds18b20Link>,
    pub tcs3200_links: Vec<Tcs3200Link>,
    pub gps_links: Vec<GpsNeo6mLink>,
    pub tft_links: Vec<St7735Link>,
    pub sd_links: Vec<SdCardLink>,
    adc_countdown: u16,
    sei_delay: bool,
    halted: bool,
    pub serial_tx: Vec<u8>,
    serial_rx: VecDeque<u8>,
    /// Tegangan luar untuk setiap pin Arduino (indeks 0..70), diperbarui dari solver SPICE-Lite
    pub external_voltages: [f32; 70],
    /// Nilai voltase analog mentah A0..A15 (0.0..5.0)
    pub analog_voltages: [f32; 16],
    /// Breakpoint dalam word address (PC)
    pub breakpoints: Vec<usize>,
    /// Byte address breakpoint yang baru saja terpicu
    pub hit_breakpoint: Option<u32>,
    logic_events: Vec<LogicEvent>,
    last_logic_mask: u32,
    proto_events: Vec<ProtoEvent>,
}

impl AvrMcu {
    pub fn new(kind: McuKind, flash: Vec<u16>) -> Self {
        let mut mcu = Self {
            kind,
            flash: Arc::new(flash),
            data: vec![0u8; kind.ram_end()],
            pc: 0,
            cycles: 0,
            timer0_accum: 0,
            timer1_accum: 0,
            twi_countdown: 0,
            twi_pending_status: 0xF8,
            twi_addr: 0,
            twi_is_read: false,
            twi_read_byte: 0,
            twi_last_0x68_target: 0,
            twi_tx_buf: Vec::new(),
            i2c_transactions: Vec::new(),
            has_lcd1602: false,
            has_lcd2004: false,
            has_oled_ssd1306: false,
            has_ds3231: false,
            has_mpu6050: false,
            has_bme280: false,
            has_bh1750: false,
            has_ina219: false,
            rtc_ds3231: RtcDs3231State::default(),
            mpu6050: Mpu6050State::default(),
            bme280: Bme280State::default(),
            bh1750: Bh1750State::default(),
            ina219: Ina219State::default(),
            pin_last_high: [false; 70],
            pin_rise_cycle: [0; 70],
            pin_last_pulse_us: [0.0; 70],
            hcsr04_links: Vec::new(),
            dht11_links: Vec::new(),
            tm1637_links: Vec::new(),
            neopixel_links: Vec::new(),
            led_matrix_links: Vec::new(),
            rfid_links: Vec::new(),
            stepper_links: Vec::new(),
            encoder_links: Vec::new(),
            water_tank_links: Vec::new(),
            ds18b20_links: Vec::new(),
            tcs3200_links: Vec::new(),
            gps_links: Vec::new(),
            tft_links: Vec::new(),
            sd_links: Vec::new(),
            adc_countdown: 0,
            sei_delay: false,
            halted: false,
            serial_tx: Vec::new(),
            serial_rx: VecDeque::new(),
            external_voltages: [0.0; 70],
            analog_voltages: [0.0; 16],
            breakpoints: Vec::new(),
            hit_breakpoint: None,
            logic_events: Vec::new(),
            last_logic_mask: 0,
            proto_events: Vec::new(),
        };
        mcu.reset();
        mcu
    }

    pub fn reset(&mut self) {
        self.data.fill(0);
        self.pc = 0;
        self.cycles = 0;
        self.timer0_accum = 0;
        self.timer1_accum = 0;
        self.twi_countdown = 0;
        self.twi_pending_status = 0xF8;
        self.twi_addr = 0;
        self.twi_is_read = false;
        self.twi_read_byte = 0;
        self.twi_last_0x68_target = 0;
        self.twi_tx_buf.clear();
        self.i2c_transactions.clear();
        self.pin_last_high = [false; 70];
        self.pin_rise_cycle = [0; 70];
        self.pin_last_pulse_us = [0.0; 70];
        for h in &mut self.hcsr04_links {
            h.echo_start_cyc = 0;
            h.echo_end_cyc = 0;
        }
        for d in &mut self.dht11_links {
            d.was_out_low = false;
            d.host_low_start = 0;
            d.tx_edges.clear();
            d.tx_idx = 0;
        }
        for t in &mut self.tm1637_links {
            t.last_clk_high = true;
            t.last_dio_high = true;
            t.in_frame = false;
            t.bit_idx = 0;
            t.cur_byte = 0;
            t.ack_pending = false;
            t.ack_low = false;
            t.decoder.reset();
        }
        for n in &mut self.neopixel_links {
            n.was_high = false;
            n.rise_cyc = 0;
            n.fall_cyc = 0;
            n.cur_byte = 0;
            n.bit_cnt = 0;
            n.cur_grb = [0; 3];
            n.byte_in_px = 0;
            n.pending = [[0; 3]; 8];
            n.px_idx = 0;
            n.displayed = [[0; 3]; 8];
        }
        for m in &mut self.led_matrix_links {
            m.last_clk_high = false;
            m.last_cs_high = true;
            m.decoder.reset();
        }
        for r in &mut self.rfid_links {
            r.state.reset();
        }
        for s in &mut self.stepper_links {
            s.last_coil = 0;
            s.step_pos = 0;
        }
        for e in &mut self.encoder_links {
            e.phase = 0;
            e.queue.clear();
            e.next_edge_cyc = 0;
        }
        for w in &mut self.water_tank_links {
            w.pump_on = false;
            w.last_cyc = 0;
        }
        for d in &mut self.ds18b20_links {
            d.was_out_low = false;
            d.reset_bus();
        }
        for c in &mut self.tcs3200_links {
            c.out_high = false;
            c.next_toggle_cyc = 0;
        }
        for g in &mut self.gps_links {
            g.last_emit_cyc = 0;
            g.last_nmea.clear();
        }
        for t in &mut self.tft_links {
            t.decoder.reset();
        }
        for s in &mut self.sd_links {
            s.state.reset();
        }
        self.bme280.reset();
        self.bh1750.reset();
        self.ina219.reset();
        self.adc_countdown = 0;
        self.sei_delay = false;
        self.halted = false;
        self.serial_tx.clear();
        self.serial_rx.clear();
        self.hit_breakpoint = None;
        self.logic_events.clear();
        self.last_logic_mask = 0;
        self.proto_events.clear();
        let sp_init = (self.kind.ram_end() - 1) as u16;
        self.data[SPL] = (sp_init & 0xFF) as u8;
        self.data[SPH] = (sp_init >> 8) as u8;
        // UDRE0 = 1 saat reset agar HardwareSerial siap kirim
        self.data[UCSR0A] = 0x20;
        self.data[TWSR] = 0xF8;
    }

    pub fn take_i2c_transactions(&mut self) -> Vec<(u8, Vec<u8>)> {
        std::mem::take(&mut self.i2c_transactions)
    }

    pub fn set_breakpoints_bytes(&mut self, addrs: &[u32]) {
        self.breakpoints = addrs.iter().map(|&a| (a / 2) as usize).collect();
        self.hit_breakpoint = None;
    }

    pub fn current_pin_mask(&self) -> u32 {
        let mut mask = 0u32;
        for p in 0..20usize {
            if let Some((port, bit)) = self.map_arduino_pin(p) {
                let ddr_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                let high = if ddr_out {
                    (self.data[port.port_addr] >> bit) & 1 == 1
                } else {
                    self.external_voltages[p] >= 2.2
                };
                if high {
                    mask |= 1 << p;
                }
            }
        }
        mask
    }

    fn record_logic_sample(&mut self) {
        let mask = self.current_pin_mask();
        if self.logic_events.is_empty() || mask != self.last_logic_mask {
            self.last_logic_mask = mask;
            if self.logic_events.len() < 2048 {
                let cyc = self
                    .logic_events
                    .last()
                    .map(|e| e.cyc + 1)
                    .unwrap_or(self.cycles)
                    .max(self.cycles);
                self.logic_events.push(LogicEvent { cyc, mask });
            }
        }
    }

    fn record_proto(&mut self, bus: &'static str, summary: String) {
        if self.proto_events.len() < 128 {
            self.proto_events.push(ProtoEvent {
                cyc: self.cycles,
                bus,
                summary,
            });
        }
    }

    /// Sintesis gelombang SCK (D13) & MOSI (D11) MSB-first untuk Logic Analyzer & .vcd.
    /// shortcut: hanya mode 0 (CPOL=0, CPHA=0) pada kanal D11/D13; upgrade bila simulasi slave SPI penuh dibutuhkan.
    fn synthesize_spi_wave(&mut self, byte: u8) {
        let base_mask = self.current_pin_mask();
        let sck_bit = 1u32 << 13;
        let mosi_bit = 1u32 << 11;
        let mut t = self
            .logic_events
            .last()
            .map(|e| e.cyc + 2)
            .unwrap_or(self.cycles)
            .max(self.cycles);
        for i in (0..8).rev() {
            if self.logic_events.len() >= 2046 {
                break;
            }
            let mosi_on = ((byte >> i) & 1) != 0;
            let low_mask = (base_mask & !(sck_bit | mosi_bit)) | if mosi_on { mosi_bit } else { 0 };
            let high_mask = low_mask | sck_bit;
            // Tepi naik SCK (data di-sample saat rising edge) lalu tepi turun
            self.logic_events.push(LogicEvent { cyc: t, mask: high_mask });
            t += 2;
            self.logic_events.push(LogicEvent { cyc: t, mask: low_mask });
            t += 2;
        }
        if self.logic_events.len() < 2048 {
            self.logic_events.push(LogicEvent { cyc: t, mask: base_mask });
        }
        self.last_logic_mask = base_mask;
    }

    pub fn take_logic_trace(&mut self) -> LogicTraceBatch {
        let current_mask = self.current_pin_mask();
        let events = std::mem::take(&mut self.logic_events);
        let proto = std::mem::take(&mut self.proto_events);
        LogicTraceBatch {
            events,
            proto,
            current_mask,
            cycles: self.cycles,
        }
    }

    pub fn debug_state(&self) -> DebugState {
        let op = self.fetch(self.pc);
        let next = self.fetch(self.pc + 1);
        let mut regs = [0u8; 32];
        regs.copy_from_slice(&self.data[0..32]);
        DebugState {
            pc_bytes: (self.pc * 2) as u32,
            pc_words: self.pc as u32,
            opcode: op,
            mnemonic: disasm_avr(op, next, self.pc),
            sp: self.sp() as u16,
            sreg: self.data[SREG],
            regs,
            cycles: self.cycles,
            sim_time_ms: self.cycles as f64 / 16_000.0,
            halted: self.halted,
            hit_breakpoint: self.hit_breakpoint,
            breakpoints: self.breakpoints.iter().map(|&w| (w * 2) as u32).collect(),
            data_len: self.data.len() as u32,
            sram_start: self.kind.sram_start() as u32,
            history_index: 0,
            history_len: 0,
        }
    }

    /// Membaca jendela ruang data (register, I/O, SRAM) secara aman untuk hex dump.
    pub fn read_memory(&self, start: usize, len: usize) -> Vec<u8> {
        if start >= self.data.len() || len == 0 {
            return Vec::new();
        }
        let end = start.saturating_add(len.min(512)).min(self.data.len());
        self.data[start..end].to_vec()
    }

    fn track_pin_edges(&mut self) {
        let max_pin = match self.kind {
            McuKind::Atmega328p => 20,
            McuKind::Atmega2560 => 70,
        };
        for p in 0..max_pin {
            if let Some((port, bit)) = self.map_arduino_pin(p) {
                let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                if !is_out {
                    continue;
                }
                let high = (self.data[port.port_addr] >> bit) & 1 == 1;
                let was_high = self.pin_last_high[p];
                if high && !was_high {
                    self.pin_rise_cycle[p] = self.cycles;
                } else if !high && was_high {
                    let dur_cyc = self.cycles.saturating_sub(self.pin_rise_cycle[p]);
                    let dur_us = dur_cyc as f64 / 16.0;
                    self.pin_last_pulse_us[p] = dur_us;
                    // Deteksi pulsa TRIG HC-SR04 (>= 8 us)
                    if dur_us >= 8.0 && dur_us <= 200.0 {
                        for h in &mut self.hcsr04_links {
                            if h.trig_pin == p {
                                let echo_us = (h.distance_cm.clamp(2.0, 400.0) * 58.0) as u64;
                                h.echo_start_cyc = self.cycles + 1600; // +100 us delay
                                h.echo_end_cyc = h.echo_start_cyc + echo_us * 16;
                            }
                        }
                    }
                }
                self.pin_last_high[p] = high;
            }
        }

        // DHT11 single-wire: host menahan OUTPUT LOW >= 800 us lalu melepas ke INPUT
        for i in 0..self.dht11_links.len() {
            let data_pin = self.dht11_links[i].data_pin;
            if let Some((port, bit)) = self.map_arduino_pin(data_pin) {
                let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                let port_high = (self.data[port.port_addr] >> bit) & 1 == 1;
                let out_low = is_out && !port_high;
                let d = &mut self.dht11_links[i];
                if out_low && !d.was_out_low {
                    d.host_low_start = self.cycles;
                } else if !out_low && d.was_out_low {
                    let held = self.cycles.saturating_sub(d.host_low_start);
                    if held >= 800 * 16 {
                        d.tx_start_cyc = self.cycles;
                        d.tx_edges = if d.is_dht22 {
                            build_dht22_waveform(d.humidity, d.temp_c)
                        } else {
                            let hum = d.humidity.round().clamp(20.0, 90.0) as u8;
                            let temp = d.temp_c.round().clamp(0.0, 50.0) as u8;
                            build_dht11_waveform(hum, temp)
                        };
                        d.tx_idx = 0;
                    }
                }
                d.was_out_low = out_low;
            }
        }

        // DS18B20 Dallas 1-Wire: deteksi reset >= 400 us, bit write/read slot
        for i in 0..self.ds18b20_links.len() {
            let data_pin = self.ds18b20_links[i].data_pin;
            let Some((port, bit)) = self.map_arduino_pin(data_pin) else { continue; };
            let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
            let port_high = (self.data[port.port_addr] >> bit) & 1 == 1;
            let out_low = is_out && !port_high;
            let cyc = self.cycles;
            let d = &mut self.ds18b20_links[i];
            if out_low && !d.was_out_low {
                d.low_start_cyc = cyc;
                // Jika sedang mengirim scratchpad, siapkan pulsa 0 bila bit saat ini = 0
                if d.tx_byte_idx < d.tx_bytes.len() {
                    let b = d.tx_bytes[d.tx_byte_idx];
                    let bit_val = (b >> d.tx_bit_idx) & 1;
                    if bit_val == 0 {
                        d.tx_pulse_end_cyc = cyc + 30 * 16;
                    } else {
                        d.tx_pulse_end_cyc = 0;
                    }
                    d.tx_bit_idx += 1;
                    if d.tx_bit_idx >= 8 {
                        d.tx_bit_idx = 0;
                        d.tx_byte_idx += 1;
                    }
                }
            } else if !out_low && d.was_out_low {
                let held = cyc.saturating_sub(d.low_start_cyc);
                if held >= 400 * 16 {
                    // Reset pulse -> presence pulse 120 us setelah 60 us
                    d.reset_bus();
                    d.presence_end_cyc = cyc + 180 * 16;
                } else if d.tx_byte_idx >= d.tx_bytes.len() && held >= 16 {
                    // Slot tulis: LOW < 18 us = '1', >= 18 us = '0'
                    let bit_in = if held < 18 * 16 { 1u8 } else { 0u8 };
                    d.rx_byte |= bit_in << d.rx_bits;
                    d.rx_bits += 1;
                    if d.rx_bits >= 8 {
                        let cmd = d.rx_byte;
                        d.rx_byte = 0;
                        d.rx_bits = 0;
                        if cmd == 0xCC {
                            d.rom_skipped = true;
                        } else if d.rom_skipped && cmd == 0xBE {
                            d.tx_bytes = build_ds18b20_scratchpad(d.temp_c).to_vec();
                            d.tx_byte_idx = 0;
                            d.tx_bit_idx = 0;
                        }
                    }
                }
            }
            d.was_out_low = out_low;
        }

        // TFT ST7735 hardware reset pin (active LOW)
        for i in 0..self.tft_links.len() {
            if let Some(rp) = self.tft_links[i].rst_pin {
                if let Some((port, bit)) = self.map_arduino_pin(rp) {
                    let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                    let low = is_out && ((self.data[port.port_addr] >> bit) & 1 == 0);
                    if low {
                        self.tft_links[i].decoder.reset();
                    }
                }
            }
        }

        // TM1637 open-drain 2-wire: OUTPUT LOW = 0, INPUT = pulled HIGH
        for i in 0..self.tm1637_links.len() {
            let (clk_pin, dio_pin) = (self.tm1637_links[i].clk_pin, self.tm1637_links[i].dio_pin);
            let (Some((cp, cb)), Some((dp, db))) =
                (self.map_arduino_pin(clk_pin), self.map_arduino_pin(dio_pin))
            else {
                continue;
            };
            let clk_out = (self.data[cp.ddr_addr] >> cb) & 1 == 1;
            let clk_port = (self.data[cp.port_addr] >> cb) & 1 == 1;
            let clk_high = !clk_out || clk_port;

            let dio_out = (self.data[dp.ddr_addr] >> db) & 1 == 1;
            let dio_port = (self.data[dp.port_addr] >> db) & 1 == 1;
            let dio_high = !dio_out || dio_port;

            let t = &mut self.tm1637_links[i];
            let clk_rise = clk_high && !t.last_clk_high;
            let clk_fall = !clk_high && t.last_clk_high;
            let dio_rise = dio_high && !t.last_dio_high;
            let dio_fall = !dio_high && t.last_dio_high;

            if clk_high && t.last_clk_high {
                if dio_fall {
                    t.in_frame = true;
                    t.bit_idx = 0;
                    t.cur_byte = 0;
                    t.ack_pending = false;
                    t.ack_low = false;
                } else if dio_rise && t.in_frame && !t.ack_low {
                    t.in_frame = false;
                    t.ack_pending = false;
                    t.ack_low = false;
                    t.decoder.end_frame();
                }
            }

            if t.in_frame {
                if clk_rise && t.bit_idx < 8 {
                    if dio_high {
                        t.cur_byte |= 1 << t.bit_idx;
                    }
                    t.bit_idx += 1;
                    if t.bit_idx == 8 {
                        t.decoder.push_byte(t.cur_byte);
                        t.ack_pending = true;
                    }
                } else if clk_fall {
                    if t.bit_idx == 8 && t.ack_pending {
                        t.ack_low = true;
                        t.ack_pending = false;
                        t.bit_idx = 9;
                    } else if t.bit_idx == 9 {
                        t.ack_low = false;
                        t.bit_idx = 0;
                        t.cur_byte = 0;
                    }
                }
            }

            t.last_clk_high = clk_high;
            t.last_dio_high = dio_high;
        }

        // NeoPixel WS2812B 1-wire timing (8 LED GRB MSB-first)
        for i in 0..self.neopixel_links.len() {
            let din_pin = self.neopixel_links[i].din_pin;
            if let Some((port, bit)) = self.map_arduino_pin(din_pin) {
                let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                let high = is_out && ((self.data[port.port_addr] >> bit) & 1 == 1);
                let n = &mut self.neopixel_links[i];
                if high && !n.was_high {
                    if n.px_idx > 0 && self.cycles.saturating_sub(n.fall_cyc) >= 800 {
                        n.latch_if_idle(self.cycles);
                    }
                    n.rise_cyc = self.cycles;
                } else if !high && n.was_high {
                    let high_cyc = self.cycles.saturating_sub(n.rise_cyc);
                    if (1..=40).contains(&high_cyc) {
                        let bit_val = if high_cyc >= 7 { 1 } else { 0 };
                        n.cur_byte = (n.cur_byte << 1) | bit_val;
                        n.bit_cnt += 1;
                        if n.bit_cnt == 8 {
                            n.cur_grb[n.byte_in_px as usize] = n.cur_byte;
                            n.cur_byte = 0;
                            n.bit_cnt = 0;
                            n.byte_in_px += 1;
                            if n.byte_in_px == 3 {
                                if n.px_idx < 8 {
                                    // WS2812B mengirim GRB -> simpan RGB
                                    n.pending[n.px_idx] = [n.cur_grb[1], n.cur_grb[0], n.cur_grb[2]];
                                }
                                n.px_idx += 1;
                                n.byte_in_px = 0;
                            }
                        }
                    }
                    n.fall_cyc = self.cycles;
                }
                n.was_high = high;
            }
        }

        // MAX7219 LED Matrix 8x8 (bit-bang 16-bit MSB-first pada DIN/CLK/CS)
        for i in 0..self.led_matrix_links.len() {
            let (din_pin, clk_pin, cs_pin) = (
                self.led_matrix_links[i].din_pin,
                self.led_matrix_links[i].clk_pin,
                self.led_matrix_links[i].cs_pin,
            );
            let (Some((dp, db)), Some((cp, cb)), Some((sp, sb))) = (
                self.map_arduino_pin(din_pin),
                self.map_arduino_pin(clk_pin),
                self.map_arduino_pin(cs_pin),
            ) else {
                continue;
            };
            let din_high = (self.data[dp.port_addr] >> db) & 1 == 1;
            let clk_high = (self.data[cp.port_addr] >> cb) & 1 == 1;
            let cs_out = (self.data[sp.ddr_addr] >> sb) & 1 == 1;
            let cs_high = !cs_out || ((self.data[sp.port_addr] >> sb) & 1 == 1);
            let m = &mut self.led_matrix_links[i];
            if !cs_high && clk_high && !m.last_clk_high {
                m.decoder.shift_bit(din_high);
            }
            if cs_high && !m.last_cs_high {
                m.decoder.latch();
            }
            m.last_clk_high = clk_high;
            m.last_cs_high = cs_high;
        }

        // RFID RC522: reset header SPI saat CS/SDA naik ke HIGH, reset chip saat RST LOW
        for i in 0..self.rfid_links.len() {
            let (cs_pin, rst_pin) = (self.rfid_links[i].cs_pin, self.rfid_links[i].rst_pin);
            if let Some((sp, sb)) = self.map_arduino_pin(cs_pin) {
                let cs_out = (self.data[sp.ddr_addr] >> sb) & 1 == 1;
                let cs_high = !cs_out || ((self.data[sp.port_addr] >> sb) & 1 == 1);
                if cs_high {
                    self.rfid_links[i].state.cs_high();
                }
            }
            if let Some(rp) = rst_pin {
                if let Some((rport, rb)) = self.map_arduino_pin(rp) {
                    let rst_out = (self.data[rport.ddr_addr] >> rb) & 1 == 1;
                    let rst_high = !rst_out || ((self.data[rport.port_addr] >> rb) & 1 == 1);
                    if !rst_high {
                        self.rfid_links[i].state.reset();
                    }
                }
            }
        }

        // Stepper 28BYJ-48: deteksi urutan fasa 4 koil (IN1..IN4)
        for i in 0..self.stepper_links.len() {
            let pins = self.stepper_links[i].pins;
            let mut coil = 0u8;
            for (bit_i, &p) in pins.iter().enumerate() {
                if let Some((port, bit)) = self.map_arduino_pin(p) {
                    let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                    if is_out && ((self.data[port.port_addr] >> bit) & 1 == 1) {
                        coil |= 1 << bit_i;
                    }
                }
            }
            let s = &mut self.stepper_links[i];
            if coil != 0 && coil != s.last_coil {
                // Urutan full-step 2-koil Arduino Stepper.h (bit0=in1..bit3=in4):
                // (1,0,1,0)=0b0101 -> (0,1,1,0)=0b0110 -> (0,1,0,1)=0b1010 -> (1,0,0,1)=0b1001
                const FULL_SEQ: [u8; 4] = [0b0101, 0b0110, 0b1010, 0b1001];
                // Urutan half-step 28BYJ-48 (ULN2003 / AccelStepper)
                const HALF_SEQ: [u8; 8] = [0b0001, 0b0011, 0b0010, 0b0110, 0b0100, 0b1100, 0b1000, 0b1001];
                if FULL_SEQ.contains(&coil) {
                    if let (Some(prev_i), Some(cur_i)) = (
                        FULL_SEQ.iter().position(|&v| v == s.last_coil),
                        FULL_SEQ.iter().position(|&v| v == coil),
                    ) {
                        let diff = (cur_i as i32 - prev_i as i32).rem_euclid(4);
                        let delta = match diff {
                            1 => 2,
                            3 => -2,
                            2 => 4,
                            _ => 0,
                        };
                        s.step_pos += delta;
                    }
                    s.last_coil = coil;
                } else if !FULL_SEQ.contains(&s.last_coil) {
                    if let (Some(prev_i), Some(cur_i)) = (
                        HALF_SEQ.iter().position(|&v| v == s.last_coil),
                        HALF_SEQ.iter().position(|&v| v == coil),
                    ) {
                        let diff = (cur_i as i32 - prev_i as i32).rem_euclid(8);
                        let delta = if diff <= 4 { diff } else { diff - 8 };
                        s.step_pos += delta;
                    }
                    s.last_coil = coil;
                }
            }
        }
        self.record_logic_sample();
    }

    pub fn push_serial_rx(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if self.serial_rx.len() < 512 {
                self.serial_rx.push_back(b);
                let ch = if (0x20..=0x7E).contains(&b) { format!(" '{}'", b as char) } else { String::new() };
                self.record_proto("UART", format!("RX 0x{b:02X}{ch}"));
            }
        }
        if !self.serial_rx.is_empty() {
            self.data[UCSR0A] |= 0x80; // RXC0
        }
    }

    pub fn take_serial_tx(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.serial_tx)
    }

    pub fn baud_rate(&self) -> u32 {
        let ubrr = (((self.data[UBRR0H] as u32) & 0x0F) << 8) | (self.data[UBRR0L] as u32);
        let u2x = (self.data[UCSR0A] & 0x02) != 0;
        let div = if u2x { 8 } else { 16 };
        if ubrr == 0 && self.data[UCSR0B] == 0 {
            return 9600;
        }
        (16_000_000u32 / (div * (ubrr + 1))).max(300)
    }

    pub fn set_external_pin_voltage(&mut self, pin_num: usize, voltage: f32) {
        if pin_num < self.external_voltages.len() {
            self.external_voltages[pin_num] = voltage;
        }
        let analog_idx = match self.kind {
            McuKind::Atmega328p if (14..=21).contains(&pin_num) => Some(pin_num - 14),
            McuKind::Atmega2560 if (54..=69).contains(&pin_num) => Some(pin_num - 54),
            _ => None,
        };
        if let Some(ai) = analog_idx {
            self.analog_voltages[ai] = voltage;
        }
    }

    /// Ambil status elektrik pin Arduino (output/input, pull-up, duty PWM 0..1)
    pub fn pin_state(&self, pin_num: usize) -> PinElectricalState {
        let Some((port, bit)) = self.map_arduino_pin(pin_num) else {
            return PinElectricalState::default();
        };
        let ddr = (self.data[port.ddr_addr] >> bit) & 1 == 1;
        let port_val = (self.data[port.port_addr] >> bit) & 1 == 1;
        if !ddr {
            return PinElectricalState {
                is_output: false,
                pullup: port_val,
                drive_level: if port_val { 1.0 } else { 0.0 },
            };
        }
        let pwm = self.pwm_duty_for_pin(pin_num);
        PinElectricalState {
            is_output: true,
            pullup: false,
            drive_level: pwm.unwrap_or(if port_val { 1.0 } else { 0.0 }),
        }
    }

    fn pwm_duty_for_pin(&self, pin_num: usize) -> Option<f32> {
        match self.kind {
            McuKind::Atmega328p => match pin_num {
                6 if (self.data[TCCR0A] & 0xC0) != 0 => Some(self.data[OCR0A] as f32 / 255.0),
                5 if (self.data[TCCR0A] & 0x30) != 0 => Some(self.data[OCR0B] as f32 / 255.0),
                9 if (self.data[TCCR1A] & 0xC0) != 0 => Some(self.data[OCR1AL] as f32 / 255.0),
                10 if (self.data[TCCR1A] & 0x30) != 0 => Some(self.data[OCR1BL] as f32 / 255.0),
                11 if (self.data[TCCR2A] & 0xC0) != 0 => Some(self.data[OCR2A] as f32 / 255.0),
                3 if (self.data[TCCR2A] & 0x30) != 0 => Some(self.data[OCR2B] as f32 / 255.0),
                _ => None,
            },
            McuKind::Atmega2560 => match pin_num {
                13 if (self.data[TCCR0A] & 0xC0) != 0 => Some(self.data[OCR0A] as f32 / 255.0),
                4 if (self.data[TCCR0A] & 0x30) != 0 => Some(self.data[OCR0B] as f32 / 255.0),
                11 if (self.data[TCCR1A] & 0xC0) != 0 => Some(self.data[OCR1AL] as f32 / 255.0),
                12 if (self.data[TCCR1A] & 0x30) != 0 => Some(self.data[OCR1BL] as f32 / 255.0),
                10 if (self.data[TCCR2A] & 0xC0) != 0 => Some(self.data[OCR2A] as f32 / 255.0),
                9 if (self.data[TCCR2A] & 0x30) != 0 => Some(self.data[OCR2B] as f32 / 255.0),
                _ => None,
            },
        }
    }

    fn map_arduino_pin(&self, pin_num: usize) -> Option<(PortDesc, u8)> {
        match self.kind {
            McuKind::Atmega328p => match pin_num {
                0..=7 => Some((PORT_D, pin_num as u8)),
                8..=13 => Some((PORT_B, (pin_num - 8) as u8)),
                14..=19 => Some((PORT_C, (pin_num - 14) as u8)),
                _ => None,
            },
            McuKind::Atmega2560 => match pin_num {
                0 => Some((PORT_E, 0)),
                1 => Some((PORT_E, 1)),
                2 => Some((PORT_E, 4)),
                3 => Some((PORT_E, 5)),
                4 => Some((PORT_G, 5)),
                5 => Some((PORT_E, 3)),
                6..=9 => Some((PORT_H, (pin_num - 3) as u8)),
                10..=13 => Some((PORT_B, (pin_num - 6) as u8)),
                14 => Some((PORT_J, 1)),
                15 => Some((PORT_J, 0)),
                16 => Some((PORT_H, 1)),
                17 => Some((PORT_H, 0)),
                18 => Some((PORT_D, 3)),
                19 => Some((PORT_D, 2)),
                20 => Some((PORT_D, 1)),
                21 => Some((PORT_D, 0)),
                22..=29 => Some((PORT_A, (pin_num - 22) as u8)),
                30..=37 => Some((PORT_C, (37 - pin_num) as u8)),
                38 => Some((PORT_D, 7)),
                39 => Some((PORT_G, 2)),
                40 => Some((PORT_G, 1)),
                41 => Some((PORT_G, 0)),
                42..=49 => Some((PORT_L, (49 - pin_num) as u8)),
                50 => Some((PORT_B, 3)),
                51 => Some((PORT_B, 2)),
                52 => Some((PORT_B, 1)),
                53 => Some((PORT_B, 0)),
                54..=61 => Some((PORT_F, (pin_num - 54) as u8)),
                62..=69 => Some((PORT_K, (pin_num - 62) as u8)),
                _ => None,
            },
        }
    }

    /// Sinkronkan register PINx dari status PORTx dan tegangan eksternal rangkaian
    pub fn refresh_input_pins(&mut self) {
        let max_pin = match self.kind {
            McuKind::Atmega328p => 20,
            McuKind::Atmega2560 => 70,
        };
        for p in 0..max_pin {
            if let Some((port, bit)) = self.map_arduino_pin(p) {
                let ddr_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                let high = if ddr_out {
                    (self.data[port.port_addr] >> bit) & 1 == 1
                } else {
                    self.external_voltages[p] >= 2.2
                };
                if high {
                    self.data[port.pin_addr] |= 1 << bit;
                } else {
                    self.data[port.pin_addr] &= !(1 << bit);
                }
            }
        }
        self.apply_active_peripheral_pins();
    }

    /// Jaga status pin input yang sedang didorong periferal aktif (HC-SR04, DHT11, TM1637)
    /// agar tidak tertimpa tegangan pasif SPICE-Lite di batas frame simulasi.
    fn apply_active_peripheral_pins(&mut self) {
        if !self.hcsr04_links.is_empty() {
            for idx in 0..self.hcsr04_links.len() {
                let (echo_pin, start, end) = {
                    let h = &self.hcsr04_links[idx];
                    (h.echo_pin, h.echo_start_cyc, h.echo_end_cyc)
                };
                if end > 0 && echo_pin < 70 {
                    let echo_high = self.cycles >= start && self.cycles < end;
                    self.external_voltages[echo_pin] = if echo_high { 5.0 } else { 0.0 };
                    if let Some((port, bit)) = self.map_arduino_pin(echo_pin) {
                        if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                            if echo_high {
                                self.data[port.pin_addr] |= 1 << bit;
                            } else {
                                self.data[port.pin_addr] &= !(1 << bit);
                            }
                        }
                    }
                    if self.cycles >= end {
                        self.hcsr04_links[idx].echo_end_cyc = 0;
                    }
                }
            }
        }

        if !self.dht11_links.is_empty() {
            for idx in 0..self.dht11_links.len() {
                if self.dht11_links[idx].tx_edges.is_empty() {
                    continue;
                }
                let elapsed = self.cycles.saturating_sub(self.dht11_links[idx].tx_start_cyc);
                let mut cur_idx = self.dht11_links[idx].tx_idx;
                while cur_idx < self.dht11_links[idx].tx_edges.len()
                    && elapsed >= self.dht11_links[idx].tx_edges[cur_idx].0
                {
                    cur_idx += 1;
                }
                self.dht11_links[idx].tx_idx = cur_idx;
                let data_pin = self.dht11_links[idx].data_pin;
                if cur_idx > 0 {
                    let level = self.dht11_links[idx].tx_edges[cur_idx - 1].1;
                    self.external_voltages[data_pin] = if level { 5.0 } else { 0.0 };
                    if let Some((port, bit)) = self.map_arduino_pin(data_pin) {
                        if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                            if level {
                                self.data[port.pin_addr] |= 1 << bit;
                            } else {
                                self.data[port.pin_addr] &= !(1 << bit);
                            }
                        }
                    }
                }
                if cur_idx >= self.dht11_links[idx].tx_edges.len() {
                    self.dht11_links[idx].tx_edges.clear();
                    self.dht11_links[idx].tx_idx = 0;
                }
            }
        }

        if !self.tm1637_links.is_empty() {
            for idx in 0..self.tm1637_links.len() {
                let (dio_pin, ack_low) = (self.tm1637_links[idx].dio_pin, self.tm1637_links[idx].ack_low);
                if ack_low {
                    self.external_voltages[dio_pin] = 0.0;
                    if let Some((port, bit)) = self.map_arduino_pin(dio_pin) {
                        if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                            self.data[port.pin_addr] &= !(1 << bit);
                        }
                    }
                } else {
                    self.external_voltages[dio_pin] = 5.0;
                    if let Some((port, bit)) = self.map_arduino_pin(dio_pin) {
                        if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                            self.data[port.pin_addr] |= 1 << bit;
                        }
                    }
                }
            }
        }

        // DS18B20 presence & read-bit pull-down
        if !self.ds18b20_links.is_empty() {
            for idx in 0..self.ds18b20_links.len() {
                let (data_pin, pull_low) = {
                    let d = &self.ds18b20_links[idx];
                    let in_presence = d.presence_end_cyc > 0
                        && self.cycles >= d.presence_end_cyc.saturating_sub(120 * 16)
                        && self.cycles < d.presence_end_cyc;
                    let in_tx0 = d.tx_pulse_end_cyc > 0 && self.cycles < d.tx_pulse_end_cyc;
                    (d.data_pin, in_presence || in_tx0)
                };
                if self.cycles >= self.ds18b20_links[idx].presence_end_cyc {
                    self.ds18b20_links[idx].presence_end_cyc = 0;
                }
                if self.cycles >= self.ds18b20_links[idx].tx_pulse_end_cyc {
                    self.ds18b20_links[idx].tx_pulse_end_cyc = 0;
                }
                self.external_voltages[data_pin] = if pull_low { 0.0 } else { 5.0 };
                if let Some((port, bit)) = self.map_arduino_pin(data_pin) {
                    if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                        if pull_low {
                            self.data[port.pin_addr] &= !(1 << bit);
                        } else {
                            self.data[port.pin_addr] |= 1 << bit;
                        }
                    }
                }
            }
        }

        // TCS3200: hasilkan gelombang kotak frekuensi sebanding komponen warna R/G/B
        if !self.tcs3200_links.is_empty() {
            for idx in 0..self.tcs3200_links.len() {
                let pin_high = |p_opt: Option<usize>, rail_high: bool, this: &Self| -> bool {
                    if let Some(p) = p_opt {
                        if let Some((port, bit)) = this.map_arduino_pin(p) {
                            let is_out = (this.data[port.ddr_addr] >> bit) & 1 == 1;
                            if is_out {
                                return (this.data[port.port_addr] >> bit) & 1 == 1;
                            }
                        }
                        return false;
                    }
                    rail_high
                };
                let s0 = pin_high(self.tcs3200_links[idx].s0_pin, self.tcs3200_links[idx].s0_rail_high, self);
                let s1 = pin_high(self.tcs3200_links[idx].s1_pin, self.tcs3200_links[idx].s1_rail_high, self);
                let s2 = pin_high(self.tcs3200_links[idx].s2_pin, self.tcs3200_links[idx].s2_rail_high, self);
                let s3 = pin_high(self.tcs3200_links[idx].s3_pin, self.tcs3200_links[idx].s3_rail_high, self);
                let oe = pin_high(self.tcs3200_links[idx].oe_pin, self.tcs3200_links[idx].oe_rail_high, self);
                let scale = match (s0, s1) {
                    (false, false) => 0u64,
                    (false, true) => 2,
                    (true, false) => 20,
                    (true, true) => 100,
                };
                let c = &mut self.tcs3200_links[idx];
                if let Some(out_pin) = c.out_pin {
                    if oe || scale == 0 {
                        c.out_high = false;
                        self.external_voltages[out_pin] = 0.0;
                    } else {
                        let ch = match (s2, s3) {
                            (false, false) => c.r as u32,
                            (false, true) => c.b as u32,
                            (true, true) => c.g as u32,
                            (true, false) => ((c.r as u32 + c.g as u32 + c.b as u32) / 3).min(255),
                        };
                        // Frekuensi 1 kHz..100 kHz diskalakan (16 MHz -> setengah periode)
                        let freq_hz = ((ch.max(8) as u64) * 400 * scale / 100).max(200);
                        let half_cyc = (8_000_000 / freq_hz).max(80);
                        if self.cycles >= c.next_toggle_cyc {
                            c.out_high = !c.out_high;
                            c.next_toggle_cyc = self.cycles + half_cyc;
                        }
                        let high = c.out_high;
                        self.external_voltages[out_pin] = if high { 5.0 } else { 0.0 };
                        if let Some((port, bit)) = self.map_arduino_pin(out_pin) {
                            if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                                if high {
                                    self.data[port.pin_addr] |= 1 << bit;
                                } else {
                                    self.data[port.pin_addr] &= !(1 << bit);
                                }
                            }
                        }
                    }
                }
            }
        }

        // GPS NEO-6M: kirim kalimat NMEA $GPRMC & $GPGGA tiap 1 detik simulasi
        if !self.gps_links.is_empty() {
            let cyc = self.cycles;
            let mut inject = Vec::new();
            for g in &mut self.gps_links {
                if g.last_emit_cyc == 0 || cyc.saturating_sub(g.last_emit_cyc) >= 16_000_000 {
                    g.last_emit_cyc = cyc;
                    let (rmc, gga) = build_nmea_pair(g.lat, g.lon, g.sats, cyc / 16_000_000);
                    g.last_nmea = rmc.trim().to_string();
                    if g.uart_wired {
                        inject.push(rmc);
                        inject.push(gga);
                    }
                }
            }
            for s in inject {
                self.push_serial_rx(s.as_bytes());
            }
        }

        // Sinkronkan pulsa kuadratur Rotary Encoder (CLK & DT)
        if !self.encoder_links.is_empty() {
            for idx in 0..self.encoder_links.len() {
                let (clk_pin, dt_pin, clk_high, dt_high) = {
                    let e = &mut self.encoder_links[idx];
                    if !e.queue.is_empty() && self.cycles >= e.next_edge_cyc {
                        if let Some(next_ph) = e.queue.pop_front() {
                            e.phase = next_ph;
                            e.next_edge_cyc = self.cycles + 32_000; // 2 ms per transisi kuadratur
                        }
                    }
                    let (ch, dh) = e.levels();
                    (e.clk_pin, e.dt_pin, ch, dh)
                };
                for (pin, high) in [(clk_pin, clk_high), (dt_pin, dt_high)] {
                    self.external_voltages[pin] = if high { 5.0 } else { 0.0 };
                    if let Some((port, bit)) = self.map_arduino_pin(pin) {
                        if ((self.data[port.ddr_addr] >> bit) & 1) == 0 {
                            if high {
                                self.data[port.pin_addr] |= 1 << bit;
                            } else {
                                self.data[port.pin_addr] &= !(1 << bit);
                            }
                        }
                    }
                }
            }
        }

        // Perbarui level tangki air saat pompa aktif & sinkronkan pin analog LVL
        if !self.water_tank_links.is_empty() {
            let now = self.cycles;
            for idx in 0..self.water_tank_links.len() {
                let (pump_pin, lvl_pin) = (self.water_tank_links[idx].pump_pin, self.water_tank_links[idx].lvl_pin);
                let mut pump_on = false;
                if let Some(pp) = pump_pin {
                    if let Some((port, bit)) = self.map_arduino_pin(pp) {
                        let is_out = (self.data[port.ddr_addr] >> bit) & 1 == 1;
                        pump_on = if is_out {
                            (self.data[port.port_addr] >> bit) & 1 == 1
                        } else {
                            self.external_voltages[pp] >= 2.2
                        };
                    }
                }
                let w = &mut self.water_tank_links[idx];
                let dt_s = now.saturating_sub(w.last_cyc) as f32 / 16_000_000.0;
                w.last_cyc = now;
                w.pump_on = pump_on;
                if pump_on && dt_s > 0.0 && dt_s < 1.0 {
                    w.level_pct = (w.level_pct + dt_s * 12.0).clamp(0.0, 100.0);
                }
                if let Some(lp) = lvl_pin {
                    let v = (w.level_pct / 100.0) * 5.0;
                    self.set_external_pin_voltage(lp, v);
                }
            }
        }
    }

    /// Jalankan tepat 1 instruksi CPU (atau layani 1 interupsi) untuk mode Debug Step.
    pub fn step_one_instruction(&mut self) -> u32 {
        self.hit_breakpoint = None;
        if !self.sei_delay && self.service_interrupts() {
            self.record_logic_sample();
            return 4;
        }
        self.sei_delay = false;
        if self.halted {
            self.advance_peripherals(1);
            self.cycles += 1;
            self.record_logic_sample();
            return 1;
        }
        let step_cyc = self.exec_one();
        self.advance_peripherals(step_cyc);
        self.cycles += step_cyc as u64;
        self.record_logic_sample();
        step_cyc
    }

    /// Jalankan tepat sekitar `target_cycles` siklus CPU (16 MHz = 16.000 siklus/ms)
    pub fn step_cycles(&mut self, target_cycles: u64) {
        self.hit_breakpoint = None;
        let end_cycles = self.cycles + target_cycles;
        let has_bp = !self.breakpoints.is_empty();
        let mut first = true;
        while self.cycles < end_cycles {
            if has_bp && !first && self.breakpoints.contains(&self.pc) {
                self.hit_breakpoint = Some((self.pc * 2) as u32);
                self.record_logic_sample();
                break;
            }
            first = false;
            if !self.sei_delay && self.service_interrupts() {
                continue;
            }
            let was_sei_delay = self.sei_delay;
            self.sei_delay = false;

            if self.halted {
                let jump = (end_cycles - self.cycles).min(256);
                self.advance_peripherals(jump as u32);
                self.cycles += jump;
                if was_sei_delay {
                    continue;
                }
                continue;
            }

            let step_cyc = self.exec_one();
            self.advance_peripherals(step_cyc);
            self.cycles += step_cyc as u64;
        }
        self.record_logic_sample();
    }

    fn advance_peripherals(&mut self, cyc: u32) {
        // Timer0 prescaler
        let cs = self.data[TCCR0B] & 0x07;
        let prescale: u32 = match cs {
            1 => 1,
            2 => 8,
            3 => 64,
            4 => 256,
            5 => 1024,
            _ => 0,
        };
        if prescale > 0 {
            self.timer0_accum += cyc;
            let ticks = self.timer0_accum / prescale;
            if ticks > 0 {
                self.timer0_accum %= prescale;
                let tcnt = self.data[TCNT0] as u32 + ticks;
                if tcnt >= 256 {
                    self.data[TIFR0] |= 0x01; // TOV0
                }
                self.data[TCNT0] = (tcnt & 0xFF) as u8;
            }
        }

        // Timer1 prescaler & compare match A (digunakan Servo.h)
        let cs1 = self.data[TCCR1B] & 0x07;
        let prescale1: u32 = match cs1 {
            1 => 1,
            2 => 8,
            3 => 64,
            4 => 256,
            5 => 1024,
            _ => 0,
        };
        if prescale1 > 0 {
            self.timer1_accum += cyc;
            let ticks = self.timer1_accum / prescale1;
            if ticks > 0 {
                self.timer1_accum %= prescale1;
                let prev = (self.data[TCNT1L] as u32) | ((self.data[TCNT1H] as u32) << 8);
                let ocr1a = (self.data[OCR1AL] as u32) | ((self.data[OCR1AH] as u32) << 8);
                let next = prev + ticks;
                let wrapped = next & 0xFFFF;
                let matched = (prev < ocr1a && next >= ocr1a)
                    || (next >= 65536 && ocr1a <= wrapped);
                if matched {
                    self.data[TIFR1] |= 0x02; // OCF1A
                }
                if next >= 65536 {
                    self.data[TIFR1] |= 0x01; // TOV1
                }
                self.data[TCNT1L] = (wrapped & 0xFF) as u8;
                self.data[TCNT1H] = ((wrapped >> 8) & 0xFF) as u8;
            }
        }

        self.apply_active_peripheral_pins();

        // TWI / I2C countdown
        if self.twi_countdown > 0 {
            let cyc16 = cyc.min(self.twi_countdown as u32) as u16;
            self.twi_countdown -= cyc16;
            if self.twi_countdown == 0 {
                self.data[TWSR] = (self.data[TWSR] & 0x03) | self.twi_pending_status;
                if self.twi_is_read && (self.twi_pending_status == 0x50 || self.twi_pending_status == 0x58) {
                    self.data[TWDR] = self.twi_read_byte;
                }
                self.data[TWCR] |= 0x80; // set TWINT
            }
        }

        // ADC konversi
        if self.adc_countdown > 0 {
            let cyc16 = cyc.min(self.adc_countdown as u32) as u16;
            self.adc_countdown -= cyc16;
            if self.adc_countdown == 0 {
                let mux_lo = (self.data[ADMUX] & 0x0F) as usize;
                let mux_hi = if self.kind == McuKind::Atmega2560 && (self.data[ADCSRB] & 0x08) != 0 {
                    8
                } else {
                    0
                };
                let ch = (mux_lo | mux_hi).min(15);
                let v = self.analog_voltages[ch].clamp(0.0, 5.0);
                let raw = ((v / 5.0) * 1023.0).round() as u16;
                self.data[ADCL] = (raw & 0xFF) as u8;
                self.data[ADCH] = ((raw >> 8) & 0x03) as u8;
                self.data[ADCSRA] &= !0x40; // clear ADSC
                self.data[ADCSRA] |= 0x10; // set ADIF
            }
        }
    }

    fn service_interrupts(&mut self) -> bool {
        if (self.data[SREG] & 0x80) == 0 {
            return false;
        }
        // Prioritas interupsi: Timer1 COMPA, Timer0 OVF, TWI, USART0 RX, USART0 UDRE
        let (t1a_vec, t0_vec, rx_vec, udre_vec, twi_vec) = match self.kind {
            McuKind::Atmega328p => (11usize, 16usize, 18usize, 19usize, 24usize),
            McuKind::Atmega2560 => (17usize, 23usize, 25usize, 26usize, 39usize),
        };

        // Timer1 Compare Match A (Servo.h)
        if (self.data[TIMSK1] & 0x02) != 0 && (self.data[TIFR1] & 0x02) != 0 {
            self.data[TIFR1] &= !0x02;
            self.trigger_irq(t1a_vec * 2);
            return true;
        }
        // Timer0 Overflow
        if (self.data[TIMSK0] & 0x01) != 0 && (self.data[TIFR0] & 0x01) != 0 {
            self.data[TIFR0] &= !0x01;
            self.trigger_irq(t0_vec * 2);
            return true;
        }
        // TWI / I2C
        if (self.data[TWCR] & 0x01) != 0 && (self.data[TWCR] & 0x80) != 0 {
            self.trigger_irq(twi_vec * 2);
            return true;
        }
        // USART0 RX Complete
        if (self.data[UCSR0B] & 0x80) != 0 && (self.data[UCSR0A] & 0x80) != 0 {
            self.trigger_irq(rx_vec * 2);
            return true;
        }
        // USART0 Data Register Empty (UDRIE0 + UDRE0)
        if (self.data[UCSR0B] & 0x20) != 0 && (self.data[UCSR0A] & 0x20) != 0 {
            self.trigger_irq(udre_vec * 2);
            return true;
        }
        false
    }

    fn trigger_irq(&mut self, word_addr: usize) {
        self.halted = false;
        self.data[SREG] &= !0x80; // clear Global Interrupt Enable
        self.push_pc(self.pc);
        self.pc = word_addr;
        self.advance_peripherals(4);
        self.cycles += 4;
    }

    #[inline]
    fn fetch(&self, addr: usize) -> u16 {
        self.flash.get(addr).copied().unwrap_or(0xFFFF)
    }

    #[inline]
    fn sp(&self) -> usize {
        ((self.data[SPH] as usize) << 8) | (self.data[SPL] as usize)
    }

    #[inline]
    fn set_sp(&mut self, v: usize) {
        self.data[SPL] = (v & 0xFF) as u8;
        self.data[SPH] = ((v >> 8) & 0xFF) as u8;
    }

    #[inline]
    fn push_byte(&mut self, val: u8) {
        let sp = self.sp();
        if sp < self.data.len() {
            self.data[sp] = val;
        }
        self.set_sp(sp.wrapping_sub(1) & 0xFFFF);
    }

    #[inline]
    fn pop_byte(&mut self) -> u8 {
        let sp = (self.sp().wrapping_add(1)) & 0xFFFF;
        self.set_sp(sp);
        self.data.get(sp).copied().unwrap_or(0)
    }

    fn push_pc(&mut self, addr: usize) {
        self.push_byte((addr & 0xFF) as u8);
        self.push_byte(((addr >> 8) & 0xFF) as u8);
        if self.kind.pc_bytes() == 3 {
            self.push_byte(((addr >> 16) & 0xFF) as u8);
        }
    }

    fn pop_pc(&mut self) -> usize {
        if self.kind.pc_bytes() == 3 {
            let b2 = self.pop_byte() as usize;
            let b1 = self.pop_byte() as usize;
            let b0 = self.pop_byte() as usize;
            (b2 << 16) | (b1 << 8) | b0
        } else {
            let b1 = self.pop_byte() as usize;
            let b0 = self.pop_byte() as usize;
            (b1 << 8) | b0
        }
    }

    #[inline]
    fn read_mem(&mut self, addr: usize) -> u8 {
        if addr == UDR0 {
            let b = self.serial_rx.pop_front().unwrap_or(0);
            if self.serial_rx.is_empty() {
                self.data[UCSR0A] &= !0x80; // clear RXC0
            }
            return b;
        }
        self.data.get(addr).copied().unwrap_or(0)
    }

    #[inline]
    fn write_mem(&mut self, addr: usize, val: u8) {
        if addr >= self.data.len() {
            return;
        }
        // Periksa PINx toggle (tulis 1 ke bit PINx membalik PORTx)
        let ports: &[PortDesc] = match self.kind {
            McuKind::Atmega328p => &[PORT_B, PORT_C, PORT_D],
            McuKind::Atmega2560 => &ALL_PORTS,
        };
        for p in ports {
            if addr == p.pin_addr {
                self.data[p.port_addr] ^= val;
                self.track_pin_edges();
                return;
            }
        }
        match addr {
            TIFR0 | TIFR1 => {
                // Tulis 1 membersihkan flag
                self.data[addr] &= !val;
            }
            TWCR => {
                let twint = (val & 0x80) != 0;
                let twsta = (val & 0x20) != 0;
                let twsto = (val & 0x10) != 0;
                let twen = (val & 0x04) != 0;
                // Simpan flag kontrol tanpa TWINT (clear dulu saat sibuk)
                self.data[TWCR] = val & !0x80 & !0x10;
                if twen && twint {
                    if twsto {
                        self.flush_twi_tx();
                        self.twi_is_read = false;
                        self.twi_countdown = 0;
                        self.data[TWSR] = (self.data[TWSR] & 0x03) | 0xF8;
                    } else if twsta {
                        // START / repeated START
                        self.flush_twi_tx();
                        let st = self.data[TWSR] & 0xF8;
                        self.twi_pending_status = if st == 0x18 || st == 0x28 || st == 0x40 || st == 0x50 {
                            0x10
                        } else {
                            0x08
                        };
                        self.twi_countdown = 24;
                    } else {
                        let st = self.data[TWSR] & 0xF8;
                        if st == 0x08 || st == 0x10 {
                            let twdr = self.data[TWDR];
                            self.twi_addr = twdr >> 1;
                            self.twi_is_read = (twdr & 1) != 0;
                            self.twi_tx_buf.clear();
                            self.twi_pending_status = if self.twi_is_read { 0x40 } else { 0x18 };
                            self.twi_countdown = 24;
                        } else if self.twi_is_read {
                            let twea = (val & 0x40) != 0;
                            self.twi_read_byte = self.read_i2c_slave_byte();
                            self.twi_pending_status = if twea { 0x50 } else { 0x58 };
                            self.twi_countdown = 24;
                        } else {
                            if self.twi_tx_buf.len() < 2048 {
                                self.twi_tx_buf.push(self.data[TWDR]);
                            }
                            self.twi_pending_status = 0x28;
                            self.twi_countdown = 24;
                        }
                    }
                }
            }
            UCSR0A => {
                // Bit 6 (TXC0) dibersihkan bila ditulis 1; RXC0/UDRE0 read-only; U2X0/MPCM0 writable
                if (val & 0x40) != 0 {
                    self.data[UCSR0A] &= !0x40;
                }
                self.data[UCSR0A] = (self.data[UCSR0A] & 0xFC) | (val & 0x03);
            }
            SPDR => {
                let mut rx = 0x00u8;
                // Jika CS/SDA salah satu modul RFID RC522 sedang LOW, layani byte SPI
                for i in 0..self.rfid_links.len() {
                    let cs_pin = self.rfid_links[i].cs_pin;
                    if let Some((sp, sb)) = self.map_arduino_pin(cs_pin) {
                        let cs_out = (self.data[sp.ddr_addr] >> sb) & 1 == 1;
                        let cs_low = cs_out && ((self.data[sp.port_addr] >> sb) & 1 == 0);
                        if cs_low {
                            rx = self.rfid_links[i].state.spi_byte(val);
                            break;
                        }
                    }
                }
                for i in 0..self.sd_links.len() {
                    let cs_pin = self.sd_links[i].cs_pin;
                    if let Some((sp, sb)) = self.map_arduino_pin(cs_pin) {
                        let cs_out = (self.data[sp.ddr_addr] >> sb) & 1 == 1;
                        let cs_low = cs_out && ((self.data[sp.port_addr] >> sb) & 1 == 0);
                        if cs_low {
                            rx = self.sd_links[i].state.spi_byte(val);
                            break;
                        }
                    }
                }
                for i in 0..self.tft_links.len() {
                    let (cs_pin, dc_pin) = (self.tft_links[i].cs_pin, self.tft_links[i].dc_pin);
                    if let Some((sp, sb)) = self.map_arduino_pin(cs_pin) {
                        let cs_out = (self.data[sp.ddr_addr] >> sb) & 1 == 1;
                        let cs_low = cs_out && ((self.data[sp.port_addr] >> sb) & 1 == 0);
                        if cs_low {
                            let is_data = if let Some((dp, db)) = self.map_arduino_pin(dc_pin) {
                                ((self.data[dp.port_addr] >> db) & 1) == 1
                            } else {
                                true
                            };
                            self.tft_links[i].decoder.write_spi(val, is_data);
                        }
                    }
                }
                self.data[SPDR] = rx;
                self.data[SPSR] |= 0x80; // SPIF selesai instan agar polling SPI tidak macet
                self.synthesize_spi_wave(val);
                self.record_proto("SPI", format!("TX 0x{val:02X}"));
            }
            UDR0 => {
                if self.serial_tx.len() < 16_384 {
                    self.serial_tx.push(val);
                }
                let ch = if (0x20..=0x7E).contains(&val) { format!(" '{}'", val as char) } else { String::new() };
                self.record_proto("UART", format!("TX 0x{val:02X}{ch}"));
                self.data[UCSR0A] |= 0x60; // TXC0 | UDRE0
            }
            ADCSRA => {
                let clear_adif = (val & 0x10) != 0;
                let prev_adif = self.data[ADCSRA] & 0x10;
                self.data[ADCSRA] = (val & !0x10) | if clear_adif { 0 } else { prev_adif };
                if (val & 0xC0) == 0xC0 && self.adc_countdown == 0 {
                    // ADEN + ADSC
                    self.adc_countdown = 128;
                }
            }
            SREG => {
                let old_i = (self.data[SREG] & 0x80) != 0;
                self.data[SREG] = val;
                if !old_i && (val & 0x80) != 0 {
                    self.sei_delay = true;
                }
            }
            _ => {
                self.data[addr] = val;
                // Pantau tepi naik/turun pin output & open-drain (Servo, HC-SR04, DHT11, TM1637, NeoPixel)
                for p in ports {
                    if addr == p.port_addr || addr == p.ddr_addr {
                        self.track_pin_edges();
                        break;
                    }
                }
            }
        }
    }

    fn flush_twi_tx(&mut self) {
        if self.twi_tx_buf.is_empty() {
            return;
        }
        let buf = std::mem::take(&mut self.twi_tx_buf);
        let preview: Vec<String> = buf.iter().take(4).map(|b| format!("0x{b:02X}")).collect();
        let more = if buf.len() > 4 { format!(" (+{}B)", buf.len() - 4) } else { String::new() };
        self.record_proto("I2C", format!("0x{:02X} W [{}]{}", self.twi_addr, preview.join(" "), more));
        if self.twi_addr == 0x68 {
            if self.has_ds3231 && !self.has_mpu6050 {
                self.twi_last_0x68_target = 1;
                self.rtc_ds3231.write_transaction(&buf, self.cycles);
            } else if self.has_mpu6050 && !self.has_ds3231 {
                self.twi_last_0x68_target = 2;
                self.mpu6050.write_transaction(&buf);
            } else if self.has_ds3231 && self.has_mpu6050 {
                if buf[0] <= 0x12 {
                    self.twi_last_0x68_target = 1;
                    self.rtc_ds3231.write_transaction(&buf, self.cycles);
                } else {
                    self.twi_last_0x68_target = 2;
                    self.mpu6050.write_transaction(&buf);
                }
            }
        } else if self.twi_addr == 0x69 && self.has_mpu6050 {
            self.mpu6050.write_transaction(&buf);
        } else if (self.twi_addr == 0x76 || self.twi_addr == 0x77) && self.has_bme280 {
            self.bme280.write_transaction(&buf);
        } else if (self.twi_addr == 0x23 || self.twi_addr == 0x5C) && self.has_bh1750 {
            self.bh1750.write_transaction(&buf);
        } else if self.twi_addr == 0x40 && self.has_ina219 {
            self.ina219.write_transaction(&buf);
        }
        if self.i2c_transactions.len() < 256 {
            self.i2c_transactions.push((self.twi_addr, buf));
        }
    }

    fn read_i2c_slave_byte(&mut self) -> u8 {
        match self.twi_addr {
            0x68 => {
                if self.twi_last_0x68_target == 2 && self.has_mpu6050 {
                    self.mpu6050.read_next_reg()
                } else if self.twi_last_0x68_target == 1 && self.has_ds3231 {
                    self.rtc_ds3231.read_next_reg(self.cycles)
                } else if self.has_ds3231 {
                    self.rtc_ds3231.read_next_reg(self.cycles)
                } else if self.has_mpu6050 {
                    self.mpu6050.read_next_reg()
                } else {
                    0x00
                }
            }
            0x69 if self.has_mpu6050 => self.mpu6050.read_next_reg(),
            0x76 | 0x77 if self.has_bme280 => self.bme280.read_next_reg(),
            0x23 | 0x5C if self.has_bh1750 => self.bh1750.read_next_byte(),
            0x40 if self.has_ina219 => self.ina219.read_next_byte(),
            _ => 0x00,
        }
    }

    #[inline]
    fn reg_pair(&self, lo: usize) -> u16 {
        (self.data[lo] as u16) | ((self.data[lo + 1] as u16) << 8)
    }

    #[inline]
    fn set_reg_pair(&mut self, lo: usize, val: u16) {
        self.data[lo] = (val & 0xFF) as u8;
        self.data[lo + 1] = (val >> 8) as u8;
    }

    #[inline]
    fn sreg(&self) -> u8 {
        self.data[SREG]
    }

    #[inline]
    fn set_sreg(&mut self, v: u8) {
        let old_i = (self.data[SREG] & 0x80) != 0;
        self.data[SREG] = v;
        if !old_i && (v & 0x80) != 0 {
            self.sei_delay = true;
        }
    }

    fn set_zn_s_logic(&mut self, res: u8) {
        let mut sr = self.sreg() & !0x1E; // clear V, N, Z, S
        if res == 0 {
            sr |= 0x02;
        }
        if (res & 0x80) != 0 {
            sr |= 0x14; // N | S (since V=0)
        }
        self.set_sreg(sr);
    }

    fn set_flags_add(&mut self, rd: u8, rr: u8, res: u8, carry_in: u8) {
        let c = ((rd as u16 + rr as u16 + carry_in as u16) >> 8) & 1;
        let h = (((rd & 0x0F) + (rr & 0x0F) + carry_in) >> 4) & 1;
        let v = (((rd ^ res) & (rr ^ res)) >> 7) & 1;
        let n = (res >> 7) & 1;
        let z = u8::from(res == 0);
        let s = n ^ v;
        let sr = (self.sreg() & 0xC0)
            | (h << 5)
            | (s << 4)
            | (v << 3)
            | (n << 2)
            | (z << 1)
            | (c as u8);
        self.set_sreg(sr);
    }

    fn set_flags_sub(&mut self, rd: u8, rr: u8, res: u8, carry_in: u8, preserve_z: bool) {
        let diff = (rd as i16) - (rr as i16) - (carry_in as i16);
        let c = u8::from(diff < 0);
        let h = u8::from(((rd & 0x0F) as i16 - (rr & 0x0F) as i16 - carry_in as i16) < 0);
        let v = (((rd ^ rr) & (rd ^ res)) >> 7) & 1;
        let n = (res >> 7) & 1;
        let prev_z = (self.sreg() >> 1) & 1;
        let z = if preserve_z {
            if res == 0 { prev_z } else { 0 }
        } else {
            u8::from(res == 0)
        };
        let s = n ^ v;
        let sr = (self.sreg() & 0xC0)
            | (h << 5)
            | (s << 4)
            | (v << 3)
            | (n << 2)
            | (z << 1)
            | c;
        self.set_sreg(sr);
    }

    fn is_two_word_opcode(op: u16) -> bool {
        (op & 0xFE0E) == 0x940C // JMP
            || (op & 0xFE0E) == 0x940E // CALL
            || (op & 0xFE0F) == 0x9000 // LDS
            || (op & 0xFE0F) == 0x9200 // STS
    }

    fn skip_next_if(&mut self, cond: bool) -> u32 {
        if !cond {
            return 1;
        }
        let next = self.fetch(self.pc);
        if Self::is_two_word_opcode(next) {
            self.pc += 2;
            3
        } else {
            self.pc += 1;
            2
        }
    }

    fn exec_one(&mut self) -> u32 {
        let op = self.fetch(self.pc);
        self.pc += 1;

        match op >> 12 {
            0x0 => {
                if op == 0x0000 {
                    return 1; // NOP
                }
                if (op & 0xFF00) == 0x0100 {
                    // MOVW
                    let d = (((op >> 4) & 0x0F) * 2) as usize;
                    let r = ((op & 0x0F) * 2) as usize;
                    let val = self.reg_pair(r);
                    self.set_reg_pair(d, val);
                    return 1;
                }
                if (op & 0xFF00) == 0x0200 {
                    // MULS
                    let d = 16 + ((op >> 4) & 0x0F) as usize;
                    let r = 16 + (op & 0x0F) as usize;
                    let prod = (self.data[d] as i8 as i16) * (self.data[r] as i8 as i16);
                    self.set_reg_pair(0, prod as u16);
                    let mut sr = self.sreg() & !0x03;
                    if prod == 0 { sr |= 0x02; }
                    if prod < 0 { sr |= 0x01; }
                    self.set_sreg(sr);
                    return 2;
                }
                if (op & 0xFF00) == 0x0300 {
                    let d = 16 + ((op >> 4) & 0x07) as usize;
                    let r = 16 + (op & 0x07) as usize;
                    let (prod, carry) = match op & 0x0088 {
                        0x00 => {
                            let p = (self.data[d] as i8 as i16) * (self.data[r] as u16 as i16);
                            (p as u16, ((p as u16) & 0x8000) != 0)
                        }
                        0x08 => {
                            let p = (self.data[d] as u16) * (self.data[r] as u16);
                            (p << 1, (p & 0x8000) != 0)
                        }
                        0x80 => {
                            let p = (self.data[d] as i8 as i16) * (self.data[r] as i8 as i16);
                            ((p as u16) << 1, ((p as u16) & 0x8000) != 0)
                        }
                        _ => {
                            let p = (self.data[d] as i8 as i16) * (self.data[r] as u16 as i16);
                            ((p as u16) << 1, ((p as u16) & 0x8000) != 0)
                        }
                    };
                    self.set_reg_pair(0, prod);
                    let mut sr = self.sreg() & !0x03;
                    if prod == 0 { sr |= 0x02; }
                    if carry { sr |= 0x01; }
                    self.set_sreg(sr);
                    return 2;
                }
                let d = ((op >> 4) & 0x1F) as usize;
                let r = (((op >> 5) & 0x10) | (op & 0x0F)) as usize;
                let vd = self.data[d];
                let vr = self.data[r];
                let c_in = self.sreg() & 1;
                match (op >> 10) & 0x03 {
                    1 => {
                        let res = vd.wrapping_sub(vr).wrapping_sub(c_in);
                        self.set_flags_sub(vd, vr, res, c_in, true);
                    }
                    2 => {
                        let res = vd.wrapping_sub(vr).wrapping_sub(c_in);
                        self.data[d] = res;
                        self.set_flags_sub(vd, vr, res, c_in, true);
                    }
                    _ => {
                        let res = vd.wrapping_add(vr);
                        self.data[d] = res;
                        self.set_flags_add(vd, vr, res, 0);
                    }
                }
                1
            }
            0x1 => {
                let d = ((op >> 4) & 0x1F) as usize;
                let r = (((op >> 5) & 0x10) | (op & 0x0F)) as usize;
                let vd = self.data[d];
                let vr = self.data[r];
                match (op >> 10) & 0x03 {
                    0 => return self.skip_next_if(vd == vr), // CPSE
                    1 => {
                        let res = vd.wrapping_sub(vr);
                        self.set_flags_sub(vd, vr, res, 0, false); // CP
                    }
                    2 => {
                        let res = vd.wrapping_sub(vr);
                        self.data[d] = res;
                        self.set_flags_sub(vd, vr, res, 0, false); // SUB
                    }
                    _ => {
                        let c_in = self.sreg() & 1;
                        let res = vd.wrapping_add(vr).wrapping_add(c_in);
                        self.data[d] = res;
                        self.set_flags_add(vd, vr, res, c_in); // ADC
                    }
                }
                1
            }
            0x2 => {
                let d = ((op >> 4) & 0x1F) as usize;
                let r = (((op >> 5) & 0x10) | (op & 0x0F)) as usize;
                let vd = self.data[d];
                let vr = self.data[r];
                match (op >> 10) & 0x03 {
                    0 => {
                        let res = vd & vr;
                        self.data[d] = res;
                        self.set_zn_s_logic(res);
                    }
                    1 => {
                        let res = vd ^ vr;
                        self.data[d] = res;
                        self.set_zn_s_logic(res);
                    }
                    2 => {
                        let res = vd | vr;
                        self.data[d] = res;
                        self.set_zn_s_logic(res);
                    }
                    _ => {
                        self.data[d] = vr; // MOV
                    }
                }
                1
            }
            0x3..=0x7 => {
                let d = 16 + ((op >> 4) & 0x0F) as usize;
                let k = (((op >> 4) & 0xF0) | (op & 0x0F)) as u8;
                let vd = self.data[d];
                match op >> 12 {
                    0x3 => {
                        let res = vd.wrapping_sub(k);
                        self.set_flags_sub(vd, k, res, 0, false); // CPI
                    }
                    0x4 => {
                        let c_in = self.sreg() & 1;
                        let res = vd.wrapping_sub(k).wrapping_sub(c_in);
                        self.data[d] = res;
                        self.set_flags_sub(vd, k, res, c_in, true); // SBCI
                    }
                    0x5 => {
                        let res = vd.wrapping_sub(k);
                        self.data[d] = res;
                        self.set_flags_sub(vd, k, res, 0, false); // SUBI
                    }
                    0x6 => {
                        let res = vd | k;
                        self.data[d] = res;
                        self.set_zn_s_logic(res); // ORI
                    }
                    _ => {
                        let res = vd & k;
                        self.data[d] = res;
                        self.set_zn_s_logic(res); // ANDI
                    }
                }
                1
            }
            0x8 | 0xA => {
                // LDD / STD (Y+q / Z+q)
                let d = ((op >> 4) & 0x1F) as usize;
                let q = (((op & 0x2000) >> 8) | ((op & 0x0C00) >> 7) | (op & 0x0007)) as usize;
                let ptr_reg = if (op & 0x0008) != 0 { 28 } else { 30 }; // Y=28, Z=30
                let addr = (self.reg_pair(ptr_reg) as usize).wrapping_add(q) & 0xFFFF;
                if (op & 0x0200) == 0 {
                    self.data[d] = self.read_mem(addr);
                } else {
                    let v = self.data[d];
                    self.write_mem(addr, v);
                }
                2
            }
            0x9 => self.exec_0x9(op),
            0xB => {
                // IN / OUT
                let r = ((op >> 4) & 0x1F) as usize;
                let a = (((op >> 5) & 0x30) | (op & 0x0F)) as usize;
                let addr = a + 0x20;
                if (op & 0x0800) == 0 {
                    self.data[r] = self.read_mem(addr);
                } else {
                    let v = self.data[r];
                    self.write_mem(addr, v);
                }
                1
            }
            0xC => {
                // RJMP
                let off = ((op & 0x0FFF) as i16) << 4 >> 4;
                self.pc = (self.pc as isize + off as isize) as usize;
                2
            }
            0xD => {
                // RCALL
                let off = ((op & 0x0FFF) as i16) << 4 >> 4;
                self.push_pc(self.pc);
                self.pc = (self.pc as isize + off as isize) as usize;
                if self.kind.pc_bytes() == 3 { 4 } else { 3 }
            }
            0xE => {
                // LDI
                let d = 16 + ((op >> 4) & 0x0F) as usize;
                let k = (((op >> 4) & 0xF0) | (op & 0x0F)) as u8;
                self.data[d] = k;
                1
            }
            _ => {
                // 0xF
                let s = (op & 0x07) as u8;
                if (op & 0x0800) == 0 {
                    // BRBS / BRBC
                    let off = (((op >> 3) & 0x7F) as i8) << 1 >> 1;
                    let set = ((self.sreg() >> s) & 1) == 1;
                    let want = (op & 0x0400) == 0;
                    if set == want {
                        self.pc = (self.pc as isize + off as isize) as usize;
                        2
                    } else {
                        1
                    }
                } else {
                    let r = ((op >> 4) & 0x1F) as usize;
                    match (op >> 9) & 0x03 {
                        0 => {
                            // BLD
                            let t = (self.sreg() >> 6) & 1;
                            if t == 1 {
                                self.data[r] |= 1 << s;
                            } else {
                                self.data[r] &= !(1 << s);
                            }
                            1
                        }
                        1 => {
                            // BST
                            let bit = (self.data[r] >> s) & 1;
                            let mut sr = self.sreg() & !0x40;
                            sr |= bit << 6;
                            self.set_sreg(sr);
                            1
                        }
                        2 => {
                            // SBRC
                            let bit = (self.data[r] >> s) & 1;
                            self.skip_next_if(bit == 0)
                        }
                        _ => {
                            // SBRS
                            let bit = (self.data[r] >> s) & 1;
                            self.skip_next_if(bit == 1)
                        }
                    }
                }
            }
        }
    }

    fn exec_0x9(&mut self, op: u16) -> u32 {
        let sub = (op >> 8) & 0x0F;
        match sub {
            0x0 | 0x1 => {
                let d = ((op >> 4) & 0x1F) as usize;
                match op & 0x0F {
                    0x0 => {
                        // LDS Rd, k16
                        let addr = self.fetch(self.pc) as usize;
                        self.pc += 1;
                        self.data[d] = self.read_mem(addr);
                        2
                    }
                    0x1 | 0x2 => {
                        let z = self.reg_pair(30);
                        let addr = if (op & 0x0F) == 2 {
                            let nz = z.wrapping_sub(1);
                            self.set_reg_pair(30, nz);
                            nz
                        } else {
                            self.set_reg_pair(30, z.wrapping_add(1));
                            z
                        };
                        self.data[d] = self.read_mem(addr as usize);
                        2
                    }
                    0x4 | 0x5 => {
                        // LPM Rd, Z / Z+
                        let z = self.reg_pair(30) as usize;
                        if (op & 0x0F) == 5 {
                            self.set_reg_pair(30, (z as u16).wrapping_add(1));
                        }
                        self.data[d] = self.read_flash_byte(z);
                        3
                    }
                    0x6 | 0x7 => {
                        // ELPM Rd, Z / Z+
                        let z = self.reg_pair(30) as usize;
                        let rampz = self.data[RAMPZ] as usize;
                        let byte_addr = (rampz << 16) | z;
                        if (op & 0x0F) == 7 {
                            let next = byte_addr.wrapping_add(1);
                            self.data[RAMPZ] = ((next >> 16) & 0xFF) as u8;
                            self.set_reg_pair(30, (next & 0xFFFF) as u16);
                        }
                        self.data[d] = self.read_flash_byte(byte_addr);
                        3
                    }
                    0x9 | 0xA => {
                        let y = self.reg_pair(28);
                        let addr = if (op & 0x0F) == 0xA {
                            let ny = y.wrapping_sub(1);
                            self.set_reg_pair(28, ny);
                            ny
                        } else {
                            self.set_reg_pair(28, y.wrapping_add(1));
                            y
                        };
                        self.data[d] = self.read_mem(addr as usize);
                        2
                    }
                    0xC | 0xD | 0xE => {
                        let x = self.reg_pair(26);
                        let addr = match op & 0x0F {
                            0xD => {
                                self.set_reg_pair(26, x.wrapping_add(1));
                                x
                            }
                            0xE => {
                                let nx = x.wrapping_sub(1);
                                self.set_reg_pair(26, nx);
                                nx
                            }
                            _ => x,
                        };
                        self.data[d] = self.read_mem(addr as usize);
                        2
                    }
                    0xF => {
                        // POP Rd
                        self.data[d] = self.pop_byte();
                        2
                    }
                    _ => 1,
                }
            }
            0x2 | 0x3 => {
                let r = ((op >> 4) & 0x1F) as usize;
                let v = self.data[r];
                match op & 0x0F {
                    0x0 => {
                        // STS k16, Rr
                        let addr = self.fetch(self.pc) as usize;
                        self.pc += 1;
                        self.write_mem(addr, v);
                        2
                    }
                    0x1 | 0x2 => {
                        let z = self.reg_pair(30);
                        let addr = if (op & 0x0F) == 2 {
                            let nz = z.wrapping_sub(1);
                            self.set_reg_pair(30, nz);
                            nz
                        } else {
                            self.set_reg_pair(30, z.wrapping_add(1));
                            z
                        };
                        self.write_mem(addr as usize, v);
                        2
                    }
                    0x9 | 0xA => {
                        let y = self.reg_pair(28);
                        let addr = if (op & 0x0F) == 0xA {
                            let ny = y.wrapping_sub(1);
                            self.set_reg_pair(28, ny);
                            ny
                        } else {
                            self.set_reg_pair(28, y.wrapping_add(1));
                            y
                        };
                        self.write_mem(addr as usize, v);
                        2
                    }
                    0xC | 0xD | 0xE => {
                        let x = self.reg_pair(26);
                        let addr = match op & 0x0F {
                            0xD => {
                                self.set_reg_pair(26, x.wrapping_add(1));
                                x
                            }
                            0xE => {
                                let nx = x.wrapping_sub(1);
                                self.set_reg_pair(26, nx);
                                nx
                            }
                            _ => x,
                        };
                        self.write_mem(addr as usize, v);
                        2
                    }
                    0xF => {
                        // PUSH Rr
                        self.push_byte(v);
                        2
                    }
                    _ => 1,
                }
            }
            0x4 | 0x5 => {
                if (op & 0x000E) == 0x000C {
                    // JMP
                    let hi = (((op >> 4) & 0x1F) << 1) | (op & 1);
                    let lo = self.fetch(self.pc) as usize;
                    self.pc = ((hi as usize) << 16) | lo;
                    return 3;
                }
                if (op & 0x000E) == 0x000E {
                    // CALL
                    let hi = (((op >> 4) & 0x1F) << 1) | (op & 1);
                    let lo = self.fetch(self.pc) as usize;
                    self.pc += 1;
                    self.push_pc(self.pc);
                    self.pc = ((hi as usize) << 16) | lo;
                    return if self.kind.pc_bytes() == 3 { 5 } else { 4 };
                }
                if (op & 0xFF0F) == 0x9408 {
                    let s = ((op >> 4) & 0x07) as u8;
                    if (op & 0x0080) == 0 {
                        let sr = self.sreg() | (1 << s);
                        self.set_sreg(sr);
                    } else {
                        let sr = self.sreg() & !(1 << s);
                        self.set_sreg(sr);
                    }
                    return 1;
                }
                match op {
                    0x9409 => {
                        self.pc = self.reg_pair(30) as usize;
                        return 2;
                    }
                    0x9419 => {
                        let z = self.reg_pair(30) as usize;
                        let eind = self.data[EIND] as usize;
                        self.pc = (eind << 16) | z;
                        return 2;
                    }
                    0x9509 => {
                        self.push_pc(self.pc);
                        self.pc = self.reg_pair(30) as usize;
                        return 3;
                    }
                    0x9519 => {
                        self.push_pc(self.pc);
                        let z = self.reg_pair(30) as usize;
                        let eind = self.data[EIND] as usize;
                        self.pc = (eind << 16) | z;
                        return 4;
                    }
                    0x9508 => {
                        self.pc = self.pop_pc();
                        return if self.kind.pc_bytes() == 3 { 5 } else { 4 };
                    }
                    0x9518 => {
                        self.pc = self.pop_pc();
                        let sr = self.sreg() | 0x80;
                        self.data[SREG] = sr; // aktif segera setelah RETI
                        return if self.kind.pc_bytes() == 3 { 5 } else { 4 };
                    }
                    0x9588 => {
                        self.halted = true;
                        return 1;
                    }
                    0x9598 | 0x95A8 | 0x95E8 => return 1,
                    0x95C8 => {
                        let z = self.reg_pair(30) as usize;
                        self.data[0] = self.read_flash_byte(z);
                        return 3;
                    }
                    0x95D8 => {
                        let z = self.reg_pair(30) as usize;
                        let rampz = self.data[RAMPZ] as usize;
                        self.data[0] = self.read_flash_byte((rampz << 16) | z);
                        return 3;
                    }
                    _ => {}
                }
                // Operasi 1-register (COM, NEG, SWAP, INC, ASR, LSR, ROR, DEC)
                let d = ((op >> 4) & 0x1F) as usize;
                let vd = self.data[d];
                match op & 0x0F {
                    0x0 => {
                        let res = !vd;
                        self.data[d] = res;
                        let sr = (self.sreg() & !0x1F)
                            | if res == 0 { 0x02 } else { 0 }
                            | if (res & 0x80) != 0 { 0x14 } else { 0 }
                            | 0x01;
                        self.set_sreg(sr);
                    }
                    0x1 => {
                        let res = 0u8.wrapping_sub(vd);
                        self.data[d] = res;
                        self.set_flags_sub(0, vd, res, 0, false);
                    }
                    0x2 => {
                        self.data[d] = vd.rotate_left(4);
                    }
                    0x3 => {
                        let res = vd.wrapping_add(1);
                        self.data[d] = res;
                        let v = u8::from(res == 0x80);
                        let n = (res >> 7) & 1;
                        let z = u8::from(res == 0);
                        let s = n ^ v;
                        let sr = (self.sreg() & !0x1E) | (s << 4) | (v << 3) | (n << 2) | (z << 1);
                        self.set_sreg(sr);
                    }
                    0x5 => {
                        let c = vd & 1;
                        let res = ((vd as i8) >> 1) as u8;
                        self.data[d] = res;
                        self.set_shift_flags(res, c);
                    }
                    0x6 => {
                        let c = vd & 1;
                        let res = vd >> 1;
                        self.data[d] = res;
                        self.set_shift_flags(res, c);
                    }
                    0x7 => {
                        let c_out = vd & 1;
                        let c_in = (self.sreg() & 1) << 7;
                        let res = (vd >> 1) | c_in;
                        self.data[d] = res;
                        self.set_shift_flags(res, c_out);
                    }
                    0xA => {
                        let res = vd.wrapping_sub(1);
                        self.data[d] = res;
                        let v = u8::from(vd == 0x80);
                        let n = (res >> 7) & 1;
                        let z = u8::from(res == 0);
                        let s = n ^ v;
                        let sr = (self.sreg() & !0x1E) | (s << 4) | (v << 3) | (n << 2) | (z << 1);
                        self.set_sreg(sr);
                    }
                    _ => {}
                }
                1
            }
            0x6 => {
                // ADIW
                let d = 24 + (((op >> 4) & 0x03) * 2) as usize;
                let k = (((op >> 2) & 0x30) | (op & 0x0F)) as u16;
                let rd = self.reg_pair(d);
                let res = rd.wrapping_add(k);
                self.set_reg_pair(d, res);
                let v = u8::from((rd & 0x8000) == 0 && (res & 0x8000) != 0);
                let c = u8::from((rd & 0x8000) != 0 && (res & 0x8000) == 0);
                let n = ((res >> 15) & 1) as u8;
                let z = u8::from(res == 0);
                let s = n ^ v;
                let sr = (self.sreg() & !0x1F) | (s << 4) | (v << 3) | (n << 2) | (z << 1) | c;
                self.set_sreg(sr);
                2
            }
            0x7 => {
                // SBIW
                let d = 24 + (((op >> 4) & 0x03) * 2) as usize;
                let k = (((op >> 2) & 0x30) | (op & 0x0F)) as u16;
                let rd = self.reg_pair(d);
                let res = rd.wrapping_sub(k);
                self.set_reg_pair(d, res);
                let v = u8::from((rd & 0x8000) != 0 && (res & 0x8000) == 0);
                let c = u8::from((rd & 0x8000) == 0 && (res & 0x8000) != 0);
                let n = ((res >> 15) & 1) as u8;
                let z = u8::from(res == 0);
                let s = n ^ v;
                let sr = (self.sreg() & !0x1F) | (s << 4) | (v << 3) | (n << 2) | (z << 1) | c;
                self.set_sreg(sr);
                2
            }
            0x8 | 0xA => {
                // CBI / SBI
                let a = ((op >> 3) & 0x1F) as usize + 0x20;
                let b = (op & 0x07) as u8;
                let cur = self.read_mem(a);
                let next = if sub == 0x8 {
                    cur & !(1 << b)
                } else {
                    cur | (1 << b)
                };
                self.write_mem(a, next);
                2
            }
            0x9 | 0xB => {
                // SBIC / SBIS
                let a = ((op >> 3) & 0x1F) as usize + 0x20;
                let b = (op & 0x07) as u8;
                let bit = (self.read_mem(a) >> b) & 1;
                let cond = if sub == 0x9 { bit == 0 } else { bit == 1 };
                self.skip_next_if(cond)
            }
            _ => {
                // 0xC..0xF -> MUL
                let d = ((op >> 4) & 0x1F) as usize;
                let r = (((op >> 5) & 0x10) | (op & 0x0F)) as usize;
                let prod = (self.data[d] as u16) * (self.data[r] as u16);
                self.set_reg_pair(0, prod);
                let mut sr = self.sreg() & !0x03;
                if prod == 0 { sr |= 0x02; }
                if (prod & 0x8000) != 0 { sr |= 0x01; }
                self.set_sreg(sr);
                2
            }
        }
    }

    fn set_shift_flags(&mut self, res: u8, carry: u8) {
        let n = (res >> 7) & 1;
        let v = n ^ carry;
        let s = n ^ v;
        let z = u8::from(res == 0);
        let sr = (self.sreg() & !0x1F) | (s << 4) | (v << 3) | (n << 2) | (z << 1) | carry;
        self.set_sreg(sr);
    }

    #[inline]
    fn read_flash_byte(&self, byte_addr: usize) -> u8 {
        let word = self.fetch(byte_addr >> 1);
        if (byte_addr & 1) == 0 {
            (word & 0xFF) as u8
        } else {
            (word >> 8) as u8
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_input_pins_preserves_active_dht11_low_pulse() {
        let mut mcu = AvrMcu::new(McuKind::Atmega328p, vec![0; 128]);
        // Setel D3 (PD3) ke mode INPUT_PULLUP dan siapkan pulsa LOW aktif DHT11
        mcu.data[0x2A] &= !(1 << 3); // DDRD bit 3 = 0 (INPUT)
        mcu.data[0x2B] |= 1 << 3; // PORTD bit 3 = 1 (PULLUP)
        mcu.dht11_links.push(Dht11Link {
            is_dht22: false,
            uid: "dht-1".to_string(),
            data_pin: 3,
            temp_c: 42.0,
            humidity: 85.0,
            host_low_start: 0,
            was_out_low: false,
            tx_start_cyc: 0,
            tx_edges: build_dht11_waveform(85, 42),
            tx_idx: 0,
        });
        mcu.cycles = 50 * 16; // tepat di tengah pulsa respons LOW 80 us (30..110 us)
        // Simulasikan SPICE menulis tegangan pullup pasif 5V lalu refresh_input_pins()
        mcu.set_external_pin_voltage(3, 5.0);
        mcu.refresh_input_pins();
        assert_eq!(mcu.external_voltages[3], 0.0);
        assert_eq!(mcu.data[0x29] & (1 << 3), 0); // PIND bit 3 wajib tetap LOW
    }
}
