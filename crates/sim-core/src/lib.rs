pub mod avr;
pub mod debug;
pub mod hex;
pub mod peripherals;
pub mod spice;

use avr::AvrMcu;
use debug::DebugState;
use hex::parse_intel_hex;
use peripherals::{
    servo_pulse_us_to_angle, GpsOutput, Lcd1602Decoder, Lcd2004Output, LcdOutput, MatrixOutput, OledOutput, RfidOutput,
    SdCardOutput, Ssd1306Decoder, St7735Output, Tm1637Output,
};
use serde::Serialize;
use spice::{mcu_kind_for_board, CircuitInput, LedOutput, Netlist};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

pub fn core_version() -> &'static str {
    "0.4.0-phase4.5"
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimSnapshot {
    pub sim_time_ms: f64,
    pub cycles: u64,
    pub serial_out: String,
    pub baud_rate: u32,
    pub pin13_high: bool,
    pub led_states: HashMap<String, LedOutput>,
    pub pin_voltages: HashMap<String, f32>,
    pub buzzer_active: HashMap<String, bool>,
    pub traffic_lights: HashMap<String, [f32; 3]>,
    pub motor_speeds: HashMap<String, f32>,
    pub relay_states: HashMap<String, bool>,
    pub relay4_states: HashMap<String, [bool; 4]>,
    pub multimeter_volts: HashMap<String, f32>,
    pub servo_angles: HashMap<String, f32>,
    pub lcd_displays: HashMap<String, LcdOutput>,
    pub lcd2004_displays: HashMap<String, Lcd2004Output>,
    pub oled_displays: HashMap<String, OledOutput>,
    pub tm1637_displays: HashMap<String, Tm1637Output>,
    pub neopixels: HashMap<String, Vec<String>>,
    pub dht_readings: HashMap<String, [f32; 2]>,
    pub rtc_times: HashMap<String, String>,
    pub mpu_states: HashMap<String, [f32; 2]>,
    pub led_matrices: HashMap<String, MatrixOutput>,
    pub rfid_states: HashMap<String, RfidOutput>,
    pub stepper_angles: HashMap<String, [f32; 2]>,
    pub robot_arms: HashMap<String, [f32; 3]>,
    pub l298n_states: HashMap<String, [f32; 2]>,
    pub conveyor_states: HashMap<String, f32>,
    pub water_tanks: HashMap<String, [f32; 2]>,
    pub lm2596_volts: HashMap<String, f32>,
    pub bme280_readings: HashMap<String, [f32; 3]>,
    pub bh1750_lux: HashMap<String, f32>,
    pub ina219_readings: HashMap<String, [f32; 2]>,
    pub ds18b20_temps: HashMap<String, f32>,
    pub tcs3200_colors: HashMap<String, [u8; 3]>,
    pub gps_states: HashMap<String, GpsOutput>,
    pub tft_displays: HashMap<String, St7735Output>,
    pub sd_states: HashMap<String, SdCardOutput>,
    pub warnings: Vec<String>,
    pub hit_breakpoint: Option<u32>,
}

const MAX_DEBUG_HISTORY: usize = 64;

#[derive(Clone)]
struct EngineSnapshot {
    mcu: AvrMcu,
    lcd: Lcd1602Decoder,
    lcd2004: Lcd1602Decoder,
    oled: Ssd1306Decoder,
}

#[wasm_bindgen]
pub struct SimEngine {
    mcu: AvrMcu,
    netlist: Netlist,
    lcd: Lcd1602Decoder,
    lcd2004: Lcd1602Decoder,
    oled: Ssd1306Decoder,
    history: Vec<EngineSnapshot>,
    history_cursor: usize,
}

#[wasm_bindgen]
impl SimEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(board_id: &str, hex_str: &str, circuit_json: &str) -> Result<SimEngine, JsValue> {
        Self::new_inner(board_id, hex_str, circuit_json).map_err(|e| JsValue::from_str(&e))
    }

    pub fn update_circuit(&mut self, circuit_json: &str) -> Result<(), JsValue> {
        let input: CircuitInput = serde_json::from_str(circuit_json)
            .map_err(|e| JsValue::from_str(&format!("JSON rangkaian tidak valid: {e}")))?;
        self.netlist = Netlist::new(input);
        Ok(())
    }

    pub fn set_component_prop(&mut self, uid: &str, key: &str, value_json: &str) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(value_json) {
            self.netlist.set_prop(uid, key, val);
        }
    }

    pub fn push_serial_rx(&mut self, text: &str) {
        self.mcu.push_serial_rx(text.as_bytes());
    }

    pub fn set_rtc_epoch(&mut self, unix_secs: f64) {
        if unix_secs.is_finite() && unix_secs >= 0.0 {
            self.mcu.rtc_ds3231.set_unix_secs(unix_secs.floor() as u64, self.mcu.cycles);
        }
    }

    pub fn reset(&mut self) {
        self.mcu.reset();
        self.lcd.reset();
        self.lcd2004.reset();
        self.oled.reset();
        self.history.clear();
        self.history_cursor = 0;
    }

    pub fn step_ms(&mut self, delta_ms: f64) -> Result<JsValue, JsValue> {
        let snap = self.step_ms_inner(delta_ms);
        let json = serde_json::to_string(&snap)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi snapshot: {e}")))?;
        Ok(JsValue::from_str(&json))
    }

    pub fn step_instruction(&mut self) -> Result<JsValue, JsValue> {
        let snap = self.step_instruction_inner();
        let json = serde_json::to_string(&snap)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi snapshot: {e}")))?;
        Ok(JsValue::from_str(&json))
    }

    pub fn set_breakpoints(&mut self, addrs_json: &str) {
        if let Ok(addrs) = serde_json::from_str::<Vec<u32>>(addrs_json) {
            self.mcu.set_breakpoints_bytes(&addrs);
        }
    }

    pub fn get_debug_state(&self) -> Result<JsValue, JsValue> {
        let mut dbg: DebugState = self.mcu.debug_state();
        dbg.history_len = self.history.len();
        dbg.history_index = if self.history.is_empty() { 0 } else { self.history_cursor };
        let json = serde_json::to_string(&dbg)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi debug state: {e}")))?;
        Ok(JsValue::from_str(&json))
    }

    pub fn read_memory(&self, start: usize, len: usize) -> Vec<u8> {
        self.mcu.read_memory(start, len)
    }

    pub fn capture_snapshot(&mut self) {
        self.record_snapshot();
    }

    pub fn step_back(&mut self) -> Result<JsValue, JsValue> {
        let snap = self
            .step_back_inner()
            .ok_or_else(|| JsValue::from_str("Tidak ada snapshot sebelumnya."))?;
        let json = serde_json::to_string(&snap)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi snapshot: {e}")))?;
        Ok(JsValue::from_str(&json))
    }

    pub fn step_forward(&mut self) -> Result<JsValue, JsValue> {
        let snap = self
            .step_forward_inner()
            .ok_or_else(|| JsValue::from_str("Tidak ada snapshot berikutnya."))?;
        let json = serde_json::to_string(&snap)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi snapshot: {e}")))?;
        Ok(JsValue::from_str(&json))
    }

    pub fn jump_snapshot(&mut self, index: usize) -> Result<JsValue, JsValue> {
        let snap = self
            .jump_snapshot_inner(index)
            .ok_or_else(|| JsValue::from_str("Indeks snapshot di luar batas."))?;
        let json = serde_json::to_string(&snap)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi snapshot: {e}")))?;
        Ok(JsValue::from_str(&json))
    }

    pub fn take_logic_trace(&mut self) -> Result<JsValue, JsValue> {
        let trace = self.mcu.take_logic_trace();
        let json = serde_json::to_string(&trace)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi trace: {e}")))?;
        Ok(JsValue::from_str(&json))
    }
}

