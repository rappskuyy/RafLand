# rafLand 2.0.0

Dynamic Island untuk Windows 10/11, dibuat dengan Electron sesuai `prd.md` dan `design.md` v2.0.0.

## Menjalankan

```powershell
npm install
npm start
```

Membuat installer Windows (`dist\rafLand Setup 2.0.0.exe`):

```powershell
npm run dist
```

Catatan build:
- NSIS gagal kalau path folder proyek terlalu panjang (path file template melewati 260 karakter). Build dari folder berpath pendek, misalnya `C:\dev\rafland`.
- Jika electron-builder gagal mengekstrak `winCodeSign` karena "Cannot create symbolic link", aktifkan Developer Mode Windows atau jalankan build sekali sebagai administrator.
- Installer belum ditandatangani, jadi Windows SmartScreen akan memberi peringatan saat pertama dijalankan.

Setelah berjalan, rafLand muncul sebagai pil di tepi atas layar dan ikon di system tray.
Klik ikon tray untuk menampilkan island lagi, klik dua kali untuk membuka Pengaturan.

## Struktur

| Bagian | File |
| :--- | :--- |
| Proses utama: jendela island transparan, tray, pintasan global, click-through, tangkap layar, wallpaper | `src/main/main.js` |
| Lirik (LRCLIB), cuaca (Open-Meteo), wallpaper Bing/folder | `src/main/services.js` |
| Jembatan AI coding: server lokal `127.0.0.1:47321` dan pemasangan hook Claude Code | `src/main/ai.js` |
| Helper sistem (PowerShell): media SMTC, volume, kamera/mikrofon, set wallpaper, mode gelap | `scripts/helper.ps1` |
| Island HUD (8 modul + izin AI) | `src/island/` |
| Jendela Pengaturan neo-brutalism | `src/settings/` |
| Jadwal sholat (Kemenag: Subuh 20°, Isya 18°, ihtiyat 2 menit) | `src/shared/prayer.js` |
| Nilai bawaan semua pengaturan | `src/shared/defaults.js` |

Pengaturan, tugas, isi Shelf, dan catatan minum disimpan di `%APPDATA%\rafland\settings.json`.

## Efek kaca

Jendela transparan Electron tidak bisa mem-blur isi layar di belakangnya dalam bentuk pil.
rafLand memakai salinan kecil wallpaper desktop yang ditempel sesuai koordinat layar,
lalu memberi lapisan warna tema di atasnya. Hasilnya menyatu dengan wallpaper, tapi jendela
aplikasi yang lewat di belakang island tidak ikut terlihat buram.

## AI coding (Claude Code)

Menyalakan saklar **Claude Code** di Pengaturan → AI coding:

1. Menyalin `~/.claude/settings.json` sekali ke `settings.json.rafland-backup`.
2. Menambahkan hook `http` untuk `PermissionRequest`, `Stop`, dan `Notification` (idle) yang mengarah ke `http://127.0.0.1:47321`, dengan token acak di header.
3. Menulis file secara atomik dan membiarkan hook milikmu yang lain.

rafLand tidak pernah menyetujui otomatis. Jika tidak dijawab dalam 110 detik, rafLand ditutup,
atau Claude Code membatalkan, island membalas kosong sehingga Claude Code menampilkan prompt
izinnya sendiri di terminal. Mematikan saklar melepas hook rafLand saja.
Mulai ulang sesi Claude Code setelah menyalakannya.

## Belum dikerjakan di versi ini

- **Antigravity CLI (Gemini)**: format hook-nya belum bisa diverifikasi, saklarnya dinonaktifkan.
- **Musik saat layar penuh** (mode click-through khusus gim) dan **sembunyikan indikator volume Windows**.
- **Ekspresi berkeringat saat CPU panas**: Windows tidak memberi suhu CPU tanpa hak admin.
- **Bahasa English**: pilihan tersimpan, teks antarmuka masih Bahasa Indonesia.
- **Rekam layar** dan **Area/Jendela** membuka Snipping Tool Windows (`ms-screenclip:`); Layar penuh disimpan langsung oleh rafLand ke `Gambar\rafLand`.
- **Sambung HP** membuka Phone Link lewat `ms-phone:`.
- **Hari libur** baru berisi libur bertanggal tetap (Tahun Baru, Hari Buruh, Pancasila, 17 Agustus, Natal).
- **Cek pembaruan** memakai repo `rafland/rafland` di GitHub. Ganti lewat kunci `updateRepo` di `settings.json`.
