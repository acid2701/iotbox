import { createId } from './storage';
import { KanvasProject } from './types';

export interface ExampleTemplate {
  id: string;
  label: string;
  description: string;
  build: () => KanvasProject;
}

const makeBase = (
  title: string,
  sketch: string,
  libraries: string[],
  components: KanvasProject['circuit']['components'],
  wires: KanvasProject['circuit']['wires'],
  viewport = { x: 40, y: 24, zoom: 0.85 },
  board: KanvasProject['board'] = 'arduino:avr:uno',
): KanvasProject => ({
  schemaVersion: 1,
  id: createId('proj'),
  title,
  board,
  sketch,
  libraries,
  circuit: { viewport, components, wires },
  updatedAt: new Date().toISOString(),
});

export const EXAMPLE_TEMPLATES: ExampleTemplate[] = [
  {
    id: 'blink',
    label: 'Blink LED (UNO)',
    description: 'LED merah + resistor 220 Ω pada Pin 13 dan Serial Monitor',
    build: () =>
      makeBase(
        'Blink LED Arduino UNO',
        `// Blink LED pada Pin 13 (Arduino UNO)\nvoid setup() {\n  pinMode(13, OUTPUT);\n  Serial.begin(9600);\n  Serial.println("Simulator IoT siap!");\n}\n\nvoid loop() {\n  digitalWrite(13, HIGH);\n  Serial.println("LED: ON");\n  delay(500);\n  digitalWrite(13, LOW);\n  Serial.println("LED: OFF");\n  delay(500);\n}\n`,
        [],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 120, y: 260, rotation: 0, props: {} },
          { uid: 'res-1', typeId: 'RESISTOR', x: 344, y: 126, rotation: 0, props: { resistance: '220' } },
          { uid: 'led-1', typeId: 'LED', x: 246, y: 84, rotation: 0, props: { color: '#ef4444' } },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H1_4' }, to: { uid: 'res-1', pin: '2' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'res-1', pin: '1' }, to: { uid: 'led-1', pin: 'A' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-3', from: { uid: 'led-1', pin: 'K' }, to: { uid: 'uno-1', pin: 'H1_3' }, color: '#1e293b', waypoints: [] },
        ],
      ),
  },
  {
    id: 'traffic-light',
    label: 'Lampu Lalu Lintas',
    description: 'Simulasi 3 lampu merah, kuning, hijau pada Pin 8, 9, 10',
    build: () =>
      makeBase(
        'Lampu Lalu Lintas UNO',
        `const int R = 10;\nconst int Y = 9;\nconst int G = 8;\n\nvoid setup() {\n  pinMode(R, OUTPUT);\n  pinMode(Y, OUTPUT);\n  pinMode(G, OUTPUT);\n  Serial.begin(9600);\n}\n\nvoid loop() {\n  digitalWrite(R, HIGH); digitalWrite(Y, LOW); digitalWrite(G, LOW);\n  Serial.println("MERAH");\n  delay(1200);\n  digitalWrite(R, LOW); digitalWrite(Y, HIGH); digitalWrite(G, LOW);\n  Serial.println("KUNING");\n  delay(600);\n  digitalWrite(R, LOW); digitalWrite(Y, LOW); digitalWrite(G, HIGH);\n  Serial.println("HIJAU");\n  delay(1200);\n}\n`,
        [],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 20, y: 100, rotation: 0, props: {} },
          { uid: 'tl-1', typeId: 'TRAFFIC_LIGHT', x: 640, y: 160, rotation: 0, props: {} },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H1_3' }, to: { uid: 'tl-1', pin: 'gnd' }, color: '#1e293b', waypoints: [] },
          { id: 'w-2', from: { uid: 'uno-1', pin: 'H1_7' }, to: { uid: 'tl-1', pin: 'r' }, color: '#ef4444', waypoints: [] },
          { id: 'w-3', from: { uid: 'uno-1', pin: 'H1_8' }, to: { uid: 'tl-1', pin: 'y' }, color: '#eab308', waypoints: [] },
          { id: 'w-4', from: { uid: 'uno-1', pin: 'H1_9' }, to: { uid: 'tl-1', pin: 'g' }, color: '#22c55e', waypoints: [] },
        ],
        { x: 24, y: 36, zoom: 0.68 },
      ),
  },
  {
    id: 'servo',
    label: 'Servo SG90 Sweep',
    description: 'Menggerakkan lengan servo 0°–180° memakai Servo.h di Pin 9',
    build: () =>
      makeBase(
        'Servo SG90 Sweep',
        `#include <Servo.h>\nServo myservo;\n\nvoid setup() {\n  myservo.attach(9);\n  Serial.begin(9600);\n}\n\nvoid loop() {\n  for (int pos = 0; pos <= 180; pos += 45) {\n    myservo.write(pos);\n    Serial.print("Sudut: ");\n    Serial.println(pos);\n    delay(400);\n  }\n  for (int pos = 180; pos >= 0; pos -= 45) {\n    myservo.write(pos);\n    Serial.print("Sudut: ");\n    Serial.println(pos);\n    delay(400);\n  }\n}\n`,
        ['Servo'],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 20, y: 80, rotation: 0, props: {} },
          { uid: 'srv-1', typeId: 'SERVO', x: 640, y: 110, rotation: 0, props: {} },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H2_4' }, to: { uid: 'srv-1', pin: 'vcc' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'uno-1', pin: 'H2_5' }, to: { uid: 'srv-1', pin: 'gnd' }, color: '#1e293b', waypoints: [] },
          { id: 'w-3', from: { uid: 'uno-1', pin: 'H1_8' }, to: { uid: 'srv-1', pin: 'sig' }, color: '#f59e0b', waypoints: [] },
        ],
        { x: 24, y: 40, zoom: 0.65 },
      ),
  },
  {
    id: 'lcd1602',
    label: 'LCD 16×2 I2C',
    description: 'Menampilkan teks pada LCD 16×2 alamat 0x27 (SDA=A4, SCL=A5)',
    build: () =>
      makeBase(
        'LCD 16x2 I2C',
        `#include <Wire.h>\n#include <LiquidCrystal_I2C.h>\n\nLiquidCrystal_I2C lcd(0x27, 16, 2);\n\nvoid setup() {\n  lcd.init();\n  lcd.backlight();\n  lcd.setCursor(0, 0);\n  lcd.print("Halo IoT Web!");\n  lcd.setCursor(0, 1);\n  lcd.print("LCD 16x2 I2C OK");\n}\n\nvoid loop() {\n}\n`,
        ['LiquidCrystal_I2C'],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 80, y: 400, rotation: 0, props: {} },
          { uid: 'lcd-1', typeId: 'LCD1602', x: 20, y: 20, rotation: 0, props: {} },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H2_4' }, to: { uid: 'lcd-1', pin: 'vcc' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'uno-1', pin: 'H2_5' }, to: { uid: 'lcd-1', pin: 'gnd' }, color: '#1e293b', waypoints: [] },
          { id: 'w-3', from: { uid: 'uno-1', pin: 'H3_1' }, to: { uid: 'lcd-1', pin: 'sda' }, color: '#f1f5f9', waypoints: [] },
          { id: 'w-4', from: { uid: 'uno-1', pin: 'H3_0' }, to: { uid: 'lcd-1', pin: 'scl' }, color: '#a855f7', waypoints: [] },
        ],
        { x: 64, y: 24, zoom: 0.56 },
      ),
  },
  {
    id: 'oled',
    label: 'OLED 0.96" I2C',
    description: 'Menampilkan teks grafis pada SSD1306 128×64 alamat 0x3C',
    build: () =>
      makeBase(
        'OLED 0.96" SSD1306',
        `#include <Wire.h>\n#include <Adafruit_GFX.h>\n#include <Adafruit_SSD1306.h>\n\nAdafruit_SSD1306 display(128, 64, &Wire, -1);\n\nvoid setup() {\n  display.begin(SSD1306_SWITCHCAPVCC, 0x3C);\n  display.clearDisplay();\n  display.setTextSize(1);\n  display.setTextColor(SSD1306_WHITE);\n  display.setCursor(10, 4);\n  display.println("SIMULATOR IOT");\n  display.setTextSize(2);\n  display.setCursor(8, 28);\n  display.println("OLED OK!");\n  display.drawRect(2, 20, 124, 38, SSD1306_WHITE);\n  display.display();\n}\n\nvoid loop() {\n}\n`,
        ['Adafruit_GFX_Library', 'Adafruit_SSD1306'],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 20, y: 80, rotation: 0, props: {} },
          { uid: 'oled-1', typeId: 'OLED_SSD1306', x: 630, y: 170, rotation: 0, props: {} },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H2_4' }, to: { uid: 'oled-1', pin: 'vcc' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'uno-1', pin: 'H2_5' }, to: { uid: 'oled-1', pin: 'gnd' }, color: '#1e293b', waypoints: [] },
          { id: 'w-3', from: { uid: 'uno-1', pin: 'H3_1' }, to: { uid: 'oled-1', pin: 'sda' }, color: '#f1f5f9', waypoints: [] },
          { id: 'w-4', from: { uid: 'uno-1', pin: 'H3_0' }, to: { uid: 'oled-1', pin: 'scl' }, color: '#a855f7', waypoints: [] },
        ],
        { x: 24, y: 50, zoom: 0.6 },
      ),
  },
  {
    id: 'hcsr04',
    label: 'Sensor Jarak HC-SR04',
    description: 'Membaca jarak pantulan ultrasonik lewat pulseIn() (TRIG=9, ECHO=8)',
    build: () =>
      makeBase(
        'Ultrasonik HC-SR04',
        `const int TRIG = 9;\nconst int ECHO = 8;\n\nvoid setup() {\n  Serial.begin(9600);\n  pinMode(TRIG, OUTPUT);\n  pinMode(ECHO, INPUT);\n}\n\nvoid loop() {\n  digitalWrite(TRIG, LOW);\n  delayMicroseconds(2);\n  digitalWrite(TRIG, HIGH);\n  delayMicroseconds(10);\n  digitalWrite(TRIG, LOW);\n  long dur = pulseIn(ECHO, HIGH, 30000);\n  int cm = dur * 0.034 / 2;\n  Serial.print("Jarak: ");\n  Serial.print(cm);\n  Serial.println(" cm");\n  delay(350);\n}\n`,
        [],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 20, y: 240, rotation: 0, props: {} },
          { uid: 'us-1', typeId: 'HCSR04', x: 168, y: 20, rotation: 0, props: { distance: 42 } },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H2_4' }, to: { uid: 'us-1', pin: 'vcc' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'uno-1', pin: 'H2_5' }, to: { uid: 'us-1', pin: 'gnd' }, color: '#1e293b', waypoints: [] },
          { id: 'w-3', from: { uid: 'uno-1', pin: 'H1_8' }, to: { uid: 'us-1', pin: 'trig' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-4', from: { uid: 'uno-1', pin: 'H1_9' }, to: { uid: 'us-1', pin: 'echo' }, color: '#06b6d4', waypoints: [] },
        ],
        { x: 64, y: 36, zoom: 0.68 },
      ),
  },
  {
    id: 'ldr-buzzer',
    label: 'Alarm Cahaya (LDR + Buzzer)',
    description: 'LDR & pembagi tegangan membaca cahaya A0 dan membunyikan buzzer di Pin 8',
    build: () =>
      makeBase(
        'Alarm LDR + Buzzer',
        `const int LDR_PIN = A0;\nconst int BUZ = 8;\n\nvoid setup() {\n  pinMode(BUZ, OUTPUT);\n  Serial.begin(9600);\n}\n\nvoid loop() {\n  int raw = analogRead(LDR_PIN);\n  Serial.print("A0="); Serial.println(raw);\n  if (raw < 450) {\n    digitalWrite(BUZ, HIGH);\n  } else {\n    digitalWrite(BUZ, LOW);\n  }\n  delay(250);\n}\n`,
        [],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 20, y: 170, rotation: 0, props: {} },
          { uid: 'ldr-1', typeId: 'LDR', x: 640, y: 200, rotation: 0, props: { light: 0.25 } },
          { uid: 'r-1', typeId: 'RESISTOR10K', x: 646, y: 320, rotation: 0, props: { resistance: '10000' } },
          { uid: 'buz-1', typeId: 'BUZZER', x: 256, y: 20, rotation: 0, props: {} },
        ],
        [
          { id: 'w-1', from: { uid: 'uno-1', pin: 'H2_4' }, to: { uid: 'ldr-1', pin: '1' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'ldr-1', pin: '2' }, to: { uid: 'r-1', pin: '1' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-3', from: { uid: 'ldr-1', pin: '2' }, to: { uid: 'uno-1', pin: 'H3_5' }, color: '#ec4899', waypoints: [] },
          { id: 'w-4', from: { uid: 'r-1', pin: '2' }, to: { uid: 'uno-1', pin: 'H2_5' }, color: '#1e293b', waypoints: [] },
          { id: 'w-5', from: { uid: 'uno-1', pin: 'H1_9' }, to: { uid: 'buz-1', pin: 'sig' }, color: '#06b6d4', waypoints: [] },
          { id: 'w-6', from: { uid: 'buz-1', pin: 'gnd' }, to: { uid: 'uno-1', pin: 'H1_3' }, color: '#1e293b', waypoints: [] },
        ],
        { x: 32, y: 36, zoom: 0.65 },
      ),
  },
  {
    id: 'keypad',
    label: 'Keypad 4×4 -> Serial',
    description: 'Membaca matriks tombol 4×4 memakai library Keypad.h',
    build: () =>
      makeBase(
        'Keypad 4x4 Serial',
        `#include <Keypad.h>\nconst byte ROWS = 4;\nconst byte COLS = 4;\nchar keys[ROWS][COLS] = {\n  {'1','2','3','A'},\n  {'4','5','6','B'},\n  {'7','8','9','C'},\n  {'*','0','#','D'}\n};\nbyte rowPins[ROWS] = {9, 8, 7, 6};\nbyte colPins[COLS] = {5, 4, 3, 2};\nKeypad keypad = Keypad(makeKeymap(keys), rowPins, colPins, ROWS, COLS);\n\nvoid setup() {\n  Serial.begin(9600);\n  Serial.println("Klik Keypad 4x4 di kanvas...");\n}\n\nvoid loop() {\n  char k = keypad.getKey();\n  if (k) {\n    Serial.print("Tombol: ");\n    Serial.println(k);\n  }\n}\n`,
        ['Keypad'],
        [
          { uid: 'uno-1', typeId: 'UNO', x: 20, y: 120, rotation: 0, props: {} },
          { uid: 'kp-1', typeId: 'KEYPAD4X4', x: 640, y: 20, rotation: 0, props: {} },
        ],
        [
          { id: 'w-r1', from: { uid: 'uno-1', pin: 'H1_8' }, to: { uid: 'kp-1', pin: 'r1' }, color: '#ef4444', waypoints: [] },
          { id: 'w-r2', from: { uid: 'uno-1', pin: 'H1_9' }, to: { uid: 'kp-1', pin: 'r2' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-r3', from: { uid: 'uno-1', pin: 'H0_0' }, to: { uid: 'kp-1', pin: 'r3' }, color: '#eab308', waypoints: [] },
          { id: 'w-r4', from: { uid: 'uno-1', pin: 'H0_1' }, to: { uid: 'kp-1', pin: 'r4' }, color: '#22c55e', waypoints: [] },
          { id: 'w-c1', from: { uid: 'uno-1', pin: 'H0_2' }, to: { uid: 'kp-1', pin: 'c1' }, color: '#06b6d4', waypoints: [] },
          { id: 'w-c2', from: { uid: 'uno-1', pin: 'H0_3' }, to: { uid: 'kp-1', pin: 'c2' }, color: '#3b82f6', waypoints: [] },
          { id: 'w-c3', from: { uid: 'uno-1', pin: 'H0_4' }, to: { uid: 'kp-1', pin: 'c3' }, color: '#a855f7', waypoints: [] },
          { id: 'w-c4', from: { uid: 'uno-1', pin: 'H0_5' }, to: { uid: 'kp-1', pin: 'c4' }, color: '#ec4899', waypoints: [] },
        ],
        { x: 18, y: 80, zoom: 0.44 },
      ),
  },
  {
    id: 'esp32-blink',
    label: 'ESP32 DevKit V1 (Compile .bin)',
    description: 'Blink LED internal D2 + info Serial pada ESP32 DevKit V1',
    build: () =>
      makeBase(
        'Blink LED ESP32 DevKit V1',
        `// ESP32 DevKit V1 (compile-only .bin)
const int LED_PIN = 2;

void setup() {
  pinMode(LED_PIN, OUTPUT);
  Serial.begin(115200);
  Serial.println("ESP32 siap!");
}

void loop() {
  digitalWrite(LED_PIN, HIGH);
  Serial.println("LED: ON");
  delay(500);
  digitalWrite(LED_PIN, LOW);
  Serial.println("LED: OFF");
  delay(500);
}
`,
        [],
        [
          { uid: 'esp-1', typeId: 'ESP32_DEVKIT', x: 120, y: 120, rotation: 0, props: {} },
          { uid: 'res-1', typeId: 'RESISTOR', x: 420, y: 180, rotation: 0, props: { resistance: '220' } },
          { uid: 'led-1', typeId: 'LED', x: 520, y: 150, rotation: 0, props: { color: '#3b82f6' } },
        ],
        [
          { id: 'w-1', from: { uid: 'esp-1', pin: 'D2' }, to: { uid: 'res-1', pin: '1' }, color: '#3b82f6', waypoints: [] },
          { id: 'w-2', from: { uid: 'res-1', pin: '2' }, to: { uid: 'led-1', pin: 'A' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-3', from: { uid: 'led-1', pin: 'K' }, to: { uid: 'esp-1', pin: 'GND_R' }, color: '#1e293b', waypoints: [] },
        ],
        { x: 40, y: 24, zoom: 0.78 },
        'esp32:esp32:esp32',
      ),
  },
  {
    id: 'nodemcu-blink',
    label: 'NodeMCU ESP8266 (Compile .bin)',
    description: 'Blink LED aktif-LOW pada pin D4 NodeMCU ESP8266',
    build: () =>
      makeBase(
        'Blink LED NodeMCU ESP8266',
        `// NodeMCU ESP8266 (compile-only .bin)
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
  Serial.println("NodeMCU ESP8266 siap!");
}

void loop() {
  digitalWrite(LED_BUILTIN, LOW);  // aktif-LOW
  delay(500);
  digitalWrite(LED_BUILTIN, HIGH);
  delay(500);
}
`,
        [],
        [
          { uid: 'mcu-1', typeId: 'NODEMCU', x: 120, y: 120, rotation: 0, props: {} },
          { uid: 'res-1', typeId: 'RESISTOR', x: 430, y: 190, rotation: 0, props: { resistance: '220' } },
          { uid: 'led-1', typeId: 'LED', x: 530, y: 160, rotation: 0, props: { color: '#22c55e' } },
        ],
        [
          { id: 'w-1', from: { uid: 'mcu-1', pin: 'D4' }, to: { uid: 'res-1', pin: '1' }, color: '#22c55e', waypoints: [] },
          { id: 'w-2', from: { uid: 'res-1', pin: '2' }, to: { uid: 'led-1', pin: 'A' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-3', from: { uid: 'led-1', pin: 'K' }, to: { uid: 'mcu-1', pin: 'GND_R1' }, color: '#1e293b', waypoints: [] },
        ],
        { x: 40, y: 24, zoom: 0.78 },
        'esp8266:esp8266:nodemcuv2',
      ),
  },
  {
    id: 'pico-blink',
    label: 'Raspberry Pi Pico (Compile .uf2)',
    description: 'Blink LED GP15 + Serial USB pada Raspberry Pi Pico RP2040',
    build: () =>
      makeBase(
        'Blink LED Raspberry Pi Pico',
        `// Raspberry Pi Pico RP2040 (compile-only .uf2)
const int LED_PIN = 15;

void setup() {
  pinMode(LED_PIN, OUTPUT);
  Serial.begin(115200);
  Serial.println("Raspberry Pi Pico siap!");
}

void loop() {
  digitalWrite(LED_PIN, HIGH);
  delay(500);
  digitalWrite(LED_PIN, LOW);
  delay(500);
}
`,
        [],
        [
          { uid: 'pico-1', typeId: 'RPI_PICO', x: 120, y: 100, rotation: 0, props: {} },
          { uid: 'res-1', typeId: 'RESISTOR', x: 430, y: 220, rotation: 0, props: { resistance: '220' } },
          { uid: 'led-1', typeId: 'LED', x: 530, y: 190, rotation: 0, props: { color: '#ef4444' } },
        ],
        [
          { id: 'w-1', from: { uid: 'pico-1', pin: 'GP15' }, to: { uid: 'res-1', pin: '1' }, color: '#ef4444', waypoints: [] },
          { id: 'w-2', from: { uid: 'res-1', pin: '2' }, to: { uid: 'led-1', pin: 'A' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-3', from: { uid: 'led-1', pin: 'K' }, to: { uid: 'pico-1', pin: 'GND_18' }, color: '#1e293b', waypoints: [] },
        ],
        { x: 40, y: 24, zoom: 0.72 },
        'rp2040:rp2040:rpipico',
      ),
  },
  {
    id: 'stm32-blink',
    label: 'STM32 Blue Pill (Compile .bin)',
    description: 'Blink LED PC13 (aktif-LOW) pada STM32F103C8 Blue Pill',
    build: () =>
      makeBase(
        'Blink LED STM32 Blue Pill',
        `// STM32F103C8 Blue Pill (compile-only .bin)
void setup() {
  pinMode(PC13, OUTPUT);
}

void loop() {
  digitalWrite(PC13, LOW);  // aktif-LOW
  delay(500);
  digitalWrite(PC13, HIGH);
  delay(500);
}
`,
        [],
        [
          { uid: 'stm-1', typeId: 'STM32_BLUEPILL', x: 120, y: 100, rotation: 0, props: {} },
          { uid: 'res-1', typeId: 'RESISTOR', x: 430, y: 170, rotation: 0, props: { resistance: '220' } },
          { uid: 'led-1', typeId: 'LED', x: 530, y: 140, rotation: 0, props: { color: '#f59e0b' } },
        ],
        [
          { id: 'w-1', from: { uid: 'stm-1', pin: 'PC13' }, to: { uid: 'res-1', pin: '1' }, color: '#f59e0b', waypoints: [] },
          { id: 'w-2', from: { uid: 'res-1', pin: '2' }, to: { uid: 'led-1', pin: 'A' }, color: '#ef4444', waypoints: [] },
          { id: 'w-3', from: { uid: 'led-1', pin: 'K' }, to: { uid: 'stm-1', pin: 'GND_L' }, color: '#1e293b', waypoints: [] },
        ],
        { x: 40, y: 24, zoom: 0.72 },
        'STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8',
      ),
  },
];