impl SimEngine {
    pub fn new_inner(
        board_id: &str,
        hex_str: &str,
        circuit_json: &str,
    ) -> Result<Self, String> {
        let kind = mcu_kind_for_board(board_id);
        let flash = parse_intel_hex(hex_str, kind.flash_bytes())?;
        let input: CircuitInput = serde_json::from_str(circuit_json)
            .map_err(|e| format!("JSON rangkaian tidak valid: {e}"))?;
        Ok(Self {
            mcu: AvrMcu::new(kind, flash),
            netlist: Netlist::new(input),
            lcd: Lcd1602Decoder::default(),
            lcd2004: Lcd1602Decoder::default(),
            oled: Ssd1306Decoder::default(),
            history: Vec::new(),
            history_cursor: 0,
        })
    }

    pub fn record_snapshot(&mut self) {
        if !self.history.is_empty() && self.history_cursor + 1 < self.history.len() {
            self.history.truncate(self.history_cursor + 1);
        }
        if let Some(last) = self.history.last() {
            if last.mcu.cycles == self.mcu.cycles && last.mcu.pc == self.mcu.pc {
                return;
            }
        }
        self.history.push(EngineSnapshot {
            mcu: self.mcu.clone(),
            lcd: self.lcd.clone(),
            lcd2004: self.lcd2004.clone(),
            oled: self.oled.clone(),
        });
        if self.history.len() > MAX_DEBUG_HISTORY {
            self.history.remove(0);
        }
        self.history_cursor = self.history.len() - 1;
    }

    fn apply_snapshot(&mut self, index: usize) -> Option<SimSnapshot> {
        let snap = self.history.get(index)?.clone();
        self.mcu = snap.mcu;
        self.lcd = snap.lcd;
        self.lcd2004 = snap.lcd2004;
        self.oled = snap.oled;
        self.history_cursor = index;
        // Skip draining serial/I2C agar rewind tidak menduplikasi output.
        Some(self.finish_step_snapshot(false))
    }

    pub fn step_back_inner(&mut self) -> Option<SimSnapshot> {
        if self.history.is_empty() || self.history_cursor == 0 {
            return None;
        }
        self.apply_snapshot(self.history_cursor - 1)
    }

    pub fn step_forward_inner(&mut self) -> Option<SimSnapshot> {
        if self.history_cursor + 1 >= self.history.len() {
            return None;
        }
        self.apply_snapshot(self.history_cursor + 1)
    }

    pub fn jump_snapshot_inner(&mut self, index: usize) -> Option<SimSnapshot> {
        if index >= self.history.len() {
            return None;
        }
        self.apply_snapshot(index)
    }

    pub fn step_ms_inner(&mut self, delta_ms: f64) -> SimSnapshot {
        // Jika lanjut eksekusi dari posisi rewind, buang cabang masa depan.
        if !self.history.is_empty() && self.history_cursor + 1 < self.history.len() {
            self.history.truncate(self.history_cursor + 1);
        }
        // Batasi maksimal 50 ms per frame agar tab browser tetap responsif
        let clamped_ms = delta_ms.clamp(0.1, 50.0);
        let target_cycles = (clamped_ms * 16_000.0).round() as u64;

        // Selesaikan netlist sebelum langkah CPU agar tegangan tombol/sensor terbaca
        self.netlist.solve(&mut self.mcu);
        self.mcu.step_cycles(target_cycles);
        let snap = self.finish_step_snapshot(true);
        if snap.hit_breakpoint.is_some() {
            self.record_snapshot();
        }
        snap
    }

    pub fn step_instruction_inner(&mut self) -> SimSnapshot {
        if self.history.is_empty() {
            self.record_snapshot();
        }
        self.netlist.solve(&mut self.mcu);
        self.mcu.step_one_instruction();
        let snap = self.finish_step_snapshot(true);
        self.record_snapshot();
        snap
    }

