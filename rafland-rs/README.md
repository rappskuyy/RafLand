# rafLand 2.7 (native)

Dynamic Island untuk Windows 10/11, ditulis ulang dengan Rust + Slint agar ringan.

| | Electron 2.0 | Native 2.1 |
| :--- | ---: | ---: |
| RAM island (Task Manager) | ~355 MB | ~6–8 MB |
| Ukuran installer | 78 MB | 4,5 MB |
| Proses latar | 5 Electron + PowerShell | 1 |

Jendela Pengaturan adalah proses terpisah (~8 MB) yang hanya jalan selama dibuka.

## Build

```powershell
cargo build --release
```

Hasilnya `target\release\rafland.exe`. Kalau path folder proyekmu sangat panjang, arahkan folder target ke path pendek lewat `.cargo/config.toml` (tidak ikut di repo):

```toml
[build]
target-dir = "C:/rl-target"
```

Installer (memakai `makensis` dari NSIS):

```powershell
makensis -DEXE=<path rafland.exe> -DVERSION=2.7.0 -DOUT=dist\rafLand-Setup-2.7.0.exe installer.nsi
```

Installer hanya membongkar `rafland.exe` lalu membuka jendela pemasangnya sendiri (`src/setup.rs`, `ui/setup.slint`): per pengguna ke `%LOCALAPPDATA%\Programs\rafLand`, tanpa hak admin. Opsi: `/UPDATE` (langsung memperbarui lalu membuka rafLand), `/S` (tanpa jendela), `/D=folder`. Uninstall (`rafland.exe --uninstall`) melepas hook Claude Code, hook Codex, dan entri autostart.

## Cara kerja

| Bagian | File |
| :--- | :--- |
| Jendela layered Win32 + renderer software Slint (tanpa GPU/WebView) | `src/platform.rs` |
| Logika island: mode, timer, pengingat, musik, AI | `src/island_app.rs` |
| UI island (10 tab + izin AI + notifikasi) | `ui/app.slint`, `ui/common.slint` |
| Pengaturan (14 halaman, 70+ opsi, pencarian, riwayat AI) | `src/settings_app.rs`, `ui/settings.slint` |
| Media (SMTC), volume (CoreAudio), baterai, kamera/mikrofon, clipboard, tangkap layar, drag-out | `src/sys.rs` |
| Lirik LRCLIB, cuaca Open-Meteo, wallpaper Bing, cek rilis GitHub | `src/net.rs` |
| Panel kontrol: kecerahan (WMI), Wi-Fi/Bluetooth (WinRT Radios), hotspot, mikrofon | `src/control.rs` |
| Kapan animasi baterai muncul (lemah, mengisi, penuh) | `src/battery.rs` |
| Kapan island menyingkir dari kursor | `src/dodge.rs` |
| Dock gaya Mac: jendela, gambar, klik, geser | `src/dock.rs`, hitungan pembesaran di `src/dock_layout.rs` |
| Aplikasi terbuka, pin taskbar Windows, dan ikon dock | `src/dock_apps.rs` |
| Daftar aplikasi dan folder di dock | `src/dock_pins.rs` |
| Panel folder, dan menjatuhkan aplikasi ke dock | `src/dock_folder.rs` |
| Menyembunyikan taskbar dan selalu mengembalikannya | `src/taskbar.rs` |
| Jembatan AI + riwayat | `src/ai.rs` |
| Jadwal sholat (Kemenag/MWL/ISNA/Umm al-Qura, Hanafi, ihtiyat) | `src/prayer.rs` |

Data disimpan di `%APPDATA%\rafLand-native\` (`settings.json`, `data.json`, `ai-history.jsonl`).

## AI coding: terminal dan VS Code

**Pengaturan › Izin AI** memandu langkahnya: sambungkan, uji, lalu pakai. Tombol **Sambungkan** menambahkan hook ke `~/.claude/settings.json`
(cadangan sekali ke `settings.json.rafland-backup`):

```json
{ "type": "command", "command": "...\\rafland.exe", "args": ["--hook", "PermissionRequest"], "timeout": 120 }
```

Ekstensi Claude Code di VS Code membaca file yang sama, jadi permintaan izin dari VS Code juga muncul di island.
`rafland.exe --hook` mengenali sumbernya dari `CLAUDE_CODE_ENTRYPOINT` (VS Code) atau `TERM_PROGRAM` (terminal VS Code).

- Aplikasi Claude desktop juga didukung. Kunci bersama ada di `%USERPROFILE%\.rafland\hook-token`, bukan di AppData, karena aplikasi paket (MSIX) mendapat salinan AppData sendiri dan akan membaca kunci yang berbeda.
- **Codex** (versi yang mendukung hook) disambungkan lewat `~/.codex/hooks.json`. Codex menahan hook baru sampai disetujui lewat `/hooks`.
- Di mode Auto atau Bypass, Claude Code jarang atau tidak pernah meminta izin, jadi tidak ada yang muncul di island.
- Island tidak pernah menyetujui otomatis. Kalau waktu tunggu habis, island tidak jalan, atau Claude Code membatalkan, hook tidak mencetak apa pun dan Claude Code menampilkan prompt-nya sendiri.
- Setiap keputusan (Disetujui, Ditolak, Waktu habis, Dibatalkan) dicatat. Riwayatnya bisa dilihat di tab **AI** pada island, di menu tray **Riwayat AI coding**, dan di halaman **Riwayat AI** di Pengaturan.
- `claude -p` (mode non-interaktif) di versi 2.1.159 tidak memanggil hook `PermissionRequest`, jadi alur ini berlaku untuk sesi interaktif di terminal dan VS Code.

## Dock dan taskbar

Selama dock aktif, taskbar Windows disembunyikan dan keadaan aslinya dicatat di `%APPDATA%\rafLand-native\taskbar-hidden`.
Proses kecil `rafland-guard.exe` (±2 MB) menunggu rafLand berhenti, lalu mengembalikan taskbar, termasuk saat rafLand dimatikan paksa.
Kalau taskbar tetap tidak muncul, jalankan:

```powershell
rafland.exe --restore-taskbar
```

## Belum dikerjakan

- Antigravity CLI (Gemini).
- Efek kaca memakai salinan buram wallpaper, bukan blur jendela di belakang island.
- Musik saat gim layar penuh, menyembunyikan OSD volume Windows, ekspresi suhu CPU.
- Hari libur hanya yang bertanggal tetap.
