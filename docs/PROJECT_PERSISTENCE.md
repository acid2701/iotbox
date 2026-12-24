# Spesifikasi Penyimpanan & Berbagi Proyek Pengguna (`kanvas-project.v1`)

Dokumen ini mengunci arsitektur penyimpanan proyek untuk pengguna publik di `iot.hellocids.my.id` sebelum implementasi Fase 1 dan Fase 2 berjalan.

## 1. Prinsip Desain
1. **Langsung pakai tanpa wajib daftar akun:** pengguna baru bisa merangkai, menulis kode `.ino`, dan menyimpan banyak proyek secara lokal di browser sejak kunjungan pertama.
2. **Satu format dokumen tunggal (`.kanvas.json`):** format proyek di `IndexedDB`, file unduhan/impor, dan payload API share server memakai skema JSON yang identik.
3. **Berbagi lewat tautan singkat (`/p/:slug`):** setiap proyek dapat dibagikan ke dosen, siswa, atau publik dengan fitur *Fork / Salin ke Workspace* tanpa merusak proyek asli.
4. **Pemilik proyek tetap bisa memperbarui link tanpa login penuh:** server mengeluarkan `editToken` rahasia (hash disimpan di server, token mentah disimpan di browser pembuat) untuk memperbarui proyek yang pernah dibagikan.

## 2. Skema Dokumen Proyek (`kanvas-project.v1`)

```json
{
  "schemaVersion": 1,
  "id": "proj_01j...",
  "title": "Blink LED Arduino Uno",
  "board": "arduino:avr:uno",
  "sketch": "void setup() {\n  pinMode(13, OUTPUT);\n}\n\nvoid loop() {\n  digitalWrite(13, HIGH);\n  delay(500);\n  digitalWrite(13, LOW);\n  delay(500);\n}\n",
  "libraries": [],
  "circuit": {
    "viewport": { "x": 0, "y": 0, "zoom": 1.0 },
    "components": [
      {
        "uid": "uno-1",
        "typeId": "UNO",
        "x": 120,
        "y": 140,
        "rotation": 0,
        "props": {}
      }
    ],
    "wires": [
      {
        "id": "w-1",
        "from": { "uid": "uno-1", "pin": "13" },
        "to": { "uid": "led-1", "pin": "A" },
        "color": "#ef4444",
        "waypoints": []
      }
    ]
  },
  "updatedAt": "2026-12-19T15:00:00Z"
}
```

Aturan validasi skema:
- `schemaVersion`: wajib `1`.
- `title`: `1..100` karakter.
- `board`: harus cocok dengan board target yang didukung compiler (`arduino:avr:uno`, dll.).
- `sketch`: string UTF-8, maksimal `64 KB`.
- `circuit.components[].typeId`: mengacu pada `id` komponen di `catalog/components.json`.
- Ukuran total payload proyek: maksimal `256 KB` untuk simpan ke server.

## 3. Tiga Lapis Penyimpanan

| Lapis | Media & Lokasi | Fitur Utama | Fase Implementasi |
| :--- | :--- | :--- | :--- |
| **Lapis 1: Lokal Browser** | `IndexedDB` (`kanvas_workspace_db`) + berkas `.kanvas.json` | Auto-save *debounce* 500ms, daftar "Proyek Saya" di browser, tombol **Ekspor `.kanvas.json`** & **Impor `.kanvas.json`** | **Fase 2** |
| **Lapis 2: Share Link Server** | `SQLite` di server + endpoint di `crates/compiler-api` | Tombol **Bagikan** -> tautan unik `/p/:slug`, buka *read-only* + tombol **Fork**, update proyek via `editToken` | **Fase 1 (pondasi DB/route) & Fase 2** |
| **Lapis 3: Akun, OAuth Dinamis, Feed & Kelas** | OAuth (Google/GitHub) + tabel tambahan di SQLite (`projects.db` mode WAL) | Login OAuth, proyek `private`/`unlisted`/`public`, Superadmin (`/admin`), Feed + komentar diskusi, dan Kelas/Komunitas | **Fase 6–7** |

