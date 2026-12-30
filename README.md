# DoomScroll

Aplikasi desktop Windows ringan, **100% offline**, untuk mengontrol kursor, klik, scroll, dan navigasi media **tanpa menyentuh mouse atau layar** — dibangun dengan **Tauri v2 + Rust** dengan arsitektur *tray-first* (**0 WebView2** selama pemakaian harian).

---

## Fitur Utama

- **Ringan & Hemat RAM:** seluruh kamera, inferensi ONNX, FSM gestur, deteksi aplikasi aktif, `SendInput`, dan notifikasi HUD berjalan native di thread Rust. Control Center hanya dibuka *on-demand* dan dihancurkan saat ditutup.
- **Kursor Halus 125 Hz:** *One Euro Filter* terpisah (kursor vs pose jari), *dead-zone* `0.015`, gain berbasis kecepatan (`300–1200 px` per lebar telapak), dan interpolator `8 ms` (`125 Hz`) dengan penyimpanan sisa sub-pixel.
- **Scroll 4 Jari Cerdas:** fokus di **titik tengah 4 ujung jari `[8, 12, 16, 20]`** dengan dua mode:
  - **Diskret** *(Video Pendek, Presentasi, Media)*: stabil `150 ms` → kunci jangkar → 1 ayunan (`|dy| > 0.40`) mengirim tepat 1 tombol (`Down`/`Up`, `Right`/`Left`, atau `Next`/`Prev`) dengan *cooldown* `600 ms` anti *double-fire*.
  - **Kontinu** *(Membaca, YouTube)*: scroll halus berinersia mengikuti gerakan vertikal 4 ujung jari.
- **Auto-Profil & Notifikasi Atas-Tengah:** mendeteksi jendela aktif secara otomatis (debounce `400 ms`) dan menampilkan kapsul notifikasi **Native Win32 Layered Window** tipis di **atas-tengah layar** (`312×44 px`, tembus klik, tanpa mencuri fokus, *auto-fade* `1,5 dtk`, **0 WebView2**). Pilihan manual dihormati selama berada di jendela yang sama.
- **Smart Cruise:** asisten *auto-scroll* perlahan untuk membaca artikel atau PDF tanpa memegang apa pun — otomatis berhenti sementara `1,2 dtk` setiap kali ada gestur manual.
- **Pratinjau Kamera *On-Demand*:** mati secara default; saat dibuka di tab **Kamera**, Rust mengirim frame `320×240` JPEG (~12 FPS) beserta overlay kerangka tangan, lalu langsung membebaskan buffer begitu tab ditinggalkan atau jendela ditutup.
- **Desain Soft Tactile + Air Orbit (Obsidian):** tampilan bersih tanpa stiker/emoji, mendukung mode Terang & Gelap.

---

## Panduan Gestur

Jari **tidak perlu diluruskan secara kaku** — postur alami yang sedikit melengkung tetap terbaca aktif.

| Gestur | Posisi Jari | Aksi |
|---|---|---|
| **Gerak Kursor** | Telunjuk + Tengah terbuka *(acuan ujung jari `8 & 12`)* | Menggerakkan kursor relatif (`125 Hz`) |
| **Klik Kiri** | Telunjuk + Tengah + **buka Jempol** *(debounce `75 ms`)* | Klik kiri sekali per buka jempol (*Click-Freeze* otomatis) |
| **Klik Kanan** *(opsional)* | Telunjuk + Tengah + **angkat Kelingking** *(jempol rileks, `90 ms`)* | Klik kanan sekali per angkat |
| **Klik Saat Diam** *(opsional)* | Tahan kursor diam `550 ms` pada pose 2 jari | Klik kiri otomatis (*Dwell Click*) |
| **Scroll / Ganti Video** | **4 jari terbuka** *(acuan tengah ujung jari `8, 12, 16, 20`)* | Diskret (`1 ayunan = 1 langkah`) atau Kontinu sesuai profil |
| **Clutch (Reposisi)** | **Kepalkan tangan** | Menggeser ulang tangan ke posisi nyaman tanpa loncat |
| **Kunci / Buka Sensor** | **Sign Metal** (Jempol + Telunjuk + Kelingking, tahan `1 dtk`) atau hotkey | Mengunci/membuka sensor *(default startup: Terkunci)* |

> **Catatan Hotkey:** default `Ctrl+Alt+G`. Jika sedang dipakai aplikasi lain di Windows, DoomScroll otomatis memakai alternatif `Ctrl+Alt+Shift+D` atau `Ctrl+Alt+Shift+S`.

---

## Profil Otomatis (*Auto-Profile*)

| Profil | Contoh Aplikasi / Judul | Mode Scroll 4 Jari | Aksi Diskret / Scroll |
|---|---|---|---|
| **Video Pendek** | TikTok, Instagram Reels, YouTube Shorts | Diskret | `Down` / `Up` |
| **Membaca** | SumatraPDF, Acrobat, Word, Notion, Obsidian, `.pdf`, Webtoon, Browser | Kontinu | *Mouse Wheel* halus (+ opsi Smart Cruise) |
| **YouTube** | YouTube (video biasa) | Kontinu | *Mouse Wheel* halus |
| **Pemutar Media** | Spotify, VLC, mpv, PotPlayer | Diskret | `MediaNext` / `MediaPrev` |
| **Presentasi** | PowerPoint, Google Slides, LibreOffice Impress | Diskret | `Right` / `Left` |

