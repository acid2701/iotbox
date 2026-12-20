pub mod avr;
pub mod debug;
pub mod hex;
pub mod peripherals;
pub mod spice;

use avr::AvrMcu;
use debug::DebugState;
use hex::parse_intel_hex;
use peripherals::{servo_pulse_us_to_angle, Lcd1602Decoder, LcdOutput, OledOutput, Ssd1306Decoder};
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
    pub multimeter_volts: HashMap<String, f32>,
    pub servo_angles: HashMap<String, f32>,
    pub lcd_displays: HashMap<String, LcdOutput>,
    pub oled_displays: HashMap<String, OledOutput>,
    pub warnings: Vec<String>,
    pub hit_breakpoint: Option<u32>,
}

#[wasm_bindgen]
pub struct SimEngine {
    mcu: AvrMcu,
    netlist: Netlist,
    lcd: Lcd1602Decoder,
    oled: Ssd1306Decoder,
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

    pub fn reset(&mut self) {
        self.mcu.reset();
        self.lcd.reset();
        self.oled.reset();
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
        let dbg: DebugState = self.mcu.debug_state();
        let json = serde_json::to_string(&dbg)
            .map_err(|e| JsValue::from_str(&format!("Gagal serialisasi debug state: {e}")))?;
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
            oled: Ssd1306Decoder::default(),
        })
    }

    pub fn step_ms_inner(&mut self, delta_ms: f64) -> SimSnapshot {
        // Batasi maksimal 50 ms per frame agar tab browser tetap responsif
        let clamped_ms = delta_ms.clamp(0.1, 50.0);
        let target_cycles = (clamped_ms * 16_000.0).round() as u64;

        // Selesaikan netlist sebelum langkah CPU agar tegangan tombol/sensor terbaca
        self.netlist.solve(&mut self.mcu);
        self.mcu.step_cycles(target_cycles);
        self.finish_step_snapshot()
    }

    pub fn step_instruction_inner(&mut self) -> SimSnapshot {
        self.netlist.solve(&mut self.mcu);
        self.mcu.step_one_instruction();
        self.finish_step_snapshot()
    }

    fn finish_step_snapshot(&mut self) -> SimSnapshot {
        // Selesaikan netlist setelah langkah CPU untuk menangkap perubahan pin output
        let solved = self.netlist.solve(&mut self.mcu);

        // Proses transaksi I2C/TWI ke decoder LCD 16x2 (0x27/0x3F) & OLED SSD1306 (0x3C/0x3D)
        let i2c_tx = self.mcu.take_i2c_transactions();
        for (addr, bytes) in i2c_tx {
            match addr {
                0x27 | 0x3F => {
                    for b in bytes {
                        self.lcd.write_i2c_byte(b);
                    }
                }
                0x3C | 0x3D => {
                    self.oled.write_transaction(&bytes);
                }
                _ => {}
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

        let mut lcd_displays = HashMap::new();
        let mut oled_displays = HashMap::new();
        for c in &self.netlist.components {
            if c.type_id == "LCD1602" {
                lcd_displays.insert(c.uid.clone(), self.lcd.output());
            } else if c.type_id == "OLED_SSD1306" {
                oled_displays.insert(c.uid.clone(), self.oled.output());
            }
        }

        let tx_bytes = self.mcu.take_serial_tx();
        let serial_out = String::from_utf8_lossy(&tx_bytes).into_owned();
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
            multimeter_volts: solved.multimeter_volts,
            servo_angles,
            lcd_displays,
            oled_displays,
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
}