## 4. Kontrak API & Skema SQLite Server (Lapis 2)

Disiapkan terintegrasi di `crates/compiler-api` memakai berkas database SQLite di luar folder `web/` publik (mis. `/var/lib/iot-simulator/projects.db` atau `data/projects.db` yang diblokir Nginx).

### Skema Tabel `projects`
```sql
CREATE TABLE IF NOT EXISTS projects (
  slug TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  board TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  edit_token_hash TEXT NOT NULL,
  views INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_projects_created_at ON projects(created_at);
```

### Endpoint HTTP
- `POST /api/v1/projects`: validasi `kanvas-project.v1` (`<= 256 KB`), buat `slug` acak 8 karakter alfanumerik aman-URL, hasilkan `editToken` acak (simpan hash SHA-256 di DB), kembalikan `201 Created` `{ slug, shareUrl, editToken, updatedAt }`.
- `GET /api/v1/projects/:slug`: ambil `payload_json`, tambah `views`, kembalikan `200 OK` (tanpa pernah mengirim `edit_token_hash`).
- `PUT /api/v1/projects/:slug`: wajib header `X-Edit-Token` yang hash-nya cocok dengan `edit_token_hash`; perbarui `title`, `board`, `payload_json`, `updated_at`.
- `POST /api/v1/projects/:slug/fork` (atau *client-side clone*): menyalin snapshot proyek publik ke `IndexedDB` lokal pengguna dengan `id` baru.

### Batas Keamanan Publik
- *Rate limit* `POST /api/v1/projects` per IP (mis. maksimal 15 proyek baru per jam per IP).
- Batas body request `256 KB` di Axum dan `client_max_body_size` di Nginx.
- Sanitasi `title` dan render aman di frontend (tanpa `innerHTML` mentah) untuk mencegah XSS pada halaman `/p/:slug`.

## 5. Rencana & Status Perluasan Skema (Fase 6–7)
Seluruh tabel lanjutan tetap memakai SQLite mode WAL (`projects.db`) tanpa database eksternal tambahan:
- **Fase 6 [Selesai] (Isolasi Perangkat Tamu, Akun OAuth Dinamis & Superadmin):**
  - **Isolasi tamu per perangkat/browser:** karena browser tidak dapat membaca alamat MAC perangkat demi privasi, server mengeluarkan cookie acak 256-bit `iot_guest` (`HttpOnly; Secure; SameSite=Lax`) dan menyimpan hash SHA-256 (`guest_id_hash`) di tabel `projects`. Dua perangkat/browser berbeda pada Wi-Fi/IP yang sama tetap memiliki daftar proyek cloud terpisah (`/api/v1/projects/mine`), dan proyek `private` tidak bisa dibaca/diubah/dihapus dari perangkat lain. Saat pengguna masuk OAuth, proyek tamu dapat diklaim manual lewat tombol **Klaim Proyek Perangkat Ini** (`POST /api/v1/projects/claim-guest`).
  - **Tabel Fase 6:** `users`, `sessions`, `oauth_states` (CSRF sekali pakai), `app_settings` (rahasia OAuth dienkripsi `AES-256-GCM` memakai `SETTINGS_MASTER_KEY` di `/etc/iot-simulator/secrets.env`, tidak pernah teks polos), `audit_logs`, serta kolom `guest_id_hash`, `owner_id`, dan `visibility` (`private` | `unlisted` | `public`) pada tabel `projects`.
- **Fase 7 [Selesai] (Feed & Kelas/Komunitas):** `feed_posts` (judul, deskripsi, kategori, thumbnail skematik SVG, Auto-BOM, `project_slug`), `feed_comments` (diskusi berbalas + moderasi), `feed_reactions` (`like`/`bookmark`), `classes` (`invite_code`), `class_members` (`owner`/`teacher`/`member`), dan `class_projects` (koleksi praktikum per kelas) dengan *cascade cleanup* saat proyek dihapus atau diubah menjadi non-publik.
