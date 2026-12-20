# Panduan Kontribusi

Terima kasih ingin berkontribusi di **iotbox** (Simulator IoT Web).

## Model Kontribusi & Akses
- Repositori ini bersifat **publik**: siapa pun boleh mem-fork, melaporkan bug lewat *Issue*, dan mengirim *Pull Request* (PR).
- Setiap PR **wajib melewati review terlebih dahulu**.
- Hanya pemilik / maintainer (**`@acid2701`**) yang memiliki wewenang untuk menyetujui, me-merge ke `main`, mengelola pengaturan repo, dan menangani hal sensitif (keamanan, rilis, dan deployment).

## Alur Kontribusi
1. **Fork** repositori ini ke akun GitHub kamu.
2. Buat branch baru dari `main` dengan nama yang jelas, misalnya `fix/nama-bug` atau `feat/nama-fitur`.
3. Lakukan perubahan secukupnya (hindari perubahan besar di luar konteks PR).
4. Uji perubahan secara lokal sebelum membuka PR:
   - Jika mengubah `crates/sim-core`: `wasm-pack build crates/sim-core --target web --out-dir ../../web/src/wasm`
   - Jika mengubah Rust (`crates/`): `cargo test --workspace`
   - Jika mengubah frontend (`web/`): `cd web && npm ci && npm run build`
5. Buka **Pull Request** ke branch `main` dan isi template PR dengan lengkap.

## Aturan Keamanan (Wajib)
Jangan pernah menyertakan di dalam commit atau PR:
- File `.env`, API key, token, password, cookie, atau private key/sertifikat (`*.pem`, `*.key`, `*.crt`).
- File database lokal/produksi (`*.db`, `*.sqlite*`).
- Path internal server, konfigurasi pribadi, atau data pengguna.
- Artefak build (`target/`, `web/dist/`, `web/node_modules/`, `web/src/wasm/`).

Untuk laporan celah keamanan, baca [SECURITY.md](SECURITY.md) dan **jangan** publikasikan detail eksploit di Issue atau PR terbuka.
