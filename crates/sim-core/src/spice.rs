use crate::avr::{AvrMcu, Dht11Link, Ds18b20Link, EncoderLink, GpsNeo6mLink, Hcsr04Link, Max7219Link, McuKind, Mfrc522Link, NeoPixelLink, SdCardLink, St7735Link, StepperLink, Tcs3200Link, Tm1637Link, WaterTankLink};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CircuitInput {
    #[serde(default)]
    pub components: Vec<CompInput>,
    #[serde(default)]
    pub wires: Vec<WireInput>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompInput {
    pub uid: String,
    pub type_id: String,
    #[serde(default)]
    pub props: HashMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireInput {
    pub from: WireEnd,
    pub to: WireEnd,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WireEnd {
    pub uid: String,
    pub pin: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedOutput {
    pub brightness: f32,
    pub current_ma: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub g: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct SolveResult {
    pub pin_voltages: HashMap<String, f32>,
    pub led_states: HashMap<String, LedOutput>,
    pub buzzer_active: HashMap<String, bool>,
    pub traffic_lights: HashMap<String, [f32; 3]>,
    pub motor_speeds: HashMap<String, f32>,
    pub relay_states: HashMap<String, bool>,
    pub relay4_states: HashMap<String, [bool; 4]>,
    pub multimeter_volts: HashMap<String, f32>,
    pub servo_pins: HashMap<String, usize>,
    pub robot_arm_pins: HashMap<String, [Option<usize>; 3]>,
    pub l298n_states: HashMap<String, [f32; 2]>,
    pub conveyor_states: HashMap<String, f32>,
    pub lm2596_volts: HashMap<String, f32>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy)]
enum McuRail {
    Gnd,
    V5,
    V33,
    Pin(usize),
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            let p = self.parent[x];
            self.parent[x] = self.parent[p];
            x = p;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

struct LinearEdge {
    a: usize,
    b: usize,
    g: f64,
}

struct VoltageSource {
    pos: usize,
    neg: usize,
    v: f64,
    r_series: f64,
}

struct DiodeElem {
    uid: String,
    kind: DiodeKind,
    anode: usize,
    cathode: usize,
    vf: f64,
    r_on: f64,
    conducting: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiodeKind {
    Plain,
    Led,
    RgbR,
    RgbG,
    RgbB,
    TlR,
    TlY,
    TlG,
}

pub struct Netlist {
    pub components: Vec<CompInput>,
    pub wires: Vec<WireInput>,
    comp_index: HashMap<String, usize>,
}

impl Netlist {
    pub fn new(input: CircuitInput) -> Self {
        let mut comp_index = HashMap::new();
        for (i, c) in input.components.iter().enumerate() {
            comp_index.insert(c.uid.clone(), i);
        }
        Self {
            components: input.components,
            wires: input.wires,
            comp_index,
        }
    }

    pub fn set_prop(&mut self, uid: &str, key: &str, val: serde_json::Value) {
        if let Some(&idx) = self.comp_index.get(uid) {
            self.components[idx].props.insert(key.to_string(), val);
        }
    }

    /// Selesaikan rangkaian DC dengan Modified Nodal Analysis (konduktansi + sumber Thevenin)
    pub fn solve(&self, mcu: &mut AvrMcu) -> SolveResult {
        // 1. Kumpulkan semua endpoint yang terlibat
        let mut key_to_id: HashMap<(String, String), usize> = HashMap::new();
        let mut endpoints: Vec<(String, String)> = Vec::new();
        let mut get_id = |uid: &str, pin: &str| -> usize {
            let key = (uid.to_string(), pin.to_string());
            if let Some(&id) = key_to_id.get(&key) {
                id
            } else {
                let id = endpoints.len();
                endpoints.push(key.clone());
                key_to_id.insert(key, id);
                id
            }
        };

        // Daftarkan pin penting untuk komponen yang ada di kanvas
        for c in &self.components {
            match c.type_id.as_str() {
                "LED" => {
                    get_id(&c.uid, "A");
                    get_id(&c.uid, "K");
                }
                "RGB_LED" => {
                    get_id(&c.uid, "r");
                    get_id(&c.uid, "g");
                    get_id(&c.uid, "b");
                    get_id(&c.uid, "gnd");
                }
                "RESISTOR" | "RESISTOR10K" | "LDR" => {
                    get_id(&c.uid, "1");
                    get_id(&c.uid, "2");
                }
                "DIODE" => {
                    get_id(&c.uid, "a");
                    get_id(&c.uid, "k");
                }
                "POT" => {
                    get_id(&c.uid, "vcc");
                    get_id(&c.uid, "out");
                    get_id(&c.uid, "gnd");
                }
                "BUZZER" => {
                    get_id(&c.uid, "sig");
                    get_id(&c.uid, "gnd");
                }
                "BATTERY18650" | "SOLAR_PANEL" => {
                    get_id(&c.uid, "pos");
                    get_id(&c.uid, "neg");
                }
                "GND" => {
                    get_id(&c.uid, "G");
                }
                "BUTTON" => {
                    get_id(&c.uid, "1a");
                    get_id(&c.uid, "1b");
                    get_id(&c.uid, "2a");
                    get_id(&c.uid, "2b");
                }
                "SLIDE_SWITCH" => {
                    get_id(&c.uid, "1");
                    get_id(&c.uid, "c");
                    get_id(&c.uid, "2");
                }
                "TRAFFIC_LIGHT" => {
                    for p in ["gnd", "r", "y", "g"] {
                        get_id(&c.uid, p);
                    }
                }
                "DCMOTOR" => {
                    get_id(&c.uid, "p1");
                    get_id(&c.uid, "p2");
                }
                "RELAY" => {
                    for p in ["vcc", "gnd", "in", "no", "com", "nc"] {
                        get_id(&c.uid, p);
                    }
                }
                "MULTIMETER" => {
                    get_id(&c.uid, "pos");
                    get_id(&c.uid, "neg");
                }
                "SERVO" => {
                    get_id(&c.uid, "sig");
                }
                "HCSR04" => {
                    get_id(&c.uid, "trig");
                    get_id(&c.uid, "echo");
                }
                "DHT11" | "DHT22" | "DS18B20" => {
                    get_id(&c.uid, "data");
                }
                "RELAY_4CH" => {
                    for p in ["vcc", "gnd", "in1", "in2", "in3", "in4", "no1", "com1", "no2", "com2", "no3", "com3", "no4", "com4"] {
                        get_id(&c.uid, p);
                    }
                }
                "TCS3200" => {
                    for p in ["s0", "s1", "s2", "s3", "oe", "out", "vcc", "gnd"] {
                        get_id(&c.uid, p);
                    }
                }
                "GPS_NEO6M" => {
                    for p in ["vcc", "rx", "tx", "gnd"] {
                        get_id(&c.uid, p);
                    }
                }
                "TFT_ST7735" => {
                    for p in ["gnd", "vcc", "sck", "sda", "res", "dc", "cs", "blk"] {
                        get_id(&c.uid, p);
                    }
                }
                "MICROSD_MODULE" => {
                    for p in ["gnd", "vcc", "miso", "mosi", "sck", "cs"] {
                        get_id(&c.uid, p);
                    }
                }
                "TM1637" => {
                    get_id(&c.uid, "clk");
                    get_id(&c.uid, "dio");
                }
                "NEOPIXEL_STRIP" => {
                    get_id(&c.uid, "din");
                }
                "RTC_DS3231" | "MPU6050" | "LCD1602" | "LCD2004" | "OLED_SSD1306" | "BME280" | "BH1750" => {
                    get_id(&c.uid, "sda");
                    get_id(&c.uid, "scl");
                }
                "INA219" => {
                    for p in ["sda", "scl", "vin_pos", "vin_neg"] {
                        get_id(&c.uid, p);
                    }
                }
                "L298N" => {
                    for p in ["v12", "gnd", "v5", "ena", "in1", "in2", "in3", "in4", "enb", "out1", "out2", "out3", "out4"] {
                        get_id(&c.uid, p);
                    }
                }
                "LM2596" => {
                    for p in ["in_pos", "in_neg", "out_pos", "out_neg"] {
                        get_id(&c.uid, p);
                    }
                }
                "JOYSTICK" => {
                    for p in ["gnd", "vcc", "vrx", "vry", "sw"] {
                        get_id(&c.uid, p);
                    }
                }
                "ROTARY_ENCODER" => {
                    for p in ["clk", "dt", "sw", "vcc", "gnd"] {
                        get_id(&c.uid, p);
                    }
                }
                "ROBOT_ARM" => {
                    for p in ["s1", "s2", "grip"] {
                        get_id(&c.uid, p);
                    }
                }
                "LED_MATRIX" => {
                    for p in ["din", "cs", "clk"] {
                        get_id(&c.uid, p);
                    }
                }
                "STEPPER_28BYJ" => {
                    for p in ["in1", "in2", "in3", "in4"] {
                        get_id(&c.uid, p);
                    }
                }
                "RFID_RC522" => {
                    for p in ["sda", "sck", "mosi", "miso", "rst"] {
                        get_id(&c.uid, p);
                    }
                }
                "TRANSISTOR_NPN" => {
                    for p in ["b", "c", "e"] {
                        get_id(&c.uid, p);
                    }
                }
                "CONVEYOR" => {
                    for p in ["pwm", "dir", "ir_out"] {
                        get_id(&c.uid, p);
                    }
                }
                "WATER_TANK" => {
                    for p in ["pump", "lvl"] {
                        get_id(&c.uid, p);
                    }
                }
                "BARRIER_GATE" => {
                    get_id(&c.uid, "sig");
                    get_id(&c.uid, "led");
                }
                "DIP_SWITCH" => {
                    for p in ["a1", "a2", "a3", "a4", "b1", "b2", "b3", "b4"] {
                        get_id(&c.uid, p);
                    }
                }
                "KEYPAD4X4" => {
                    for p in ["r1", "r2", "r3", "r4", "c1", "c2", "c3", "c4"] {
                        get_id(&c.uid, p);
                    }
                }
                "PIR" | "IR_SENSOR" => {
                    get_id(&c.uid, "out");
                }
                "SOIL_MOISTURE" => {
                    get_id(&c.uid, "ao");
                }
                "MQ2" => {
                    get_id(&c.uid, "a0");
                    get_id(&c.uid, "d0");
                }
                "FLAME_SENSOR" | "SOUND_SENSOR" => {
                    get_id(&c.uid, "ao");
                    get_id(&c.uid, "do");
                }
                "RAIN_SENSOR" => {
                    get_id(&c.uid, "sig");
                }
                _ => {}
            }
        }

        for w in &self.wires {
            get_id(&w.from.uid, &w.from.pin);
            get_id(&w.to.uid, &w.to.pin);
        }

        // Sinkronkan slider MPU6050 lebih awal agar tetap terbarui meski belum berkabel
        if let Some(mpu_comp) = self.components.iter().find(|c| c.type_id == "MPU6050") {
            mcu.mpu6050.pitch_deg = prop_f64(&mpu_comp.props, "pitch", 0.0).clamp(-90.0, 90.0) as f32;
            mcu.mpu6050.roll_deg = prop_f64(&mpu_comp.props, "roll", 0.0).clamp(-90.0, 90.0) as f32;
        }

        if endpoints.is_empty() {
            mcu.has_lcd1602 = false;
            mcu.has_oled_ssd1306 = false;
            mcu.has_lcd2004 = false;
            mcu.has_ds3231 = false;
            mcu.has_mpu6050 = false;
            mcu.has_bme280 = false;
            mcu.has_bh1750 = false;
            mcu.has_ina219 = false;
            return SolveResult::default();
        }

        let mut uf = UnionFind::new(endpoints.len());

        // Hubungkan kabel
        for w in &self.wires {
            if let (Some(&a), Some(&b)) = (
                key_to_id.get(&(w.from.uid.clone(), w.from.pin.clone())),
                key_to_id.get(&(w.to.uid.clone(), w.to.pin.clone())),
            ) {
                uf.union(a, b);
            }
        }

        // Hubungkan internal komponen pasif (breadboard, tombol, saklar, dan semua pin GND)
        let mut breadboard_groups: HashMap<(String, String), usize> = HashMap::new();
        let mut global_gnd_rep: Option<usize> = None;

        for (id, (uid, pin)) in endpoints.iter().enumerate() {
            let Some(&c_idx) = self.comp_index.get(uid) else {
                continue;
            };
            let comp = &self.components[c_idx];
            match comp.type_id.as_str() {
                "BREADBOARD" => {
                    if let Some(group) = breadboard_group(pin) {
                        let key = (uid.clone(), group);
                        if let Some(&first_id) = breadboard_groups.get(&key) {
                            uf.union(first_id, id);
                        } else {
                            breadboard_groups.insert(key, id);
                        }
                    }
                }
                "GND" => {
                    if let Some(g) = global_gnd_rep {
                        uf.union(g, id);
                    } else {
                        global_gnd_rep = Some(id);
                    }
                }
                "UNO" | "NANO" | "MEGA" => {
                    if matches!(map_board_pin(&comp.type_id, pin), Some(McuRail::Gnd)) {
                        if let Some(g) = global_gnd_rep {
                            uf.union(g, id);
                        } else {
                            global_gnd_rep = Some(id);
                        }
                    }
                }
                _ => {}
            }
        }

        for c in &self.components {
            if c.type_id == "BUTTON" {
                let a1 = key_to_id.get(&(c.uid.clone(), "1a".to_string())).copied();
                let b1 = key_to_id.get(&(c.uid.clone(), "1b".to_string())).copied();
                let a2 = key_to_id.get(&(c.uid.clone(), "2a".to_string())).copied();
                let b2 = key_to_id.get(&(c.uid.clone(), "2b".to_string())).copied();
                if let (Some(x), Some(y)) = (a1, b1) {
                    uf.union(x, y);
                }
                if let (Some(x), Some(y)) = (a2, b2) {
                    uf.union(x, y);
                }
                let pressed = c
                    .props
                    .get("pressed")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if pressed {
                    if let (Some(x), Some(y)) = (a1, a2) {
                        uf.union(x, y);
                    }
                }
            } else if c.type_id == "SLIDE_SWITCH" {
                let pos = prop_f64(&c.props, "position", 0.0);
                let c_pin = key_to_id.get(&(c.uid.clone(), "c".to_string())).copied();
                let target_pin = if pos >= 0.5 { "2" } else { "1" };
                let t_pin = key_to_id
                    .get(&(c.uid.clone(), target_pin.to_string()))
                    .copied();
                if let (Some(x), Some(y)) = (c_pin, t_pin) {
                    uf.union(x, y);
                }
            } else if c.type_id == "DIP_SWITCH" {
                for i in 1..=4 {
                    let on = c
                        .props
                        .get(&format!("sw{i}"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if on {
                        let a = key_to_id.get(&(c.uid.clone(), format!("a{i}"))).copied();
                        let b = key_to_id.get(&(c.uid.clone(), format!("b{i}"))).copied();
                        if let (Some(x), Some(y)) = (a, b) {
                            uf.union(x, y);
                        }
                    }
                }
            } else if c.type_id == "KEYPAD4X4" {
                if let Some(key_str) = c.props.get("pressedKey").and_then(|v| v.as_str()) {
                    if let Some((r_pin, c_pin)) = keypad_key_pins(key_str) {
                        let r = key_to_id.get(&(c.uid.clone(), r_pin.to_string())).copied();
                        let col = key_to_id.get(&(c.uid.clone(), c_pin.to_string())).copied();
                        if let (Some(x), Some(y)) = (r, col) {
                            uf.union(x, y);
                        }
                    }
                }
            } else if c.type_id == "LM2596" {
                let in_n = key_to_id.get(&(c.uid.clone(), "in_neg".to_string())).copied();
                let out_n = key_to_id.get(&(c.uid.clone(), "out_neg".to_string())).copied();
                if let (Some(x), Some(y)) = (in_n, out_n) {
                    uf.union(x, y);
                }
            } else if (c.type_id == "JOYSTICK" || c.type_id == "ROTARY_ENCODER")
                && c.props.get("pressed").and_then(|v| v.as_bool()).unwrap_or(false)
            {
                let sw = key_to_id.get(&(c.uid.clone(), "sw".to_string())).copied();
                let gnd = key_to_id.get(&(c.uid.clone(), "gnd".to_string())).copied();
                if let (Some(x), Some(y)) = (sw, gnd) {
                    uf.union(x, y);
                }
            }
        }

        // Petakan root Union-Find menjadi indeks node 0..N (node 0 = GND referensi)
        let mut root_to_node: HashMap<usize, usize> = HashMap::new();
        let mut next_node = 1usize;
        let gnd_root = global_gnd_rep.map(|id| uf.find(id));
        if let Some(gr) = gnd_root {
            root_to_node.insert(gr, 0);
        }

        let mut endpoint_node = vec![0usize; endpoints.len()];
        for (id, node_slot) in endpoint_node.iter_mut().enumerate() {
            let r = uf.find(id);
            let n = if let Some(&existing) = root_to_node.get(&r) {
                existing
            } else {
                let assigned = next_node;
                next_node += 1;
                root_to_node.insert(r, assigned);
                assigned
            };
            *node_slot = n;
        }
        let num_nodes = next_node;

        let node_of = |uid: &str, pin: &str| -> Option<usize> {
            key_to_id
                .get(&(uid.to_string(), pin.to_string()))
                .map(|&id| endpoint_node[id])
        };

        // 2. Kumpulkan elemen rangkaian
        let mut edges: Vec<LinearEdge> = Vec::new();
        let mut sources: Vec<VoltageSource> = Vec::new();
        let mut diodes: Vec<DiodeElem> = Vec::new();
        let mut mcu_pin_nodes: Vec<(usize, usize)> = Vec::new(); // (pin_num, node)
        let mut power_5v_nodes: Vec<usize> = Vec::new();

        for (id, (uid, pin)) in endpoints.iter().enumerate() {
            let Some(&c_idx) = self.comp_index.get(uid) else {
                continue;
            };
            let comp = &self.components[c_idx];
            if matches!(comp.type_id.as_str(), "UNO" | "NANO" | "MEGA") {
                if let Some(rail) = map_board_pin(&comp.type_id, pin) {
                    let n = endpoint_node[id];
                    match rail {
                        McuRail::Gnd => {}
                        McuRail::V5 | McuRail::V33 => {
                            let v = if matches!(rail, McuRail::V5) { 5.0 } else { 3.3 };
                            if matches!(rail, McuRail::V5) {
                                power_5v_nodes.push(n);
                            }
                            sources.push(VoltageSource {
                                pos: n,
                                neg: 0,
                                v,
                                r_series: 0.25,
                            });
                        }
                        McuRail::Pin(pin_num) => {
                            mcu_pin_nodes.push((pin_num, n));
                            let st = mcu.pin_state(pin_num);
                            if st.is_output {
                                sources.push(VoltageSource {
                                    pos: n,
                                    neg: 0,
                                    v: (st.drive_level as f64) * 5.0,
                                    r_series: 25.0,
                                });
                            } else if st.pullup {
                                sources.push(VoltageSource {
                                    pos: n,
                                    neg: 0,
                                    v: 5.0,
                                    r_series: 35_000.0,
                                });
                            } else {
                                edges.push(LinearEdge {
                                    a: n,
                                    b: 0,
                                    g: 1e-7,
                                });
                            }
                        }
                    }
                }
            }
        }

        for c in &self.components {
            match c.type_id.as_str() {
                "RESISTOR" | "RESISTOR10K" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "1"), node_of(&c.uid, "2")) {
                        let default_r = if c.type_id == "RESISTOR10K" {
                            10_000.0
                        } else {
                            220.0
                        };
                        let r = prop_f64(&c.props, "resistance", default_r).max(1.0);
                        edges.push(LinearEdge { a, b, g: 1.0 / r });
                    }
                }
                "LDR" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "1"), node_of(&c.uid, "2")) {
                        let light = prop_f64(&c.props, "light", 0.5).clamp(0.0, 1.0);
                        // Terang = 200 ohm, gelap = 50 kOhm
                        let r = 200.0 + (1.0 - light).powi(2) * 49_800.0;
                        edges.push(LinearEdge { a, b, g: 1.0 / r });
                    }
                }
                "POT" => {
                    if let (Some(vcc), Some(out), Some(gnd)) = (
                        node_of(&c.uid, "vcc"),
                        node_of(&c.uid, "out"),
                        node_of(&c.uid, "gnd"),
                    ) {
                        let knob = prop_f64(&c.props, "knob", 0.5).clamp(0.0, 1.0);
                        let r_top = (1.0 - knob) * 10_000.0 + 10.0;
                        let r_bot = knob * 10_000.0 + 10.0;
                        edges.push(LinearEdge {
                            a: vcc,
                            b: out,
                            g: 1.0 / r_top,
                        });
                        edges.push(LinearEdge {
                            a: out,
                            b: gnd,
                            g: 1.0 / r_bot,
                        });
                    }
                }
                "BUZZER" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "sig"), node_of(&c.uid, "gnd")) {
                        edges.push(LinearEdge { a, b, g: 1.0 / 100.0 });
                    }
                }
                "DCMOTOR" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "p1"), node_of(&c.uid, "p2")) {
                        edges.push(LinearEdge { a, b, g: 1.0 / 20.0 });
                    }
                }
                "RELAY" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "in"), node_of(&c.uid, "gnd")) {
                        edges.push(LinearEdge { a, b, g: 1.0 / 1000.0 });
                    }
                }
                "RELAY_4CH" => {
                    if let Some(g) = node_of(&c.uid, "gnd") {
                        for pin in ["in1", "in2", "in3", "in4"] {
                            if let Some(a) = node_of(&c.uid, pin) {
                                edges.push(LinearEdge { a, b: g, g: 1.0 / 1000.0 });
                            }
                        }
                    }
                }
                "PIR" => {
                    if let Some(n) = node_of(&c.uid, "out") {
                        let motion = c.props.get("motion").and_then(|v| v.as_bool()).unwrap_or(false);
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: if motion { 5.0 } else { 0.0 },
                            r_series: 100.0,
                        });
                    }
                }
                "IR_SENSOR" => {
                    if let Some(n) = node_of(&c.uid, "out") {
                        let detected = c
                            .props
                            .get("detected")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        // Modul LM393 aktif LOW saat ada halangan
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: if detected { 0.0 } else { 5.0 },
                            r_series: 100.0,
                        });
                    }
                }
                "SOIL_MOISTURE" => {
                    if let Some(n) = node_of(&c.uid, "ao") {
                        let moisture = prop_f64(&c.props, "moisture", 40.0).clamp(0.0, 100.0);
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: 5.0 * (1.0 - moisture / 100.0),
                            r_series: 220.0,
                        });
                    }
                }
                "MQ2" => {
                    let gas = prop_f64(&c.props, "gas", 20.0).clamp(0.0, 100.0);
                    if let Some(n) = node_of(&c.uid, "a0") {
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: 5.0 * (gas / 100.0),
                            r_series: 220.0,
                        });
                    }
                    if let Some(n) = node_of(&c.uid, "d0") {
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: if gas >= 50.0 { 0.0 } else { 5.0 },
                            r_series: 100.0,
                        });
                    }
                }
                "FLAME_SENSOR" => {
                    let flame = prop_f64(&c.props, "flame", 0.0).clamp(0.0, 100.0);
                    if let Some(n) = node_of(&c.uid, "ao") {
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: 5.0 * (1.0 - flame / 100.0),
                            r_series: 220.0,
                        });
                    }
                    if let Some(n) = node_of(&c.uid, "do") {
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: if flame >= 40.0 { 0.0 } else { 5.0 },
                            r_series: 100.0,
                        });
                    }
                }
                "RAIN_SENSOR" => {
                    if let Some(n) = node_of(&c.uid, "sig") {
                        let rain = prop_f64(&c.props, "rain", 0.0).clamp(0.0, 100.0);
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: 5.0 * (1.0 - rain / 100.0),
                            r_series: 220.0,
                        });
                    }
                }
                "SOUND_SENSOR" => {
                    let sound = prop_f64(&c.props, "sound", 15.0).clamp(0.0, 100.0);
                    if let Some(n) = node_of(&c.uid, "ao") {
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: 5.0 * (sound / 100.0),
                            r_series: 220.0,
                        });
                    }
                    if let Some(n) = node_of(&c.uid, "do") {
                        sources.push(VoltageSource {
                            pos: n,
                            neg: 0,
                            v: if sound >= 50.0 { 5.0 } else { 0.0 },
                            r_series: 100.0,
                        });
                    }
                }
                "TRAFFIC_LIGHT" => {
                    if let Some(k) = node_of(&c.uid, "gnd") {
                        for (pin, kind, vf) in [
                            ("r", DiodeKind::TlR, 1.85),
                            ("y", DiodeKind::TlY, 2.0),
                            ("g", DiodeKind::TlG, 2.2),
                        ] {
                            if let Some(a) = node_of(&c.uid, pin) {
                                diodes.push(DiodeElem {
                                    uid: c.uid.clone(),
                                    kind,
                                    anode: a,
                                    cathode: k,
                                    vf,
                                    r_on: 220.0, // modul lampu lalu lintas sudah punya resistor internal
                                    conducting: false,
                                });
                            }
                        }
                    }
                }
                "BATTERY18650" => {
                    if let (Some(pos), Some(neg)) = (node_of(&c.uid, "pos"), node_of(&c.uid, "neg"))
                    {
                        let v_bat = prop_f64(&c.props, "voltage", 3.7).clamp(1.2, 24.0);
                        sources.push(VoltageSource {
                            pos,
                            neg,
                            v: v_bat,
                            r_series: 0.25,
                        });
                    }
                }
                "SOLAR_PANEL" => {
                    if let (Some(pos), Some(neg)) = (node_of(&c.uid, "pos"), node_of(&c.uid, "neg"))
                    {
                        let v_sol = prop_f64(&c.props, "voltage", 5.0).clamp(0.0, 6.0);
                        sources.push(VoltageSource {
                            pos,
                            neg,
                            v: v_sol,
                            r_series: 2.0,
                        });
                    }
                }
                "JOYSTICK" => {
                    if let (Some(vcc), Some(gnd), Some(vrx), Some(vry)) = (
                        node_of(&c.uid, "vcc"),
                        node_of(&c.uid, "gnd"),
                        node_of(&c.uid, "vrx"),
                        node_of(&c.uid, "vry"),
                    ) {
                        let jx = (prop_f64(&c.props, "joyX", 50.0) / 100.0).clamp(0.0, 1.0);
                        let jy = (prop_f64(&c.props, "joyY", 50.0) / 100.0).clamp(0.0, 1.0);
                        edges.push(LinearEdge { a: vcc, b: vrx, g: 1.0 / ((1.0 - jx) * 10_000.0 + 10.0) });
                        edges.push(LinearEdge { a: vrx, b: gnd, g: 1.0 / (jx * 10_000.0 + 10.0) });
                        edges.push(LinearEdge { a: vcc, b: vry, g: 1.0 / ((1.0 - jy) * 10_000.0 + 10.0) });
                        edges.push(LinearEdge { a: vry, b: gnd, g: 1.0 / (jy * 10_000.0 + 10.0) });
                    }
                }
                "CONVEYOR" => {
                    if let Some(ir) = node_of(&c.uid, "ir_out") {
                        let box_det = c.props.get("boxDetected").and_then(|v| v.as_bool()).unwrap_or(false);
                        sources.push(VoltageSource {
                            pos: ir,
                            neg: 0,
                            v: if box_det { 0.0 } else { 5.0 },
                            r_series: 100.0,
                        });
                    }
                }
                "WATER_TANK" => {
                    if let Some(lp) = node_of(&c.uid, "lvl") {
                        let prev_lvl = mcu
                            .water_tank_links
                            .iter()
                            .find(|w| w.uid == c.uid)
                            .map(|w| w.level_pct as f64)
                            .unwrap_or_else(|| prop_f64(&c.props, "level", 45.0));
                        sources.push(VoltageSource {
                            pos: lp,
                            neg: 0,
                            v: (prev_lvl.clamp(0.0, 100.0) / 100.0) * 5.0,
                            r_series: 100.0,
                        });
                    }
                }
                "TRANSISTOR_NPN" => {
                    if let (Some(b), Some(e)) = (node_of(&c.uid, "b"), node_of(&c.uid, "e")) {
                        // Impedansi basis-emitor agar tegangan basis tidak mengambang
                        edges.push(LinearEdge { a: b, b: e, g: 1.0 / 25_000.0 });
                    }
                }
                "DIODE" => {
                    if let (Some(a), Some(k)) = (node_of(&c.uid, "a"), node_of(&c.uid, "k")) {
                        diodes.push(DiodeElem {
                            uid: c.uid.clone(),
                            kind: DiodeKind::Plain,
                            anode: a,
                            cathode: k,
                            vf: 0.7,
                            r_on: 10.0,
                            conducting: false,
                        });
                    }
                }
                "LED" => {
                    if let (Some(a), Some(k)) = (node_of(&c.uid, "A"), node_of(&c.uid, "K")) {
                        let color = c
                            .props
                            .get("color")
                            .and_then(|v| v.as_str())
                            .unwrap_or("#ef4444");
                        let vf = led_vf(color);
                        diodes.push(DiodeElem {
                            uid: c.uid.clone(),
                            kind: DiodeKind::Led,
                            anode: a,
                            cathode: k,
                            vf,
                            r_on: 15.0,
                            conducting: false,
                        });
                    }
                }
                "RGB_LED" => {
                    if let Some(k) = node_of(&c.uid, "gnd") {
                        for (pin, kind, vf) in [
                            ("r", DiodeKind::RgbR, 1.85),
                            ("g", DiodeKind::RgbG, 2.2),
                            ("b", DiodeKind::RgbB, 2.8),
                        ] {
                            if let Some(a) = node_of(&c.uid, pin) {
                                diodes.push(DiodeElem {
                                    uid: c.uid.clone(),
                                    kind,
                                    anode: a,
                                    cathode: k,
                                    vf,
                                    r_on: 15.0,
                                    conducting: false,
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // 3. Iterasi piecewise-linear untuk komponen non-linear (LED / Dioda / NPN / LM2596 / L298N)
        let mut voltages = solve_linear_system(num_nodes, &edges, &sources, &diodes);
        let mut result = SolveResult::default();
        let has_active_stage = self.components.iter().any(|c| {
            matches!(c.type_id.as_str(), "TRANSISTOR_NPN" | "LM2596" | "L298N")
        });
        if has_active_stage {
            let mut active_changed = false;
            for c in &self.components {
                match c.type_id.as_str() {
                    "TRANSISTOR_NPN" => {
                        if let (Some(b), Some(cc), Some(e)) = (
                            node_of(&c.uid, "b"),
                            node_of(&c.uid, "c"),
                            node_of(&c.uid, "e"),
                        ) {
                            let vbe = voltages[b] - voltages[e];
                            if vbe >= 0.65 {
                                edges.push(LinearEdge { a: cc, b: e, g: 1.0 / 5.0 });
                                active_changed = true;
                            }
                        }
                    }
                    "LM2596" => {
                        if let (Some(ip), Some(ineg), Some(op), Some(oneg)) = (
                            node_of(&c.uid, "in_pos"),
                            node_of(&c.uid, "in_neg"),
                            node_of(&c.uid, "out_pos"),
                            node_of(&c.uid, "out_neg"),
                        ) {
                            let v_in = voltages[ip] - voltages[ineg];
                            let v_target = prop_f64(&c.props, "vout", 5.0).clamp(1.25, 12.0);
                            if v_in >= 1.5 {
                                let v_out = v_in.min(v_target);
                                sources.push(VoltageSource {
                                    pos: op,
                                    neg: oneg,
                                    v: v_out,
                                    r_series: 0.3,
                                });
                                active_changed = true;
                            }
                        }
                    }
                    "L298N" => {
                        if let (Some(v12), Some(gnd)) = (node_of(&c.uid, "v12"), node_of(&c.uid, "gnd")) {
                            let v_sup = (voltages[v12] - voltages[gnd]).max(0.0);
                            if v_sup >= 3.0 {
                                if let Some(v5) = node_of(&c.uid, "v5") {
                                    if v_sup >= 6.0 {
                                        sources.push(VoltageSource {
                                            pos: v5,
                                            neg: gnd,
                                            v: 5.0,
                                            r_series: 0.5,
                                        });
                                    }
                                }
                                let duty = |pin: &str| -> f64 {
                                    node_of(&c.uid, pin)
                                        .map(|n| ((voltages[n] - voltages[gnd]) / 5.0).clamp(0.0, 1.0))
                                        .unwrap_or(1.0)
                                };
                                let hi = |pin: &str| -> bool {
                                    node_of(&c.uid, pin)
                                        .map(|n| (voltages[n] - voltages[gnd]) >= 2.0)
                                        .unwrap_or(false)
                                };
                                let ena = duty("ena");
                                let in1 = hi("in1");
                                let in2 = hi("in2");
                                let ch_a = if in1 != in2 {
                                    (if in1 { 1.0 } else { -1.0 }) * ena
                                } else {
                                    0.0
                                };
                                if let Some(o1) = node_of(&c.uid, "out1") {
                                    sources.push(VoltageSource {
                                        pos: o1,
                                        neg: gnd,
                                        v: if in1 && ena > 0.05 { v_sup * ena } else { 0.0 },
                                        r_series: 1.5,
                                    });
                                }
                                if let Some(o2) = node_of(&c.uid, "out2") {
                                    sources.push(VoltageSource {
                                        pos: o2,
                                        neg: gnd,
                                        v: if in2 && ena > 0.05 { v_sup * ena } else { 0.0 },
                                        r_series: 1.5,
                                    });
                                }
                                let enb = duty("enb");
                                let in3 = hi("in3");
                                let in4 = hi("in4");
                                let ch_b = if in3 != in4 {
                                    (if in3 { 1.0 } else { -1.0 }) * enb
                                } else {
                                    0.0
                                };
                                if let Some(o3) = node_of(&c.uid, "out3") {
                                    sources.push(VoltageSource {
                                        pos: o3,
                                        neg: gnd,
                                        v: if in3 && enb > 0.05 { v_sup * enb } else { 0.0 },
                                        r_series: 1.5,
                                    });
                                }
                                if let Some(o4) = node_of(&c.uid, "out4") {
                                    sources.push(VoltageSource {
                                        pos: o4,
                                        neg: gnd,
                                        v: if in4 && enb > 0.05 { v_sup * enb } else { 0.0 },
                                        r_series: 1.5,
                                    });
                                }
                                result.l298n_states.insert(c.uid.clone(), [ch_a as f32, ch_b as f32]);
                                active_changed = true;
                            } else {
                                result.l298n_states.insert(c.uid.clone(), [0.0, 0.0]);
                            }
                        }
                    }
                    _ => {}
                }
            }
            if active_changed {
                voltages = solve_linear_system(num_nodes, &edges, &sources, &diodes);
            }
        }

        for _iter in 0..6 {
            let mut changed = false;
            for d in &mut diodes {
                let vd = voltages[d.anode] - voltages[d.cathode];
                let should_conduct = vd > d.vf;
                if should_conduct != d.conducting {
                    d.conducting = should_conduct;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            voltages = solve_linear_system(num_nodes, &edges, &sources, &diodes);
        }

        // 4. Kumpulkan hasil ke UI + umpan balik tegangan ke MCU
        for (id, (uid, pin)) in endpoints.iter().enumerate() {
            let v = voltages[endpoint_node[id]] as f32;
            result.pin_voltages.insert(format!("{uid}:{pin}"), v);
        }

        for &(pin_num, node) in &mcu_pin_nodes {
            mcu.set_external_pin_voltage(pin_num, voltages[node] as f32);
        }
        mcu.refresh_input_pins();

        for d in &diodes {
            let vd = voltages[d.anode] - voltages[d.cathode];
            let current_ma = if d.conducting && vd > d.vf {
                ((vd - d.vf) / d.r_on) * 1000.0
            } else {
                0.0
            };
            let brightness = (current_ma / 15.0).clamp(0.0, 1.0) as f32;
            let entry = result.led_states.entry(d.uid.clone()).or_default();
            match d.kind {
                DiodeKind::Led => {
                    entry.brightness = brightness;
                    entry.current_ma = current_ma as f32;
                    if current_ma > 35.0 {
                        result.warnings.push(format!(
                            "Arus LED {} tinggi ({:.0} mA): tambahkan resistor 220 Ω agar aman.",
                            d.uid, current_ma
                        ));
                    }
                }
                DiodeKind::RgbR => {
                    entry.r = Some(brightness);
                    entry.current_ma += current_ma as f32;
                }
                DiodeKind::RgbG => {
                    entry.g = Some(brightness);
                    entry.current_ma += current_ma as f32;
                }
                DiodeKind::RgbB => {
                    entry.b = Some(brightness);
                    entry.current_ma += current_ma as f32;
                }
                DiodeKind::TlR => {
                    let tl = result.traffic_lights.entry(d.uid.clone()).or_insert([0.0; 3]);
                    tl[0] = brightness;
                }
                DiodeKind::TlY => {
                    let tl = result.traffic_lights.entry(d.uid.clone()).or_insert([0.0; 3]);
                    tl[1] = brightness;
                }
                DiodeKind::TlG => {
                    let tl = result.traffic_lights.entry(d.uid.clone()).or_insert([0.0; 3]);
                    tl[2] = brightness;
                }
                DiodeKind::Plain => {}
            }
        }

        // Bangun daftar link HC-SR04 (trig/echo -> pin MCU) dan Servo (sig -> pin MCU)
        let mut node_to_mcu_pin: HashMap<usize, usize> = HashMap::new();
        for &(pin_num, node) in &mcu_pin_nodes {
            node_to_mcu_pin.entry(node).or_insert(pin_num);
        }

        // Petakan node SDA/SCL perangkat I2C terhadap pin TWI/I2C MCU (Uno/Nano: 18/19, Mega: 20/21)
        let (expected_sda, expected_scl) = match mcu.kind {
            McuKind::Atmega328p => (18usize, 19usize),
            McuKind::Atmega2560 => (20usize, 21usize),
        };
        let mut sda_nodes: Vec<usize> = Vec::new();
        let mut scl_nodes: Vec<usize> = Vec::new();
        for &(pin_num, node) in &mcu_pin_nodes {
            if pin_num == expected_sda {
                sda_nodes.push(node);
            } else if pin_num == expected_scl {
                scl_nodes.push(node);
            }
        }
        let is_i2c_wired = |uid: &str| -> bool {
            match (node_of(uid, "sda"), node_of(uid, "scl")) {
                (Some(sn), Some(cn)) => sda_nodes.contains(&sn) && scl_nodes.contains(&cn),
                _ => false,
            }
        };

        let mut new_hcsr_links: Vec<Hcsr04Link> = Vec::new();
        let mut new_dht11_links: Vec<Dht11Link> = Vec::new();
        let mut new_tm1637_links: Vec<Tm1637Link> = Vec::new();
        let mut new_neopixel_links: Vec<NeoPixelLink> = Vec::new();
        let mut new_led_matrix_links: Vec<Max7219Link> = Vec::new();
        let mut new_rfid_links: Vec<Mfrc522Link> = Vec::new();
        let mut new_stepper_links: Vec<StepperLink> = Vec::new();
        let mut new_encoder_links: Vec<EncoderLink> = Vec::new();
        let mut new_water_tank_links: Vec<WaterTankLink> = Vec::new();
        let mut new_ds18b20_links: Vec<Ds18b20Link> = Vec::new();
        let mut new_tcs3200_links: Vec<Tcs3200Link> = Vec::new();
        let mut new_gps_links: Vec<GpsNeo6mLink> = Vec::new();
        let mut new_tft_links: Vec<St7735Link> = Vec::new();
        let mut new_sd_links: Vec<SdCardLink> = Vec::new();
        let mut has_lcd1602 = false;
        let mut has_lcd2004 = false;
        let mut has_oled_ssd1306 = false;
        let mut has_ds3231 = false;
        let mut has_mpu6050 = false;
        let mut has_bme280 = false;
        let mut has_bh1750 = false;
        let mut has_ina219 = false;
        for c in &self.components {
            match c.type_id.as_str() {
                "LCD1602" => {
                    if is_i2c_wired(&c.uid) {
                        has_lcd1602 = true;
                    }
                }
                "LCD2004" => {
                    if is_i2c_wired(&c.uid) {
                        has_lcd2004 = true;
                    }
                }
                "BME280" => {
                    mcu.bme280.temp_c = prop_f64(&c.props, "temperature", 26.5).clamp(-40.0, 85.0) as f32;
                    mcu.bme280.humidity_pct = prop_f64(&c.props, "humidity", 58.0).clamp(0.0, 100.0) as f32;
                    mcu.bme280.pressure_hpa = prop_f64(&c.props, "pressure", 1013.25).clamp(300.0, 1100.0) as f32;
                    if is_i2c_wired(&c.uid) {
                        has_bme280 = true;
                    }
                }
                "BH1750" => {
                    mcu.bh1750.lux = prop_f64(&c.props, "lux", 320.0).clamp(0.0, 54_612.0) as f32;
                    if is_i2c_wired(&c.uid) {
                        has_bh1750 = true;
                    }
                }
                "INA219" => {
                    let mut v_bus = prop_f64(&c.props, "voltage", 5.0).clamp(0.0, 26.0) as f32;
                    if let (Some(vp), Some(vn)) = (node_of(&c.uid, "vin_pos"), node_of(&c.uid, "vin_neg")) {
                        let dv = (voltages[vp] - voltages[vn]).abs() as f32;
                        if dv > 0.05 {
                            v_bus = dv.clamp(0.0, 26.0);
                        }
                    }
                    mcu.ina219.bus_v = v_bus;
                    mcu.ina219.current_ma = prop_f64(&c.props, "current", 250.0).clamp(-3200.0, 3200.0) as f32;
                    if is_i2c_wired(&c.uid, ) {
                        has_ina219 = true;
                    }
                }
                "DHT22" => {
                    if let Some(dn) = node_of(&c.uid, "data") {
                        if let Some(&data_pin) = node_to_mcu_pin.get(&dn) {
                            let temp = prop_f64(&c.props, "temperature", 26.5).clamp(-40.0, 80.0) as f32;
                            let hum = prop_f64(&c.props, "humidity", 55.0).clamp(0.0, 100.0) as f32;
                            if let Some(mut prev) = mcu
                                .dht11_links
                                .iter()
                                .find(|d| d.uid == c.uid && d.data_pin == data_pin)
                                .cloned()
                            {
                                prev.temp_c = temp;
                                prev.humidity = hum;
                                prev.is_dht22 = true;
                                new_dht11_links.push(prev);
                            } else {
                                new_dht11_links.push(Dht11Link {
                                    uid: c.uid.clone(),
                                    data_pin,
                                    is_dht22: true,
                                    temp_c: temp,
                                    humidity: hum,
                                    host_low_start: 0,
                                    was_out_low: false,
                                    tx_start_cyc: 0,
                                    tx_edges: Vec::new(),
                                    tx_idx: 0,
                                });
                            }
                        }
                    }
                }
                "DS18B20" => {
                    if let Some(dn) = node_of(&c.uid, "data") {
                        if let Some(&data_pin) = node_to_mcu_pin.get(&dn) {
                            let temp = prop_f64(&c.props, "temperature", 26.5).clamp(-55.0, 125.0) as f32;
                            let mut link = mcu
                                .ds18b20_links
                                .iter()
                                .find(|d| d.uid == c.uid && d.data_pin == data_pin)
                                .cloned()
                                .unwrap_or_else(|| Ds18b20Link::new(c.uid.clone(), data_pin, temp));
                            link.temp_c = temp;
                            new_ds18b20_links.push(link);
                        }
                    }
                }
                "TCS3200" => {
                    let pin_of = |name: &str| node_of(&c.uid, name).and_then(|n| node_to_mcu_pin.get(&n).copied());
                    let rail_high = |name: &str| {
                        node_of(&c.uid, name)
                            .map(|n| voltages[n] >= 2.0)
                            .unwrap_or(false)
                    };
                    let r = prop_f64(&c.props, "red", 180.0).clamp(0.0, 255.0) as u8;
                    let g = prop_f64(&c.props, "green", 120.0).clamp(0.0, 255.0) as u8;
                    let b = prop_f64(&c.props, "blue", 90.0).clamp(0.0, 255.0) as u8;
                    let mut link = mcu
                        .tcs3200_links
                        .iter()
                        .find(|t| t.uid == c.uid)
                        .cloned()
                        .unwrap_or(Tcs3200Link {
                            uid: c.uid.clone(),
                            s0_pin: pin_of("s0"),
                            s1_pin: pin_of("s1"),
                            s2_pin: pin_of("s2"),
                            s3_pin: pin_of("s3"),
                            oe_pin: pin_of("oe"),
                            out_pin: pin_of("out"),
                            s0_rail_high: rail_high("s0"),
                            s1_rail_high: rail_high("s1"),
                            s2_rail_high: rail_high("s2"),
                            s3_rail_high: rail_high("s3"),
                            oe_rail_high: rail_high("oe"),
                            r,
                            g,
                            b,
                            out_high: false,
                            next_toggle_cyc: 0,
                        });
                    link.s0_pin = pin_of("s0");
                    link.s1_pin = pin_of("s1");
                    link.s2_pin = pin_of("s2");
                    link.s3_pin = pin_of("s3");
                    link.oe_pin = pin_of("oe");
                    link.out_pin = pin_of("out");
                    link.s0_rail_high = rail_high("s0");
                    link.s1_rail_high = rail_high("s1");
                    link.s2_rail_high = rail_high("s2");
                    link.s3_rail_high = rail_high("s3");
                    link.oe_rail_high = rail_high("oe");
                    link.r = r;
                    link.g = g;
                    link.b = b;
                    new_tcs3200_links.push(link);
                }
                "GPS_NEO6M" => {
                    let lat = prop_f64(&c.props, "lat", -6.2088).clamp(-90.0, 90.0) as f32;
                    let lon = prop_f64(&c.props, "lon", 106.8456).clamp(-180.0, 180.0) as f32;
                    let sats = prop_f64(&c.props, "sats", 7.0).clamp(0.0, 12.0) as u8;
                    let uart_wired = node_of(&c.uid, "tx")
                        .and_then(|n| node_to_mcu_pin.get(&n).copied())
                        .map(|p| p == 0)
                        .unwrap_or(false);
                    let mut link = mcu
                        .gps_links
                        .iter()
                        .find(|g| g.uid == c.uid)
                        .cloned()
                        .unwrap_or(GpsNeo6mLink {
                            uid: c.uid.clone(),
                            lat,
                            lon,
                            sats,
                            uart_wired,
                            last_emit_cyc: 0,
                            last_nmea: String::new(),
                        });
                    link.lat = lat;
                    link.lon = lon;
                    link.sats = sats;
                    link.uart_wired = uart_wired;
                    new_gps_links.push(link);
                }
                "TFT_ST7735" => {
                    if let (Some(cs_n), Some(dc_n)) = (node_of(&c.uid, "cs"), node_of(&c.uid, "dc")) {
                        if let (Some(&cs_pin), Some(&dc_pin)) = (node_to_mcu_pin.get(&cs_n), node_to_mcu_pin.get(&dc_n)) {
                            let rst_pin = node_of(&c.uid, "res").and_then(|n| node_to_mcu_pin.get(&n).copied());
                            let mut link = mcu
                                .tft_links
                                .iter()
                                .find(|t| t.uid == c.uid && t.cs_pin == cs_pin && t.dc_pin == dc_pin)
                                .cloned()
                                .unwrap_or(St7735Link {
                                    uid: c.uid.clone(),
                                    cs_pin,
                                    dc_pin,
                                    rst_pin,
                                    decoder: crate::peripherals::St7735Decoder::default(),
                                });
                            link.rst_pin = rst_pin;
                            new_tft_links.push(link);
                        }
                    }
                }
                "MICROSD_MODULE" => {
                    if let Some(cs_n) = node_of(&c.uid, "cs") {
                        if let Some(&cs_pin) = node_to_mcu_pin.get(&cs_n) {
                            let inserted = c.props.get("cardInserted").and_then(|v| v.as_bool()).unwrap_or(true);
                            let mut link = mcu
                                .sd_links
                                .iter()
                                .find(|s| s.uid == c.uid && s.cs_pin == cs_pin)
                                .cloned()
                                .unwrap_or(SdCardLink {
                                    uid: c.uid.clone(),
                                    cs_pin,
                                    state: crate::peripherals::SdCardState::default(),
                                });
                            link.state.inserted = inserted;
                            new_sd_links.push(link);
                        }
                    }
                }
                "OLED_SSD1306" => {
                    if is_i2c_wired(&c.uid) {
                        has_oled_ssd1306 = true;
                    }
                }
                "RTC_DS3231" => {
                    if is_i2c_wired(&c.uid) {
                        has_ds3231 = true;
                    }
                }
                "MPU6050" => {
                    mcu.mpu6050.pitch_deg = prop_f64(&c.props, "pitch", 0.0).clamp(-90.0, 90.0) as f32;
                    mcu.mpu6050.roll_deg = prop_f64(&c.props, "roll", 0.0).clamp(-90.0, 90.0) as f32;
                    if is_i2c_wired(&c.uid) {
                        has_mpu6050 = true;
                    }
                }
                "DHT11" => {
                    if let Some(dn) = node_of(&c.uid, "data") {
                        if let Some(&data_pin) = node_to_mcu_pin.get(&dn) {
                            let temp = prop_f64(&c.props, "temperature", 27.0).clamp(0.0, 50.0) as f32;
                            let hum = prop_f64(&c.props, "humidity", 60.0).clamp(20.0, 90.0) as f32;
                            if let Some(mut prev) = mcu
                                .dht11_links
                                .iter()
                                .find(|d| d.uid == c.uid && d.data_pin == data_pin)
                                .cloned()
                            {
                                prev.temp_c = temp;
                                prev.humidity = hum;
                                new_dht11_links.push(prev);
                            } else {
                                new_dht11_links.push(Dht11Link {
                                    uid: c.uid.clone(),
                                    data_pin,
                                    is_dht22: false,
                                    temp_c: temp,
                                    humidity: hum,
                                    host_low_start: 0,
                                    was_out_low: false,
                                    tx_start_cyc: 0,
                                    tx_edges: Vec::new(),
                                    tx_idx: 0,
                                });
                            }
                        }
                    }
                }
                "TM1637" => {
                    if let (Some(cn), Some(dn)) = (node_of(&c.uid, "clk"), node_of(&c.uid, "dio")) {
                        if let (Some(&clk_pin), Some(&dio_pin)) =
                            (node_to_mcu_pin.get(&cn), node_to_mcu_pin.get(&dn))
                        {
                            if let Some(prev) = mcu
                                .tm1637_links
                                .iter()
                                .find(|t| t.uid == c.uid && t.clk_pin == clk_pin && t.dio_pin == dio_pin)
                                .cloned()
                            {
                                new_tm1637_links.push(prev);
                            } else {
                                new_tm1637_links.push(Tm1637Link::new(c.uid.clone(), clk_pin, dio_pin));
                            }
                        }
                    }
                }
                "NEOPIXEL_STRIP" => {
                    if let Some(dn) = node_of(&c.uid, "din") {
                        if let Some(&din_pin) = node_to_mcu_pin.get(&dn) {
                            if let Some(prev) = mcu
                                .neopixel_links
                                .iter()
                                .find(|n| n.uid == c.uid && n.din_pin == din_pin)
                                .cloned()
                            {
                                new_neopixel_links.push(prev);
                            } else {
                                new_neopixel_links.push(NeoPixelLink::new(c.uid.clone(), din_pin));
                            }
                        }
                    }
                }
                "BUZZER" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "sig"), node_of(&c.uid, "gnd")) {
                        let active = (voltages[a] - voltages[b]).abs() > 1.5;
                        result.buzzer_active.insert(c.uid.clone(), active);
                    }
                }
                "DCMOTOR" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "p1"), node_of(&c.uid, "p2")) {
                        let v_diff = voltages[a] - voltages[b];
                        let speed = (v_diff / 5.0).clamp(-1.0, 1.0) as f32;
                        result.motor_speeds.insert(c.uid.clone(), speed);
                    }
                }
                "RELAY" => {
                    if let (Some(a), Some(b)) = (node_of(&c.uid, "in"), node_of(&c.uid, "gnd")) {
                        let active = (voltages[a] - voltages[b]).abs() > 2.2;
                        result.relay_states.insert(c.uid.clone(), active);
                    }
                }
                "RELAY_4CH" => {
                    let active_low = c.props.get("activeLow").and_then(|v| v.as_bool()).unwrap_or(false);
                    let mut ch = [false; 4];
                    if let Some(g) = node_of(&c.uid, "gnd") {
                        for (idx, pin) in ["in1", "in2", "in3", "in4"].iter().enumerate() {
                            if let Some(a) = node_of(&c.uid, pin) {
                                let dv = (voltages[a] - voltages[g]).abs();
                                ch[idx] = if active_low { dv < 1.2 } else { dv > 2.2 };
                            }
                        }
                    }
                    result.relay4_states.insert(c.uid.clone(), ch);
                }
                "MULTIMETER" => {
                    if let (Some(p), Some(n)) = (node_of(&c.uid, "pos"), node_of(&c.uid, "neg")) {
                        result
                            .multimeter_volts
                            .insert(c.uid.clone(), (voltages[p] - voltages[n]) as f32);
                    }
                }
                "SERVO" | "BARRIER_GATE" => {
                    if let Some(n) = node_of(&c.uid, "sig") {
                        if let Some(&pin_num) = node_to_mcu_pin.get(&n) {
                            result.servo_pins.insert(c.uid.clone(), pin_num);
                        }
                    }
                }
                "HCSR04" => {
                    if let (Some(tn), Some(en)) = (node_of(&c.uid, "trig"), node_of(&c.uid, "echo"))
                    {
                        if let (Some(&trig_pin), Some(&echo_pin)) =
                            (node_to_mcu_pin.get(&tn), node_to_mcu_pin.get(&en))
                        {
                            let dist = prop_f64(&c.props, "distance", 42.0).clamp(2.0, 400.0);
                            // Pertahankan state pulsa echo yang sedang berjalan
                            let prev = mcu
                                .hcsr04_links
                                .iter()
                                .find(|h| h.trig_pin == trig_pin && h.echo_pin == echo_pin);
                            new_hcsr_links.push(Hcsr04Link {
                                trig_pin,
                                echo_pin,
                                distance_cm: dist,
                                echo_start_cyc: prev.map(|p| p.echo_start_cyc).unwrap_or(0),
                                echo_end_cyc: prev.map(|p| p.echo_end_cyc).unwrap_or(0),
                            });
                        }
                    }
                }
                "LM2596" => {
                    if let (Some(op), Some(oneg)) = (node_of(&c.uid, "out_pos"), node_of(&c.uid, "out_neg")) {
                        result.lm2596_volts.insert(c.uid.clone(), (voltages[op] - voltages[oneg]).max(0.0) as f32);
                    }
                }
                "LED_MATRIX" => {
                    if let (Some(dn), Some(cn), Some(sn)) = (
                        node_of(&c.uid, "din"),
                        node_of(&c.uid, "clk"),
                        node_of(&c.uid, "cs"),
                    ) {
                        if let (Some(&din_pin), Some(&clk_pin), Some(&cs_pin)) = (
                            node_to_mcu_pin.get(&dn),
                            node_to_mcu_pin.get(&cn),
                            node_to_mcu_pin.get(&sn),
                        ) {
                            if let Some(prev) = mcu
                                .led_matrix_links
                                .iter()
                                .find(|m| m.uid == c.uid && m.din_pin == din_pin && m.clk_pin == clk_pin && m.cs_pin == cs_pin)
                                .cloned()
                            {
                                new_led_matrix_links.push(prev);
                            } else {
                                new_led_matrix_links.push(Max7219Link::new(c.uid.clone(), din_pin, clk_pin, cs_pin));
                            }
                        }
                    }
                }
                "RFID_RC522" => {
                    if let Some(sn) = node_of(&c.uid, "sda") {
                        if let Some(&cs_pin) = node_to_mcu_pin.get(&sn) {
                            let rst_pin = node_of(&c.uid, "rst").and_then(|rn| node_to_mcu_pin.get(&rn).copied());
                            let card_present = c.props.get("cardPresent").and_then(|v| v.as_bool()).unwrap_or(false);
                            let uid_hex = c.props.get("cardUid").and_then(|v| v.as_str()).unwrap_or("DE AD BE EF");
                            let mut link = mcu
                                .rfid_links
                                .iter()
                                .find(|r| r.uid == c.uid && r.cs_pin == cs_pin)
                                .cloned()
                                .unwrap_or_else(|| Mfrc522Link::new(c.uid.clone(), cs_pin, rst_pin));
                            link.rst_pin = rst_pin;
                            link.state.card_present = card_present;
                            link.state.set_uid_hex(uid_hex);
                            new_rfid_links.push(link);
                        }
                    }
                }
                "STEPPER_28BYJ" => {
                    let pins_opt = [
                        node_of(&c.uid, "in1").and_then(|n| node_to_mcu_pin.get(&n).copied()),
                        node_of(&c.uid, "in2").and_then(|n| node_to_mcu_pin.get(&n).copied()),
                        node_of(&c.uid, "in3").and_then(|n| node_to_mcu_pin.get(&n).copied()),
                        node_of(&c.uid, "in4").and_then(|n| node_to_mcu_pin.get(&n).copied()),
                    ];
                    if let [Some(p1), Some(p2), Some(p3), Some(p4)] = pins_opt {
                        let pins = [p1, p2, p3, p4];
                        if let Some(prev) = mcu
                            .stepper_links
                            .iter()
                            .find(|s| s.uid == c.uid && s.pins == pins)
                            .cloned()
                        {
                            new_stepper_links.push(prev);
                        } else {
                            new_stepper_links.push(StepperLink::new(c.uid.clone(), pins));
                        }
                    }
                }
                "ROTARY_ENCODER" => {
                    if let (Some(cn), Some(dn)) = (node_of(&c.uid, "clk"), node_of(&c.uid, "dt")) {
                        if let (Some(&clk_pin), Some(&dt_pin)) = (
                            node_to_mcu_pin.get(&cn),
                            node_to_mcu_pin.get(&dn),
                        ) {
                            let cur_step = prop_f64(&c.props, "encStep", 0.0).round() as i32;
                            let mut link = mcu
                                .encoder_links
                                .iter()
                                .find(|e| e.uid == c.uid && e.clk_pin == clk_pin && e.dt_pin == dt_pin)
                                .cloned()
                                .unwrap_or_else(|| EncoderLink::new(c.uid.clone(), clk_pin, dt_pin, cur_step));
                            let delta = cur_step.saturating_sub(link.last_prop_step);
                            if delta != 0 {
                                link.push_delta(delta);
                                link.last_prop_step = cur_step;
                            }
                            new_encoder_links.push(link);
                        }
                    }
                }
                "ROBOT_ARM" => {
                    let s1 = node_of(&c.uid, "s1").and_then(|n| node_to_mcu_pin.get(&n).copied());
                    let s2 = node_of(&c.uid, "s2").and_then(|n| node_to_mcu_pin.get(&n).copied());
                    let gp = node_of(&c.uid, "grip").and_then(|n| node_to_mcu_pin.get(&n).copied());
                    result.robot_arm_pins.insert(c.uid.clone(), [s1, s2, gp]);
                }
                "CONVEYOR" => {
                    let pwm = node_of(&c.uid, "pwm").map(|n| (voltages[n] / 5.0).clamp(0.0, 1.0)).unwrap_or(0.0);
                    let dir = node_of(&c.uid, "dir").map(|n| if voltages[n] >= 2.2 { -1.0 } else { 1.0 }).unwrap_or(1.0);
                    result.conveyor_states.insert(c.uid.clone(), (pwm * dir) as f32);
                }
                "WATER_TANK" => {
                    let pump_pin = node_of(&c.uid, "pump").and_then(|n| node_to_mcu_pin.get(&n).copied());
                    let lvl_pin = node_of(&c.uid, "lvl").and_then(|n| node_to_mcu_pin.get(&n).copied());
                    let prop_lvl = prop_f64(&c.props, "level", 45.0).clamp(0.0, 100.0) as f32;
                    let mut link = mcu
                        .water_tank_links
                        .iter()
                        .find(|w| w.uid == c.uid)
                        .cloned()
                        .unwrap_or(WaterTankLink {
                            uid: c.uid.clone(),
                            pump_pin,
                            lvl_pin,
                            level_pct: prop_lvl,
                            last_prop_level: prop_lvl,
                            pump_on: false,
                            last_cyc: mcu.cycles,
                        });
                    link.pump_pin = pump_pin;
                    link.lvl_pin = lvl_pin;
                    if (prop_lvl - link.last_prop_level).abs() > 0.1 {
                        link.level_pct = prop_lvl;
                        link.last_prop_level = prop_lvl;
                    }
                    new_water_tank_links.push(link);
                }
                _ => {}
            }
        }
        mcu.hcsr04_links = new_hcsr_links;
        mcu.dht11_links = new_dht11_links;
        mcu.tm1637_links = new_tm1637_links;
        mcu.neopixel_links = new_neopixel_links;
        mcu.led_matrix_links = new_led_matrix_links;
        mcu.rfid_links = new_rfid_links;
        mcu.stepper_links = new_stepper_links;
        mcu.encoder_links = new_encoder_links;
        mcu.water_tank_links = new_water_tank_links;
        mcu.ds18b20_links = new_ds18b20_links;
        mcu.tcs3200_links = new_tcs3200_links;
        mcu.gps_links = new_gps_links;
        mcu.tft_links = new_tft_links;
        mcu.sd_links = new_sd_links;
        mcu.has_lcd1602 = has_lcd1602;
        mcu.has_lcd2004 = has_lcd2004;
        mcu.has_oled_ssd1306 = has_oled_ssd1306;
        mcu.has_ds3231 = has_ds3231;
        mcu.has_mpu6050 = has_mpu6050;
        mcu.has_bme280 = has_bme280;
        mcu.has_bh1750 = has_bh1750;
        mcu.has_ina219 = has_ina219;

        // Deteksi korsleting langsung 5V ke GND (node 0)
        for &n5 in &power_5v_nodes {
            if n5 == 0 || voltages[n5] < 2.0 {
                result
                    .warnings
                    .push("Peringatan korsleting: jalur 5V terhubung langsung ke GND!".to_string());
                break;
            }
        }

        result
    }
}