    fn finish_step_snapshot(&mut self, live: bool) -> SimSnapshot {
        // Selesaikan netlist setelah langkah CPU untuk menangkap perubahan pin output
        let solved = self.netlist.solve(&mut self.mcu);

        // Proses transaksi I2C/TWI ke decoder LCD 16x2 (0x27/0x3F) & OLED SSD1306 (0x3C/0x3D)
        // hanya ketika modul benar-benar tersambung ke pin SDA/SCL MCU.
        if live {
            let i2c_tx = self.mcu.take_i2c_transactions();
            for (addr, bytes) in i2c_tx {
                match addr {
                    0x27 | 0x3F if self.mcu.has_lcd1602 || self.mcu.has_lcd2004 => {
                        for b in bytes {
                            if self.mcu.has_lcd1602 {
                                self.lcd.write_i2c_byte(b);
                            }
                            if self.mcu.has_lcd2004 {
                                self.lcd2004.write_i2c_byte(b);
                            }
                        }
                    }
                    0x3C | 0x3D if self.mcu.has_oled_ssd1306 => {
                        self.oled.write_transaction(&bytes);
                    }
                    _ => {}
                }
            }
        }

        let mut servo_angles = HashMap::new();
        for (uid, pin_num) in &solved.servo_pins {
            if *pin_num < 70 {
                let pulse = self.mcu.pin_last_pulse_us[*pin_num];
                if let Some(angle) = servo_pulse_us_to_angle(pulse) {
                    servo_angles.insert(uid.clone(), angle);
                }
            }
        }

        let mut robot_arms = HashMap::new();
        for (uid, pins) in &solved.robot_arm_pins {
            let mut angles = [90.0f32, 90.0f32, 45.0f32];
            for (i, opt_p) in pins.iter().enumerate() {
                if let Some(p) = *opt_p {
                    if p < 70 {
                        let pulse = self.mcu.pin_last_pulse_us[p];
                        if let Some(a) = servo_pulse_us_to_angle(pulse) {
                            angles[i] = a;
                        }
                    }
                }
            }
            robot_arms.insert(uid.clone(), angles);
        }

        let mut lcd_displays = HashMap::new();
        let mut lcd2004_displays = HashMap::new();
        let mut oled_displays = HashMap::new();
        let mut bme280_readings = HashMap::new();
        let mut bh1750_lux = HashMap::new();
        let mut ina219_readings = HashMap::new();
        let mut ds18b20_temps = HashMap::new();
        let mut tcs3200_colors = HashMap::new();
        let mut gps_states = HashMap::new();
        let mut tft_displays = HashMap::new();
        let mut sd_states = HashMap::new();
        let mut tm1637_displays = HashMap::new();
        let mut neopixels = HashMap::new();
        let mut dht_readings = HashMap::new();
        let mut rtc_times = HashMap::new();
        let mut mpu_states = HashMap::new();
        let mut led_matrices = HashMap::new();
        let mut rfid_states = HashMap::new();
        let mut stepper_angles = HashMap::new();
        let mut water_tanks = HashMap::new();
        for t in &self.mcu.tm1637_links {
            tm1637_displays.insert(t.uid.clone(), t.decoder.output());
        }
        for n in &mut self.mcu.neopixel_links {
            n.latch_if_idle(self.mcu.cycles);
            neopixels.insert(n.uid.clone(), n.hex_colors());
        }
        for d in &self.mcu.dht11_links {
            dht_readings.insert(d.uid.clone(), [d.temp_c, d.humidity]);
        }
        for m in &self.mcu.led_matrix_links {
            led_matrices.insert(m.uid.clone(), m.decoder.output());
        }
        for r in &self.mcu.rfid_links {
            rfid_states.insert(r.uid.clone(), r.state.output());
        }
        for s in &self.mcu.stepper_links {
            stepper_angles.insert(s.uid.clone(), [s.angle_deg(), s.step_pos as f32]);
        }
        for w in &self.mcu.water_tank_links {
            water_tanks.insert(w.uid.clone(), [w.level_pct, if w.pump_on { 1.0 } else { 0.0 }]);
        }
        for d in &self.mcu.ds18b20_links {
            ds18b20_temps.insert(d.uid.clone(), d.temp_c);
        }
        for c in &self.mcu.tcs3200_links {
            tcs3200_colors.insert(c.uid.clone(), [c.r, c.g, c.b]);
        }
        for g in &self.mcu.gps_links {
            gps_states.insert(
                g.uid.clone(),
                GpsOutput {
                    lat: g.lat,
                    lon: g.lon,
                    sats: g.sats,
                    fix: g.sats >= 3,
                    last_nmea: g.last_nmea.clone(),
                },
            );
        }
        for t in &self.mcu.tft_links {
            tft_displays.insert(t.uid.clone(), t.decoder.output());
        }
        for s in &self.mcu.sd_links {
            sd_states.insert(s.uid.clone(), s.state.output());
        }
        let rtc_hms = self.mcu.rtc_ds3231.format_hms(self.mcu.cycles);
        for c in &self.netlist.components {
            if c.type_id == "LCD1602" && self.mcu.has_lcd1602 {
                lcd_displays.insert(c.uid.clone(), self.lcd.output());
            } else if c.type_id == "LCD2004" && self.mcu.has_lcd2004 {
                lcd2004_displays.insert(c.uid.clone(), self.lcd2004.output_20x4());
            } else if c.type_id == "BME280" {
                bme280_readings.insert(
                    c.uid.clone(),
                    [
                        self.mcu.bme280.temp_c,
                        self.mcu.bme280.humidity_pct,
                        self.mcu.bme280.pressure_hpa,
                    ],
                );
            } else if c.type_id == "BH1750" {
                bh1750_lux.insert(c.uid.clone(), self.mcu.bh1750.lux);
            } else if c.type_id == "INA219" {
                ina219_readings.insert(
                    c.uid.clone(),
                    [self.mcu.ina219.bus_v, self.mcu.ina219.current_ma],
                );
            } else if c.type_id == "OLED_SSD1306" && self.mcu.has_oled_ssd1306 {
                oled_displays.insert(c.uid.clone(), self.oled.output());
            } else if c.type_id == "RTC_DS3231" && self.mcu.has_ds3231 {
                rtc_times.insert(c.uid.clone(), rtc_hms.clone());
            } else if c.type_id == "MPU6050" {
                mpu_states.insert(
                    c.uid.clone(),
                    [self.mcu.mpu6050.pitch_deg, self.mcu.mpu6050.roll_deg],
                );
            }
        }

        let serial_out = if live {
            let tx_bytes = self.mcu.take_serial_tx();
            String::from_utf8_lossy(&tx_bytes).into_owned()
        } else {
            String::new()
        };
        let pin13 = self.mcu.pin_state(13);

        SimSnapshot {
            sim_time_ms: self.mcu.cycles as f64 / 16_000.0,
            cycles: self.mcu.cycles,
            serial_out,
            baud_rate: self.mcu.baud_rate(),
            pin13_high: pin13.is_output && pin13.drive_level >= 0.5,
            led_states: solved.led_states,
            pin_voltages: solved.pin_voltages,
            buzzer_active: solved.buzzer_active,
            traffic_lights: solved.traffic_lights,
            motor_speeds: solved.motor_speeds,
            relay_states: solved.relay_states,
            relay4_states: solved.relay4_states,
            multimeter_volts: solved.multimeter_volts,
            servo_angles,
            lcd_displays,
            lcd2004_displays,
            oled_displays,
            tm1637_displays,
            neopixels,
            dht_readings,
            rtc_times,
            mpu_states,
            led_matrices,
            rfid_states,
            stepper_angles,
            robot_arms,
            l298n_states: solved.l298n_states,
            conveyor_states: solved.conveyor_states,
            water_tanks,
            lm2596_volts: solved.lm2596_volts,
            bme280_readings,
            bh1750_lux,
            ina219_readings,
            ds18b20_temps,
            tcs3200_colors,
            gps_states,
            tft_displays,
            sd_states,
            warnings: solved.warnings,
            hit_breakpoint: self.mcu.hit_breakpoint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_intel_hex(words: &[u16]) -> String {
        let mut out = String::new();
        for (idx, chunk) in words.chunks(8).enumerate() {
            let addr = (idx * 16) as u16;
            let count = (chunk.len() * 2) as u8;
            let mut sum: u8 = count
                .wrapping_add((addr >> 8) as u8)
                .wrapping_add((addr & 0xFF) as u8);
            let mut data = String::new();
            for &w in chunk {
                let lo = (w & 0xFF) as u8;
                let hi = (w >> 8) as u8;
                sum = sum.wrapping_add(lo).wrapping_add(hi);
                data.push_str(&format!("{lo:02X}{hi:02X}"));
            }
            let csum = (!sum).wrapping_add(1);
            out.push_str(&format!(":{count:02X}{addr:04X}00{data}{csum:02X}\n"));
        }
        out.push_str(":00000001FF\n");
        out
    }

    #[test]
    fn avr_gpio_uart_and_spice_led_work_together() {
        // Program AVR mini:
        // SBI DDRB(0x04), 5  -> 0x9A25 (pin 13 output)
        // SBI PORTB(0x05), 5 -> 0x9A2D (pin 13 HIGH)
        // LDI r16, 'K' (0x4B)-> 0xE40B
        // STS 0x00C6(UDR0), r16 -> 0x9300, 0x00C6
        // loop: RJMP -1      -> 0xCFFF
        let hex = to_intel_hex(&[0x9A25, 0x9A2D, 0xE40B, 0x9300, 0x00C6, 0xCFFF]);
        let circuit = r##"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"res-1","typeId":"RESISTOR","props":{"resistance":220}},
            {"uid":"led-1","typeId":"LED","props":{"color":"#ef4444"}}
          ],
          "wires": [
            {"from":{"uid":"uno-1","pin":"H1_4"},"to":{"uid":"res-1","pin":"2"}},
            {"from":{"uid":"res-1","pin":"1"},"to":{"uid":"led-1","pin":"A"}},
            {"from":{"uid":"led-1","pin":"K"},"to":{"uid":"uno-1","pin":"H1_3"}}
          ]
        }"##;

        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let snap = engine.step_ms_inner(5.0);
        assert_eq!(snap.serial_out, "K");
        assert!(snap.pin13_high);
        let led = snap.led_states.get("led-1").expect("led-1 solved");
        assert!(led.current_ma > 10.0 && led.current_ma < 15.0);
        assert!(led.brightness > 0.7);
        assert!(snap.warnings.is_empty());
    }