---

## Performa Terverifikasi

Diukur pada laptop **Intel i5-13450HX** (release build `--features custom-protocol`):

| Metrik | Hasil |
|---|---|
| Ukuran `doomscroll.exe` *(self-contained, static ONNX Runtime + UI)* | **33,15 MB** |
| RAM startup (`Terkunci`, kamera mati, HUD Native siap) | **WS 20,43 MB / Priv 8,16 MB** |
| Proses `msedgewebview2` saat pemakaian harian | **0** |
| Inferensi `PalmDetector` (`192×192`, CPU `intra=2`) | **p50 5,30 ms · p95 5,91 ms** |
| Inferensi `HandLandmark` (`224×224`, CPU `intra=2`) | **p50 3,01 ms · p95 4,00 ms** |
| `MotionGate` luma `32×24` | **0,001 ms/frame** |
| RAM saat kedua model ONNX aktif (100× inferensi) | **WS 62,14 MB / Priv 52,38 MB** |
| Unit test Rust (`cargo test --offline`) | **25/25 lulus** (`0,03 s`) |

---

## Struktur Proyek

```text
doomscroll/
├── index.html                  # Control Center (Soft Tactile UI)
├── src/
│   ├── main.ts                 # Logika UI, IPC, pratinjau kamera on-demand
│   └── styles/main.css         # Tema Pearl Light & Obsidian Dark
├── scripts/
│   └── download-models.ps1     # Unduh model ONNX resmi (OpenCV Zoo)
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── resources/models/       # MODELS.md + berkas .onnx (di-ignore Git)
    └── src/
        ├── config.rs           # Konfigurasi JSON + migrasi v1→v2 + backup .bak
        ├── context/mod.rs      # Deteksi jendela aktif & Auto-Profil
        ├── hud/mod.rs          # Kapsul notifikasi Native Win32 atas-tengah
        ├── camera/mod.rs       # nokhwa MSMF + atomic stop + MotionGate 32×24
        ├── inference/          # ONNX Runtime Palm & Hand Landmark
        ├── gesture/
        │   ├── filter.rs       # One Euro Filter
        │   ├── fsm.rs          # FSM gestur, klik jempol, scroll diskret, 125 Hz
        │   └── cruise.rs       # Smart Cruise auto-scroll
        ├── input/mod.rs        # Win32 SendInput (mouse + keyboard + wheel)
        ├── pipeline.rs         # Loop 125 Hz, adaptive inference, preview JPEG
        ├── state.rs            # AppState & lifecycle Control Center
        ├── ipc.rs              # Tauri commands
        └── tray.rs             # System Tray menu
```

---

## Prasyarat & Menjalankan dari Source

### Prasyarat (Windows 10/11)
- **Node.js** & **npm** *(di PowerShell dengan ExecutionPolicy ketat, gunakan `npm.cmd`)*
- **Rust** (`rustup` + `cargo`, target `x86_64-pc-windows-msvc`)
- **VS Build Tools 2022** (C++ Desktop Development / Windows SDK)
- **WebView2 Runtime** (umumnya sudah tersedia di Windows 10/11)

### 1. Unduh Model ONNX (Apache-2.0, OpenCV Zoo)
Model `.onnx` tidak ikut di-commit ke Git. Unduh sekali menggunakan:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\download-models.ps1
```

Detail sumber, lisensi, dan checksum SHA-256 tercatat di [`src-tauri/resources/models/MODELS.md`](src-tauri/resources/models/MODELS.md).

### 2. Instal Dependensi & Jalankan Pengujian

```powershell
npm.cmd install
npm.cmd run build
cargo test --offline --manifest-path .\src-tauri\Cargo.toml
```

### 3. Build Binary Release

```powershell
npm.cmd run build
cargo build --release --offline --features custom-protocol --bin doomscroll --manifest-path .\src-tauri\Cargo.toml
```

Hasil binary berada di `src-tauri\target\release\doomscroll.exe`. Jalankan langsung — ikon **DoomScroll** akan muncul di **System Tray** dalam kondisi aman (`Terkunci`, kamera mati).

---

## Konfigurasi & Log

- **Konfigurasi:** `%APPDATA%\DoomScroll\config.json` *(jika berkas rusak, otomatis dicadangkan ke `config.json.bak` dan dikembalikan ke default; skema lama v1 dimigrasikan otomatis tanpa kehilangan preferensi)*.
- **Log harian:** `%APPDATA%\DoomScroll\logs\` *(tanpa menyimpan frame kamera atau data gambar)*.

---

## Privasi

DoomScroll bekerja **100% offline** di perangkat lokal. Tidak ada frame kamera yang dikirim ke jaringan maupun disimpan ke disk. Saat berstatus **Terkunci** lewat hotkey atau menu tray, aliran kamera ditutup secara bersih (*atomic stop*) dan sesi model AI dilepas dari memori.

---

## Lisensi & Atribusi

- Model AI menggunakan **MediaPipe Palm Detection & HandPose Estimation (ONNX)** dari **OpenCV Zoo** berlisensi **Apache-2.0** (lihat `src-tauri/resources/models/MODELS.md`).