fn solve_linear_system(
    num_nodes: usize,
    edges: &[LinearEdge],
    sources: &[VoltageSource],
    diodes: &[DiodeElem],
) -> Vec<f64> {
    if num_nodes <= 1 {
        return vec![0.0; num_nodes];
    }
    let n = num_nodes - 1; // node 0 adalah GND (0V)
    let mut a = vec![vec![0.0f64; n]; n];
    let mut b = vec![0.0f64; n];

    // Gmin kecil menjamin matriks tidak pernah singular pada pin mengambang
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = 1e-9;
    }

    let mut stamp_conductance = |u: usize, v: usize, g: f64| {
        if u == v || g <= 0.0 {
            return;
        }
        if u > 0 {
            a[u - 1][u - 1] += g;
        }
        if v > 0 {
            a[v - 1][v - 1] += g;
        }
        if u > 0 && v > 0 {
            a[u - 1][v - 1] -= g;
            a[v - 1][u - 1] -= g;
        }
    };

    for e in edges {
        stamp_conductance(e.a, e.b, e.g);
    }

    // Sumber tegangan dengan resistansi seri -> konversi Norton (G = 1/R, I = V/R)
    for s in sources {
        if s.pos == s.neg {
            continue;
        }
        let g = 1.0 / s.r_series.max(0.05);
        stamp_conductance(s.pos, s.neg, g);
        let i_src = s.v * g;
        if s.pos > 0 {
            b[s.pos - 1] += i_src;
        }
        if s.neg > 0 {
            b[s.neg - 1] -= i_src;
        }
    }

    // Dioda / LED model piecewise-linear
    for d in diodes {
        if d.anode == d.cathode {
            continue;
        }
        if d.conducting {
            let g = 1.0 / d.r_on;
            stamp_conductance(d.anode, d.cathode, g);
            // Model V_on = V_f + I*R_on -> arus Norton I_eq = Vf * G masuk ke anoda di RHS
            let i_eq = d.vf * g;
            if d.anode > 0 {
                b[d.anode - 1] += i_eq;
            }
            if d.cathode > 0 {
                b[d.cathode - 1] -= i_eq;
            }
        } else {
            stamp_conductance(d.anode, d.cathode, 1e-7);
        }
    }

    // Eliminasi Gauss dengan partial pivoting
    for col in 0..n {
        let mut pivot = col;
        let mut max_val = a[col][col].abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            let val = row[col].abs();
            if val > max_val {
                max_val = val;
                pivot = r;
            }
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let diag = a[col][col];
        if diag.abs() < 1e-12 {
            continue;
        }
        for r in (col + 1)..n {
            let factor = a[r][col] / diag;
            if factor == 0.0 {
                continue;
            }
            a[r][col] = 0.0;
            for c in (col + 1)..n {
                a[r][c] -= factor * a[col][c];
            }
            b[r] -= factor * b[col];
        }
    }

    let mut x = vec![0.0f64; n];
    for r in (0..n).rev() {
        let mut sum = b[r];
        for c in (r + 1)..n {
            sum -= a[r][c] * x[c];
        }
        let diag = a[r][r];
        x[r] = if diag.abs() > 1e-12 { sum / diag } else { 0.0 };
    }

    let mut full = Vec::with_capacity(num_nodes);
    full.push(0.0);
    full.extend(x);
    full
}

