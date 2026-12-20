## Ringkasan Perubahan
Jelaskan secara singkat apa yang diubah dan alasannya.

## Jenis Perubahan
- [ ] Perbaikan bug
- [ ] Fitur baru
- [ ] Refactor / optimasi
- [ ] Dokumentasi

## Cara Pengujian
Jelaskan langkah atau contoh rangkaian yang digunakan untuk menguji perubahan ini.

## Checklist Wajib Sebelum Review
- [ ] Tidak ada rahasia, token, password, `.env`, sertifikat, file database, atau path internal server yang ikut ter-commit.
- [ ] Tidak ada file build (`target/`, `web/dist/`, `web/node_modules/`, `web/src/wasm/`).
- [ ] Frontend lulus build (`cd web && npm run build`) bila menyentuh `web/`.
- [ ] Backend/simulasi lulus tes (`cargo test --workspace`) bila menyentuh `crates/`.
- [ ] Perubahan sudah fokus pada satu topik dan siap direview oleh `@acid2701`.