    #[test]
    fn spice_detects_overcurrent_without_resistor() {
        let hex = to_intel_hex(&[0x9A25, 0x9A2D, 0xCFFF]);
        let circuit = r##"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"led-1","typeId":"LED","props":{"color":"#ef4444"}}
          ],
          "wires": [
            {"from":{"uid":"uno-1","pin":"H1_4"},"to":{"uid":"led-1","pin":"A"}},
            {"from":{"uid":"led-1","pin":"K"},"to":{"uid":"uno-1","pin":"H1_3"}}
          ]
        }"##;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let snap = engine.step_ms_inner(2.0);
        assert!(!snap.warnings.is_empty());
    }

    #[test]
    fn pot_divider_updates_analog_read_voltage() {
        let hex = to_intel_hex(&[0xCFFF]);
        let circuit = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"pot-1","typeId":"POT","props":{"knob":0.5}}
          ],
          "wires": [
            {"from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"pot-1","pin":"vcc"}},
            {"from":{"uid":"uno-1","pin":"H2_5"},"to":{"uid":"pot-1","pin":"gnd"}},
            {"from":{"uid":"pot-1","pin":"out"},"to":{"uid":"uno-1","pin":"H3_5"}}
          ]
        }"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let snap = engine.step_ms_inner(1.0);
        let v_a0 = snap.pin_voltages.get("uno-1:H3_5").copied().unwrap_or(0.0);
        assert!((v_a0 - 2.5).abs() < 0.15, "v_a0 was {v_a0}");
    }

    #[test]
    fn debug_step_breakpoint_and_logic_trace_work() {
        // SBI DDRB(0x04),5 -> 0x0000
        // SBI PORTB(0x05),5 -> 0x0002
        // LDI r16, 0x55 -> 0x0004
        // STS 0x00C6(UDR0), r16 -> 0x0006
        // loop: RJMP -1 -> 0x000A
        let hex = to_intel_hex(&[0x9A25, 0x9A2D, 0xE505, 0x9300, 0x00C6, 0xCFFF]);
        let circuit = r#"{"components":[{"uid":"uno-1","typeId":"UNO","props":{}}],"wires":[]}"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();

        // Step 1 instruksi (SBI DDRB, 5)
        engine.step_instruction_inner();
        let d1 = engine.mcu.debug_state();
        assert_eq!(d1.pc_bytes, 0x0002);
        assert_eq!(d1.mnemonic, "SBI 0x05, 5");

        // Pasang breakpoint di 0x0006 (sebelum STS UDR0) lalu run
        engine.mcu.set_breakpoints_bytes(&[0x0006]);
        let snap = engine.step_ms_inner(1.0);
        assert_eq!(snap.hit_breakpoint, Some(0x0006));
        assert_eq!(engine.mcu.debug_state().regs[16], 0x55);

        // Step melewati breakpoint untuk kirim UART 'U'
        engine.step_instruction_inner();
        let trace = engine.mcu.take_logic_trace();
        assert!(!trace.events.is_empty(), "harus ada event perubahan pin");
        assert!(trace.current_mask & (1 << 13) != 0, "D13 harus HIGH");
        assert!(trace.proto.iter().any(|p| p.bus == "UART" && p.summary.contains("'U'")));
    }

    #[test]
    fn spi_write_synthesizes_sck_and_mosi_waveforms() {
        // LDI r16, 0xA5 (1010_0101)
        // OUT SPDR(0x2E), r16 -> 0xBD0E
        // loop: RJMP -1
        let hex = to_intel_hex(&[0xEA05, 0xBD0E, 0xCFFF]);
        let circuit = r#"{"components":[{"uid":"uno-1","typeId":"UNO","props":{}}],"wires":[]}"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();

        engine.step_instruction_inner();
        engine.step_instruction_inner();
        let trace = engine.mcu.take_logic_trace();
        assert!(trace.proto.iter().any(|p| p.bus == "SPI" && p.summary == "TX 0xA5"));
        let sck_high = trace.events.iter().filter(|e| (e.mask & (1 << 13)) != 0).count();
        let mosi_high = trace.events.iter().filter(|e| (e.mask & (1 << 11)) != 0).count();
        assert!(sck_high >= 8, "SCK (D13) harus berdetak 8x, dapat {sck_high}");
        assert!(mosi_high >= 4, "MOSI (D11) harus bernilai HIGH untuk bit-1 pada 0xA5, dapat {mosi_high}");
    }

    #[test]
    fn tm1637_open_drain_and_neopixel_and_i2c_sensors_wire_up() {
        let hex = to_intel_hex(&[0xCFFF]);
        let circuit = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"tm-1","typeId":"TM1637","props":{}},
            {"uid":"np-1","typeId":"NEOPIXEL_STRIP","props":{}},
            {"uid":"dht-1","typeId":"DHT11","props":{"temperature":29,"humidity":65}},
            {"uid":"rtc-1","typeId":"RTC_DS3231","props":{}},
            {"uid":"mpu-1","typeId":"MPU6050","props":{"pitch":30,"roll":-15}}
          ],
          "wires": [
            {"from":{"uid":"uno-1","pin":"H0_5"},"to":{"uid":"tm-1","pin":"clk"}},
            {"from":{"uid":"uno-1","pin":"H0_4"},"to":{"uid":"tm-1","pin":"dio"}},
            {"from":{"uid":"uno-1","pin":"H0_1"},"to":{"uid":"np-1","pin":"din"}},
            {"from":{"uid":"uno-1","pin":"H0_3"},"to":{"uid":"dht-1","pin":"data"}},
            {"from":{"uid":"uno-1","pin":"H1_1"},"to":{"uid":"rtc-1","pin":"sda"}},
            {"from":{"uid":"uno-1","pin":"H1_0"},"to":{"uid":"rtc-1","pin":"scl"}},
            {"from":{"uid":"uno-1","pin":"H1_1"},"to":{"uid":"mpu-1","pin":"sda"}},
            {"from":{"uid":"uno-1","pin":"H1_0"},"to":{"uid":"mpu-1","pin":"scl"}}
          ]
        }"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        engine.set_rtc_epoch(1_798_200_000.0);
        let snap = engine.step_ms_inner(1.0);
        assert!(engine.mcu.has_ds3231);
        assert!(engine.mcu.has_mpu6050);
        assert!(snap.rtc_times.get("rtc-1").map(|s| s.len()).unwrap_or(0) == 8);
        assert_eq!(snap.mpu_states.get("mpu-1"), Some(&[30.0, -15.0]));
        assert_eq!(snap.dht_readings.get("dht-1"), Some(&[29.0, 65.0]));
        assert!(snap.tm1637_displays.contains_key("tm-1"));
        assert_eq!(snap.neopixels.get("np-1").map(|v| v.len()), Some(8));
    }

    #[test]
    fn i2c_sensors_require_wiring_but_keep_slider_props() {
        let hex = to_intel_hex(&[0xCFFF]);
        let circuit = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"rtc-1","typeId":"RTC_DS3231","props":{}},
            {"uid":"mpu-1","typeId":"MPU6050","props":{"pitch":42,"roll":-18}}
          ],
          "wires": []
        }"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let snap = engine.step_ms_inner(1.0);
        assert!(!engine.mcu.has_ds3231);
        assert!(!engine.mcu.has_mpu6050);
        assert_eq!(snap.mpu_states.get("mpu-1"), Some(&[42.0, -18.0]));
    }

    #[test]
    fn batch2_components_and_i2c_lcd_oled_wiring_checks_work() {
        let hex = to_intel_hex(&[0xCFFF]);
        // 1. LCD1602, OLED_SSD1306, RTC_DS3231 tanpa kabel -> tidak aktif
        let unwired = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"lcd-1","typeId":"LCD1602","props":{}},
            {"uid":"oled-1","typeId":"OLED_SSD1306","props":{}},
            {"uid":"rtc-1","typeId":"RTC_DS3231","props":{}}
          ],
          "wires": []
        }"#;
        let mut eng_u = SimEngine::new_inner("arduino:avr:uno", &hex, unwired).unwrap();
        let snap_u = eng_u.step_ms_inner(1.0);
        assert!(!eng_u.mcu.has_lcd1602);
        assert!(!eng_u.mcu.has_oled_ssd1306);
        assert!(!eng_u.mcu.has_ds3231);
        assert!(snap_u.lcd_displays.is_empty());
        assert!(snap_u.oled_displays.is_empty());
        assert!(snap_u.rtc_times.is_empty());

        // 2. Seluruh 11 komponen Batch 2 berkabel + LM2596/NPN/L298N/Joystick/Tank
        let wired = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"bat-1","typeId":"BATTERY18650","props":{"voltage":9.0}},
            {"uid":"buck-1","typeId":"LM2596","props":{"vout":5.0}},
            {"uid":"mm-1","typeId":"MULTIMETER","props":{}},
            {"uid":"q-1","typeId":"TRANSISTOR_NPN","props":{}},
            {"uid":"joy-1","typeId":"JOYSTICK","props":{"joyX":100,"joyY":0,"pressed":true}},
            {"uid":"enc-1","typeId":"ROTARY_ENCODER","props":{"encStep":2,"pressed":false}},
            {"uid":"l298-1","typeId":"L298N","props":{}},
            {"uid":"mat-1","typeId":"LED_MATRIX","props":{}},
            {"uid":"rfid-1","typeId":"RFID_RC522","props":{"cardPresent":true,"cardUid":"12 34 56 78"}},
            {"uid":"stp-1","typeId":"STEPPER_28BYJ","props":{}},
            {"uid":"arm-1","typeId":"ROBOT_ARM","props":{}},
            {"uid":"cnv-1","typeId":"CONVEYOR","props":{"boxDetected":true}},
            {"uid":"tnk-1","typeId":"WATER_TANK","props":{"level":60}},
            {"uid":"lcd-1","typeId":"LCD1602","props":{}},
            {"uid":"oled-1","typeId":"OLED_SSD1306","props":{}}
          ],
          "wires": [
            {"from":{"uid":"bat-1","pin":"pos"},"to":{"uid":"buck-1","pin":"in_pos"}},
            {"from":{"uid":"bat-1","pin":"neg"},"to":{"uid":"buck-1","pin":"in_neg"}},
            {"from":{"uid":"bat-1","pin":"neg"},"to":{"uid":"uno-1","pin":"H1_3"}},
            {"from":{"uid":"buck-1","pin":"out_pos"},"to":{"uid":"mm-1","pin":"pos"}},
            {"from":{"uid":"buck-1","pin":"out_neg"},"to":{"uid":"mm-1","pin":"neg"}},
            {"from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"q-1","pin":"b"}},
            {"from":{"uid":"uno-1","pin":"H1_3"},"to":{"uid":"q-1","pin":"e"}},
            {"from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"joy-1","pin":"vcc"}},
            {"from":{"uid":"uno-1","pin":"H1_3"},"to":{"uid":"joy-1","pin":"gnd"}},
            {"from":{"uid":"uno-1","pin":"H3_5"},"to":{"uid":"joy-1","pin":"vrx"}},
            {"from":{"uid":"uno-1","pin":"H3_4"},"to":{"uid":"joy-1","pin":"vry"}},
            {"from":{"uid":"uno-1","pin":"H0_5"},"to":{"uid":"enc-1","pin":"clk"}},
            {"from":{"uid":"uno-1","pin":"H0_4"},"to":{"uid":"enc-1","pin":"dt"}},
            {"from":{"uid":"bat-1","pin":"pos"},"to":{"uid":"l298-1","pin":"v12"}},
            {"from":{"uid":"uno-1","pin":"H1_3"},"to":{"uid":"l298-1","pin":"gnd"}},
            {"from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"l298-1","pin":"ena"}},
            {"from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"l298-1","pin":"in1"}},
            {"from":{"uid":"uno-1","pin":"H1_3"},"to":{"uid":"l298-1","pin":"in2"}},
            {"from":{"uid":"uno-1","pin":"H1_6"},"to":{"uid":"mat-1","pin":"din"}},
            {"from":{"uid":"uno-1","pin":"H1_4"},"to":{"uid":"mat-1","pin":"clk"}},
            {"from":{"uid":"uno-1","pin":"H1_7"},"to":{"uid":"mat-1","pin":"cs"}},
            {"from":{"uid":"uno-1","pin":"H1_7"},"to":{"uid":"rfid-1","pin":"sda"}},
            {"from":{"uid":"uno-1","pin":"H1_9"},"to":{"uid":"stp-1","pin":"in1"}},
            {"from":{"uid":"uno-1","pin":"H1_8"},"to":{"uid":"stp-1","pin":"in2"}},
            {"from":{"uid":"uno-1","pin":"H0_0"},"to":{"uid":"stp-1","pin":"in3"}},
            {"from":{"uid":"uno-1","pin":"H0_1"},"to":{"uid":"stp-1","pin":"in4"}},
            {"from":{"uid":"uno-1","pin":"H0_2"},"to":{"uid":"arm-1","pin":"s1"}},
            {"from":{"uid":"uno-1","pin":"H0_3"},"to":{"uid":"arm-1","pin":"s2"}},
            {"from":{"uid":"uno-1","pin":"H1_5"},"to":{"uid":"arm-1","pin":"grip"}},
            {"from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"cnv-1","pin":"pwm"}},
            {"from":{"uid":"uno-1","pin":"H1_3"},"to":{"uid":"cnv-1","pin":"dir"}},
            {"from":{"uid":"uno-1","pin":"H3_3"},"to":{"uid":"tnk-1","pin":"lvl"}},
            {"from":{"uid":"uno-1","pin":"H1_1"},"to":{"uid":"lcd-1","pin":"sda"}},
            {"from":{"uid":"uno-1","pin":"H1_0"},"to":{"uid":"lcd-1","pin":"scl"}},
            {"from":{"uid":"uno-1","pin":"H1_1"},"to":{"uid":"oled-1","pin":"sda"}},
            {"from":{"uid":"uno-1","pin":"H1_0"},"to":{"uid":"oled-1","pin":"scl"}}
          ]
        }"#;
        let mut eng = SimEngine::new_inner("arduino:avr:uno", &hex, wired).unwrap();
        let snap = eng.step_ms_inner(1.0);
        assert!(eng.mcu.has_lcd1602);
        assert!(eng.mcu.has_oled_ssd1306);
        assert!(snap.lm2596_volts.get("buck-1").copied().unwrap_or(0.0) > 4.5);
        assert!(snap.multimeter_volts.get("mm-1").copied().unwrap_or(0.0) > 4.5);
        assert!(snap.pin_voltages.get("joy-1:vrx").copied().unwrap_or(0.0) > 4.5);
        assert!(snap.pin_voltages.get("joy-1:vry").copied().unwrap_or(5.0) < 0.5);
        assert!(snap.l298n_states.get("l298-1").copied().unwrap_or([0.0, 0.0])[0] > 0.8);
        assert!(snap.conveyor_states.get("cnv-1").copied().unwrap_or(0.0) > 0.8);
        assert_eq!(snap.rfid_states.get("rfid-1").map(|r| r.uid_hex.as_str()), Some("12 34 56 78"));
        assert!(snap.led_matrices.contains_key("mat-1"));
        assert!(snap.stepper_angles.contains_key("stp-1"));
        assert!(snap.robot_arms.contains_key("arm-1"));
        assert_eq!(snap.water_tanks.get("tnk-1").map(|w| w[0].round()), Some(60.0));
        assert!(snap.pin_voltages.get("tnk-1:lvl").copied().unwrap_or(0.0) > 2.8);
    }

    #[test]
    fn solar_panel_supplies_dc_voltage_in_spice() {
        let hex = to_intel_hex(&[0xCFFF]);
        let circuit = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"sol-1","typeId":"SOLAR_PANEL","props":{"voltage":5.5}},
            {"uid":"mm-1","typeId":"MULTIMETER","props":{}}
          ],
          "wires": [
            {"from":{"uid":"sol-1","pin":"pos"},"to":{"uid":"mm-1","pin":"pos"}},
            {"from":{"uid":"sol-1","pin":"neg"},"to":{"uid":"mm-1","pin":"neg"}},
            {"from":{"uid":"sol-1","pin":"neg"},"to":{"uid":"uno-1","pin":"H1_3"}}
          ]
        }"#;
        let mut eng = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let snap = eng.step_ms_inner(1.0);
        assert!(snap.multimeter_volts.get("mm-1").copied().unwrap_or(0.0) > 5.0);
    }

    #[test]
    fn new_11_decoders_unit_verification() {
        use crate::peripherals::*;
        // 1. LCD2004 DDRAM row mapping (0x00, 0x40, 0x14, 0x54)
        let mut lcd = Lcd1602Decoder::default();
        let send_nibble = |l: &mut Lcd1602Decoder, hi: u8, rs: bool| {
            let base = (hi << 4) | 0x08 | if rs { 0x01 } else { 0x00 };
            l.write_i2c_byte(base | 0x04);
            l.write_i2c_byte(base);
        };
        let send_byte = |l: &mut Lcd1602Decoder, v: u8, rs: bool| {
            send_nibble(l, v >> 4, rs);
            send_nibble(l, v & 0x0F, rs);
        };
        send_byte(&mut lcd, 0x80 | 0x14, false); // row 2
        for b in b"ROW3" { send_byte(&mut lcd, *b, true); }
        assert!(lcd.output_20x4().lines[2].starts_with("ROW3"));

        // 2. DHT22 negative temp & decimal humidity waveform (84 edges)
        let wf = build_dht22_waveform(55.5, -12.3);
        assert_eq!(wf.len(), 84);

        // 3. BME280 chip ID 0x60 + raw readback
        let mut bme = Bme280State::default();
        bme.write_transaction(&[0xD0]);
        assert_eq!(bme.read_next_reg(), 0x60);
        bme.temp_c = 25.0;
        bme.humidity_pct = 60.0;
        bme.pressure_hpa = 1013.25;
        bme.write_transaction(&[0xFA]);
        let msb = bme.read_next_reg();
        let lsb = bme.read_next_reg();
        assert!(msb > 0 || lsb > 0);

        // 4. BH1750 lux 16-bit big-endian (lux * 1.2)
        let mut bh = Bh1750State::default();
        bh.lux = 500.0;
        bh.write_transaction(&[0x10]);
        let hi = bh.read_next_byte() as u16;
        let lo = bh.read_next_byte() as u16;
        assert_eq!((hi << 8) | lo, 600);

        // 5. INA219 bus voltage (5.0V -> 1250 LSB << 3 | 0x02) & current (250 mA)
        let mut ina = Ina219State::default();
        ina.bus_v = 5.0;
        ina.current_ma = 250.0;
        ina.write_transaction(&[0x02]);
        let bus_reg = ((ina.read_next_byte() as u16) << 8) | (ina.read_next_byte() as u16);
        assert_eq!(bus_reg >> 3, 1250);

        // 6. DS18B20 scratchpad & Dallas CRC-8
        let sp = build_ds18b20_scratchpad(26.5);
        assert_eq!(dallas_crc8(&sp[0..8]), sp[8]);
        let raw_t = i16::from_le_bytes([sp[0], sp[1]]);
        assert!(((raw_t as f32 / 16.0) - 26.5).abs() < 0.01);

        // 7. GPS NEO-6M NMEA XOR checksum validity
        let (rmc, gga) = build_nmea_pair(-6.2088, 106.8456, 7, 3661);
        assert!(rmc.starts_with("$GPRMC,010101.00,A,0612."));
        assert!(gga.starts_with("$GPGGA,010101.00,0612."));
        let body = rmc.trim().trim_start_matches('$').split('*').next().unwrap();
        let csum = body.bytes().fold(0u8, |a, b| a ^ b);
        assert!(rmc.trim().ends_with(&format!("*{csum:02X}")));

        // 8. TFT ST7735 SPI RGB565 -> RGB332 pixel write
        let mut tft = St7735Decoder::default();
        tft.write_spi(0x11, false); // SLPOUT
        tft.write_spi(0x2C, false); // RAMWR
        tft.write_spi(0xF8, true);  // pure red RGB565 hi
        tft.write_spi(0x00, true);  // lo
        assert!(tft.on);
        assert!(tft.rev >= 2);
        assert!(!tft.output().fb_rgb332_b64.is_empty());

        // 9. MicroSD SPI init sequence (CMD0 -> CMD8 -> CMD55 -> ACMD41)
        let mut sd = SdCardState::default();
        let send_cmd = |s: &mut SdCardState, cmd: u8| -> u8 {
            let mut r = 0xFF;
            for b in [0x40 | cmd, 0, 0, 0, 0, 0x95] {
                r = s.spi_byte(b);
            }
            r
        };
        assert_eq!(send_cmd(&mut sd, 0), 0x01);
        assert_eq!(send_cmd(&mut sd, 8), 0x01);
        for _ in 0..4 { let _ = sd.spi_byte(0xFF); } // drain R7 tail
        assert_eq!(send_cmd(&mut sd, 55), 0x01);
        assert_eq!(send_cmd(&mut sd, 41), 0x00);
        assert!(sd.initialized);
    }

    #[test]
    fn relay4_and_ina219_spice_integration() {
        let hex = to_intel_hex(&[0xCFFF]);
        let circuit = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"r4-1","typeId":"RELAY_4CH","props":{}},
            {"uid":"ina-1","typeId":"INA219","props":{"voltage":12.0,"current":420.0}},
            {"uid":"bat-1","typeId":"BATTERY18650","props":{"voltage":9.0}}
          ],
          "wires": [
            {"id":"w1","from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"r4-1","pin":"in1"}},
            {"id":"w2","from":{"uid":"uno-1","pin":"H2_5"},"to":{"uid":"r4-1","pin":"gnd"}},
            {"id":"w3","from":{"uid":"bat-1","pin":"pos"},"to":{"uid":"ina-1","pin":"vin_pos"}},
            {"id":"w4","from":{"uid":"bat-1","pin":"neg"},"to":{"uid":"ina-1","pin":"vin_neg"}},
            {"id":"w5","from":{"uid":"uno-1","pin":"H3_1"},"to":{"uid":"ina-1","pin":"sda"}},
            {"id":"w6","from":{"uid":"uno-1","pin":"H3_0"},"to":{"uid":"ina-1","pin":"scl"}}
          ]
        }"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let snap = engine.step_ms_inner(0.5);
        assert_eq!(snap.relay4_states.get("r4-1"), Some(&[true, false, false, false]));
        let ina = snap.ina219_readings.get("ina-1").unwrap();
        assert!((ina[0] - 9.0).abs() < 0.25, "expected ~9V from SPICE, got {}", ina[0]);
        assert!((ina[1] - 420.0).abs() < 0.1);
    }

    #[test]
    fn tcs3200_rail_tied_s0_s1_outputs_square_wave() {
        let hex = to_intel_hex(&[0xCFFF]);
        let circuit = r#"{
          "components": [
            {"uid":"uno-1","typeId":"UNO","props":{}},
            {"uid":"tcs-1","typeId":"TCS3200","props":{"red":200,"green":80,"blue":40}}
          ],
          "wires": [
            {"id":"w1","from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"tcs-1","pin":"s0"}},
            {"id":"w2","from":{"uid":"uno-1","pin":"H2_4"},"to":{"uid":"tcs-1","pin":"s1"}},
            {"id":"w3","from":{"uid":"uno-1","pin":"H0_1"},"to":{"uid":"tcs-1","pin":"out"}}
          ]
        }"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();
        let _ = engine.step_ms_inner(0.5);
        assert!(engine.mcu.tcs3200_links[0].s0_rail_high);
        assert!(engine.mcu.tcs3200_links[0].s1_rail_high);
        assert!(engine.mcu.tcs3200_links[0].next_toggle_cyc > 0);
    }

    #[test]
    fn ram_hex_dump_reads_sram_and_clamps_bounds() {
        // LDI r16, 0x5A (0xE50A); STS 0x0100, r16 (0x9300, 0x0100); RJMP -1 (0xCFFF)
        let hex = to_intel_hex(&[0xE50A, 0x9300, 0x0100, 0xCFFF]);
        let circuit = r#"{"components":[{"uid":"uno-1","typeId":"UNO","props":{}}],"wires":[]}"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();

        let dbg = engine.mcu.debug_state();
        assert_eq!(dbg.sram_start, 0x0100);
        assert_eq!(dbg.data_len, 0x0900);

        engine.step_instruction_inner(); // LDI r16, 0x5A
        engine.step_instruction_inner(); // STS 0x0100, r16

        let sram = engine.read_memory(0x0100, 8);
        assert_eq!(sram.len(), 8);
        assert_eq!(sram[0], 0x5A);

        // Clamp past end of data space without panic
        let tail = engine.read_memory(0x08FC, 64);
        assert_eq!(tail.len(), 4);
        assert!(engine.read_memory(0x0900, 16).is_empty());
    }

    #[test]
    fn time_travel_step_back_forward_restores_cpu_and_sram() {
        // LDI r16, 0x42 (0xE402); STS 0x0102, r16 (0x9300, 0x0102); INC r16 (0x9503); STS 0x0102, r16; RJMP -1
        let hex = to_intel_hex(&[0xE402, 0x9300, 0x0102, 0x9503, 0x9300, 0x0102, 0xCFFF]);
        let circuit = r#"{"components":[{"uid":"uno-1","typeId":"UNO","props":{}}],"wires":[]}"#;
        let mut engine = SimEngine::new_inner("arduino:avr:uno", &hex, circuit).unwrap();

        engine.step_instruction_inner(); // snapshot 0 (t=0) -> 1 (r16=0x42)
        engine.step_instruction_inner(); // snapshot 2 (sram[0x0102]=0x42)
        engine.step_instruction_inner(); // snapshot 3 (r16=0x43)
        engine.step_instruction_inner(); // snapshot 4 (sram[0x0102]=0x43)

        assert_eq!(engine.history.len(), 5);
        assert_eq!(engine.mcu.debug_state().regs[16], 0x43);
        assert_eq!(engine.read_memory(0x0102, 1)[0], 0x43);

        // Seed pending serial TX and ensure step_back does not drain/duplicate it
        let snap_back = engine.step_back_inner().unwrap();
        assert!(snap_back.serial_out.is_empty());
        assert_eq!(engine.history_cursor, 3);
        assert_eq!(engine.mcu.debug_state().regs[16], 0x43);
        assert_eq!(engine.read_memory(0x0102, 1)[0], 0x42);

        let _ = engine.step_back_inner().unwrap(); // cursor 2
        let _ = engine.step_back_inner().unwrap(); // cursor 1
        assert_eq!(engine.mcu.debug_state().regs[16], 0x42);
        assert_eq!(engine.read_memory(0x0102, 1)[0], 0x00);

        let _ = engine.step_forward_inner().unwrap(); // cursor 2
        assert_eq!(engine.read_memory(0x0102, 1)[0], 0x42);

        let _ = engine.jump_snapshot_inner(4).unwrap(); // cursor 4
        assert_eq!(engine.read_memory(0x0102, 1)[0], 0x43);

        // Reset clears history cleanly
        engine.reset();
        assert!(engine.history.is_empty());
        assert_eq!(engine.history_cursor, 0);
    }
}