fn led_vf(hex: &str) -> f64 {
    match hex.to_lowercase().as_str() {
        "#22c55e" => 2.2,
        "#eab308" => 2.0,
        "#3b82f6" | "#f8fafc" => 2.8,
        _ => 1.85,
    }
}

fn prop_f64(props: &HashMap<String, serde_json::Value>, key: &str, default: f64) -> f64 {
    let Some(v) = props.get(key) else {
        return default;
    };
    if let Some(n) = v.as_f64() {
        return n;
    }
    if let Some(s) = v.as_str() {
        if let Ok(parsed) = s.trim().parse::<f64>() {
            return parsed;
        }
    }
    default
}

fn breadboard_group(pin: &str) -> Option<String> {
    if pin.starts_with("tp+") {
        return Some("rail_tp+".to_string());
    }
    if pin.starts_with("tp-") {
        return Some("rail_tp-".to_string());
    }
    if pin.starts_with("bp+") {
        return Some("rail_bp+".to_string());
    }
    if pin.starts_with("bp-") {
        return Some("rail_bp-".to_string());
    }
    let last = pin.chars().last()?;
    let col = &pin[..pin.len() - last.len_utf8()];
    if col.chars().all(|ch| ch.is_ascii_digit()) {
        if ('a'..='e').contains(&last) {
            return Some(format!("top_{col}"));
        }
        if ('f'..='j').contains(&last) {
            return Some(format!("bot_{col}"));
        }
    }
    None
}

