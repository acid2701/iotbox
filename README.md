# Simulator IoT Web (iot.hellocids.my.id)

Lab Simulator Elektronika & Arduino berbasis web dengan arsitektur Hybrid Rust.

## Struktur Proyek
- `catalog/` : Katalog komponen & library (`components.json` 70 komponen, `libraries.json` 20 library: 15 Simulasi, 5 Compile saja).
- `crates/sim-core/` : Mesin simulasi SPICE-Lite DC & AVR 16 MHz (target Rust -> WASM).
- `crates/compiler-api/` : Backend compiler Rust (Axum + `arduino-cli` sandbox multi-board: AVR `.hex`, ESP8266/ESP32/STM32 `.bin`, RP2040 `.uf2`; modul `/feed` & `/classes` di `src/community/`).
- `web/` : Antarmuka web kanvas rangkaian & editor `.ino` (responsif Desktop/Tablet/Mobile, Dark & Light Mode).
- `docs/` : Spesifikasi desain & arsitektur (`PROJECT_PERSISTENCE.md`).

## Fase Pengerjaan
- [x] Fase 0: Setup Rust, `wasm-pack`, `arduino-cli`, ekstrak katalog 52 komponen & 20 library, inisialisasi repo & domain `iot.hellocids.my.id`, kunci `DESIGN.md`, `AGENTS.md`, dan spesifikasi simpan proyek (`docs/PROJECT_PERSISTENCE.md`)
- [x] Fase 1: Backend compiler Rust (Axum + `arduino-cli` sandbox -> `.hex`/`.bin`) + pondasi SQLite simpan/share proyek (`/api/v1/projects`)
- [x] Fase 2: Kanvas rangkaian, editor kode `.ino`, workspace lokal (`IndexedDB` + `.kanvas.json`), link `/p/:slug`, Dual Theme (Light/Dark), responsif Desktop/Tablet/Mobile, Undo/Redo kanvas, strip 12 warna kabel swipe, & output compiler 4 status
- [x] Fase 3: Mesin simulasi SPICE-Lite DC & AVR 16 MHz (Rust/WASM) + Serial Monitor dua arah
- [x] Fase 4: Lengkapi simulasi inti 52 komponen (I²C/TWI `LCD 16×2` & `OLED SSD1306`, Timer1 `Servo SG90`, `HC-SR04`, `Traffic Light`, `DC Motor`, `Relay`, `Multimeter`, `DIP Switch`, `Keypad 4×4`, sensor analog/digital interaktif), perbaikan bug SRAM `0x0100..0x010B` ATmega328P, 8 **Rangkaian Contoh (`Examples`)** siap pakai, & UX workbench (katalog kiri *collapsible* / pintasan `A`, pewarnaan kabel berdasarkan tegangan, kecepatan `0.1×`–`4×`, audio buzzer Web Audio API + mute, dan dialog pintasan keyboard `Keys`)
- [x] Fase 4.5 (Bonus): Tab **Signals (Logic Analyzer mini)** (`D0–D13`, `A0–A5`, `SDA/SCL`, jendela waktu, decoder dasar `I²C`/`SPI`/`UART`, & ekspor **`.vcd`**) + tombol **Debug** di sebelah **Jalankan** (*Pause*, *Step* instruksi, *Breakpoint*, & inspektor register `r0–r31`, `PC`, `SP`, `SREG`, serta tegangan pin)
- [x] Fase 5: **Web Serial API** (flash `.hex` USB STK500v1 untuk Uno/Nano + Serial Monitor fisik dua arah) + **load `.hex` lokal**, ekspor **`.md`/`.pdf` + Auto-BOM**, ekspor **`.svg`/`.png` & bundel `.zip`**, **Offline & PWA** (`manifest.webmanifest` + `sw.js`), sintesis gelombang fisik `SCK`/`MOSI` SPI pada Logic Analyzer, & hardening CORS produksi HTTPS
- [x] Fase 6 (Platform & Admin): Isolasi proyek tamu per perangkat lewat cookie `HttpOnly` (`iot_guest`) + klaim proyek saat login, login/register **OAuth dinamis** (Google/GitHub), halaman **Superadmin (`/admin`)** (dashboard, kelola pengguna & role, *setting* dinamis terenkripsi `AES-256-GCM`, *feature flags*, *rate limit* dinamis, log aktivitas `audit_logs`), serta visibilitas proyek (`private` / `unlisted` / `public`)
- [x] Fase 7 (Komunitas & Kelas): Halaman **Feed Karya (`/feed`)** (judul, deskripsi, thumbnail skematik SVG, Auto-BOM, *like/bookmark*, **komentar diskusi berbalas + moderasi**, & *Fork*), **Kelas / Komunitas (`/classes`)** (kode undangan, role pemilik/pengajar/anggota, koleksi praktikum), serta *cascade cleanup* saat proyek dihapus atau diubah non-publik
- [x] Ekspansi Katalog & Multi-Board: **70 komponen** (termasuk keluarga ESP32, ESP8266 NodeMCU/Wemos, Raspberry Pi Pico/4B, STM32 Blue Pill, sensor I2C/1-Wire/warna/GPS, layar LCD2004/TFT ST7735, Relay 4-Ch, MicroSD, & Panel Surya 5V), compile live `.hex`/`.bin`/`.uf2` untuk 9 board, **27 decoder simulasi WASM** (Batch 1, Batch 2, & 11 ekspansi), preset **Examples** untuk board baru, serta workflow CI GitHub Actions

## Ditunda (Pasca Fase 7)
Hasil tinjauan referensi `lioslab.dev/bench` yang sengaja ditunda agar rilis tetap ringan:
- *Time-travel debugger* (mundur eksekusi & snapshot RAM penuh) serta hex dump memori penuh
- Multi-board (2× Uno UART/SPI, 2× ESP32 virtual LAN)
- Simulasi 3D robotika (`scene.tsx`)
- AI Copilot & IC Designer

## Repositori & Build Lokal
- **GitHub:** `https://github.com/acid2701/iotbox`
- **Prasyarat:** Rust + target `wasm32-unknown-unknown`, `wasm-pack`, Node.js 20+, `arduino-cli` (`arduino:avr`, opsional `esp8266:esp8266`, `esp32:esp32`, `rp2040:rp2040`, `STMicroelectronics:stm32`)
- **Build mesin WASM:** `wasm-pack build crates/sim-core --target web --out-dir ../../web/src/wasm`
- **Build frontend:** `cd web && npm ci && npm run build`
- **Build backend compiler:** `cargo build --release -p compiler-api`
- **Test workspace:** `cargo test --workspace`

## Kontribusi & Keamanan
- Repositori ini terbuka untuk kontribusi publik melalui *fork* dan *Pull Request*. Semua PR disaring dan hanya maintainer (`@acid2701`) yang berwenang me-merge ke `main`.
- Baca [CONTRIBUTING.md](CONTRIBUTING.md) sebelum membuka PR dan [SECURITY.md](SECURITY.md) untuk pelaporan celah keamanan secara privat.