fn map_board_pin(board_type: &str, pin: &str) -> Option<McuRail> {
    match board_type {
        "UNO" => match pin {
            "H0_0" => Some(McuRail::Pin(7)),
            "H0_1" => Some(McuRail::Pin(6)),
            "H0_2" => Some(McuRail::Pin(5)),
            "H0_3" => Some(McuRail::Pin(4)),
            "H0_4" => Some(McuRail::Pin(3)),
            "H0_5" => Some(McuRail::Pin(2)),
            "H0_6" => Some(McuRail::Pin(1)),
            "H0_7" => Some(McuRail::Pin(0)),
            "H1_0" => Some(McuRail::Pin(19)),
            "H1_1" => Some(McuRail::Pin(18)),
            "H1_3" | "H2_5" | "H2_6" => Some(McuRail::Gnd),
            "H1_4" => Some(McuRail::Pin(13)),
            "H1_5" => Some(McuRail::Pin(12)),
            "H1_6" => Some(McuRail::Pin(11)),
            "H1_7" => Some(McuRail::Pin(10)),
            "H1_8" => Some(McuRail::Pin(9)),
            "H1_9" => Some(McuRail::Pin(8)),
            "H2_3" => Some(McuRail::V33),
            "H2_4" | "H2_7" | "H2_1" => Some(McuRail::V5),
            "H3_0" => Some(McuRail::Pin(19)),
            "H3_1" => Some(McuRail::Pin(18)),
            "H3_2" => Some(McuRail::Pin(17)),
            "H3_3" => Some(McuRail::Pin(16)),
            "H3_4" => Some(McuRail::Pin(15)),
            "H3_5" => Some(McuRail::Pin(14)),
            _ => None,
        },
        "NANO" => match pin {
            "RX0" => Some(McuRail::Pin(0)),
            "TX1" => Some(McuRail::Pin(1)),
            "D2" => Some(McuRail::Pin(2)),
            "D3" => Some(McuRail::Pin(3)),
            "D4" => Some(McuRail::Pin(4)),
            "D5" => Some(McuRail::Pin(5)),
            "D6" => Some(McuRail::Pin(6)),
            "D7" => Some(McuRail::Pin(7)),
            "D8" => Some(McuRail::Pin(8)),
            "D9" => Some(McuRail::Pin(9)),
            "D10" => Some(McuRail::Pin(10)),
            "D11" => Some(McuRail::Pin(11)),
            "D12" => Some(McuRail::Pin(12)),
            "D13" => Some(McuRail::Pin(13)),
            "A0" => Some(McuRail::Pin(14)),
            "A1" => Some(McuRail::Pin(15)),
            "A2" => Some(McuRail::Pin(16)),
            "A3" => Some(McuRail::Pin(17)),
            "A4" => Some(McuRail::Pin(18)),
            "A5" => Some(McuRail::Pin(19)),
            "A6" => Some(McuRail::Pin(20)),
            "A7" => Some(McuRail::Pin(21)),
            "GND_T" | "GND_B" => Some(McuRail::Gnd),
            "3V3" => Some(McuRail::V33),
            "5V" | "VIN" => Some(McuRail::V5),
            _ => None,
        },
        "MEGA" => match pin {
            "MH1_7" => Some(McuRail::Pin(0)),
            "MH1_6" => Some(McuRail::Pin(1)),
            "MH1_5" => Some(McuRail::Pin(2)),
            "MH1_4" => Some(McuRail::Pin(3)),
            "MH1_3" => Some(McuRail::Pin(4)),
            "MH1_2" => Some(McuRail::Pin(5)),
            "MH1_1" => Some(McuRail::Pin(6)),
            "MH1_0" => Some(McuRail::Pin(7)),
            "MH0_9" => Some(McuRail::Pin(8)),
            "MH0_8" => Some(McuRail::Pin(9)),
            "MH0_7" => Some(McuRail::Pin(10)),
            "MH0_6" => Some(McuRail::Pin(11)),
            "MH0_5" => Some(McuRail::Pin(12)),
            "MH0_4" => Some(McuRail::Pin(13)),
            "MH2_0" => Some(McuRail::Pin(14)),
            "MH2_1" => Some(McuRail::Pin(15)),
            "MH2_2" => Some(McuRail::Pin(16)),
            "MH2_3" => Some(McuRail::Pin(17)),
            "MH2_4" => Some(McuRail::Pin(18)),
            "MH2_5" => Some(McuRail::Pin(19)),
            "MH2_6" | "MH0_1" => Some(McuRail::Pin(20)),
            "MH2_7" | "MH0_0" => Some(McuRail::Pin(21)),
            "MH0_3" | "MH3_5" | "MH3_6" | "MR_GND_L" | "MR_GND_R" => Some(McuRail::Gnd),
            "MH3_3" => Some(McuRail::V33),
            "MH3_4" | "MH3_7" | "MR_5V_L" | "MR_5V_R" | "MH3_1" => Some(McuRail::V5),
            p if p.starts_with("MD") => p[2..].parse::<usize>().ok().map(McuRail::Pin),
            p if p.starts_with("MH4_") => p[4..].parse::<usize>().ok().map(|i| McuRail::Pin(54 + i)),
            p if p.starts_with("MH5_") => p[4..].parse::<usize>().ok().map(|i| McuRail::Pin(62 + i)),
            _ => None,
        },
        _ => None,
    }
}

pub fn mcu_kind_for_board(board_id: &str) -> McuKind {
    McuKind::from_board_id(board_id)
}

fn keypad_key_pins(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "1" => Some(("r1", "c1")),
        "2" => Some(("r1", "c2")),
        "3" => Some(("r1", "c3")),
        "A" => Some(("r1", "c4")),
        "4" => Some(("r2", "c1")),
        "5" => Some(("r2", "c2")),
        "6" => Some(("r2", "c3")),
        "B" => Some(("r2", "c4")),
        "7" => Some(("r3", "c1")),
        "8" => Some(("r3", "c2")),
        "9" => Some(("r3", "c3")),
        "C" => Some(("r3", "c4")),
        "*" => Some(("r4", "c1")),
        "0" => Some(("r4", "c2")),
        "#" => Some(("r4", "c3")),
        "D" => Some(("r4", "c4")),
        _ => None,
    }
}
