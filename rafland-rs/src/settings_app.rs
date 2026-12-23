//! Settings window (separate process, opened on demand so the island stays tiny).
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

use crate::settings::{self, Settings};
use crate::dock_apps::{self, Pin};
use crate::dock_pins;
use crate::ai::{self, Agent, Link};
use crate::*;

#[derive(Clone)]
enum K {
    Head(&'static str),
    Note(String),
    Toggle(&'static str, &'static str, &'static str),
    Seg(&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]),
    Choice(&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]),
    Slider(&'static str, &'static str, &'static str, f32, f32, f32, &'static str),
    Colors(&'static str, &'static str, &'static str),
    Text(&'static str, &'static str, &'static str),
    Button(&'static str, &'static str, &'static [(&'static str, &'static str)]),
    /// key; the text and buttons depend on the current state
    Step(&'static str),
}
struct Page { id: &'static str, label: &'static str, group: &'static str, icon: &'static str, lead: &'static str, preview: bool, rows: Vec<K> }

const ICN_UMUM: &str = "M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0 M12 2v3 M12 19v3 M4.2 4.2l2.1 2.1 M17.7 17.7l2.1 2.1 M2 12h3 M19 12h3 M4.2 19.8l2.1-2.1 M17.7 6.3l2.1-2.1";

fn pages() -> Vec<Page> {
    use K::*;
    vec![
        Page { id: "umum", label: "Umum", group: "DASAR", icon: ICN_UMUM, lead: "Startup, layar, tray, dan pintasan keyboard.", preview: false, rows: vec![
            Toggle("autostart", "Jalankan saat Windows mulai", "rafLand terbuka otomatis setelah kamu masuk ke Windows."),
            Seg("display", "Tampilkan di", "Monitor utama, atau pindah ke monitor tempat kursor berada.", &[("primary", "Monitor utama"), ("cursor", "Ikuti kursor")]),
            Toggle("tray_icon", "Ikon di system tray", "Klik untuk membuka panel, klik kanan untuk menu."),
            Toggle("hotkey_open", "Pintasan Ctrl+Alt+Space", "Membuka atau menutup panel island dari mana saja. Berlaku setelah rafLand dimulai ulang."),
            Note("Ctrl+Shift+S selalu membuka tab Tangkap.".into()),
            Head("Hemat daya"),
            Toggle("low_power", "Mode hemat daya", "Animasi lebih singkat, mata karakter tidak mengikuti kursor, kedipan dimatikan."),
        ] },
        Page { id: "tentang", label: "Tentang", group: "DASAR", icon: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0 M12 11v6 M12 7.5v.01", lead: "Versi, pembaruan, tur, dan cadangan.", preview: false, rows: vec![
            Button("__version__", "rafLand · Windows Dynamic Island & Productivity Companion", &[("update", "Cek sekarang")]),
            Toggle("update_notify", "Beri tahu saat ada versi baru", "Memeriksa GitHub Releases paling sering 12 jam sekali."),
            Text("update_repo", "Repo GitHub untuk pembaruan", "Format pemilik/nama, misalnya rappskuyy/RafLand."),
            Button("Tur pengenalan", "Panduan singkat: arahkan kursor, klik, geser, dan scroll.", &[("tour", "Mulai tur")]),
            Button("Coba notifikasi", "Menampilkan contoh notifikasi dan contoh permintaan izin AI di island.", &[("test-notify", "Notifikasi"), ("test-ai", "Izin AI")]),
            Button("Cadangan pengaturan", "Simpan semua pengaturan ke file JSON, atau pulihkan dari file.", &[("export", "Simpan cadangan"), ("import", "Pulihkan")]),
            Button("Kembalikan ke bawaan", "Mengatur ulang semua pengaturan. Tugas, Shelf, dan riwayat tetap disimpan.", &[("reset", "Atur ulang")]),
        ] },
        Page { id: "tampilan", label: "Tampilan", group: "ISLAND", icon: "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z M9 7h6", lead: "Bentuk, isi, tema, dan ukuran island.", preview: true, rows: vec![
            Choice("shape", "Gaya island", "Dynamic melayang dengan bayangan; Notch menempel rata di tepi atas layar.", &[("dynamic", "Dynamic"), ("notch", "Notch")]),
            Choice("idle", "Isi island saat idle", "", &[("clock-battery", "Jam + Baterai"), ("clock-robot", "Jam + Karakter"), ("robot", "Karakter saja")]),
            Choice("skin", "Tema warna", "", &[("klasik", "Klasik"), ("aurora", "Aurora"), ("kaca", "Kaca"), ("matcha", "Matcha"), ("senja", "Senja"), ("neon", "Neon"), ("sakura", "Sakura"), ("laut", "Laut")]),
            Slider("glass_strength", "Kejernihan kaca", "Makin tinggi, wallpaper makin terlihat menembus island.", 0.0, 1.0, 0.05, ""),
            Slider("panel_width", "Lebar panel", "Lebar island saat terbuka.", 440.0, 560.0, 10.0, " px"),
            Slider("text_scale", "Ukuran teks", "Skala teks di dalam island.", 0.85, 1.25, 0.05, "×"),
            Toggle("shadow", "Bayangan island", "Bayangan lembut di bawah pil."),
            Head("Jam & baterai"),
            Toggle("clock_24h", "Format 24 jam", "Matikan untuk format 12 jam (AM/PM)."),
            Toggle("clock_seconds", "Tampilkan detik", "Jam di pil menampilkan detik."),
            Toggle("battery_pct", "Persentase baterai", "Angka persen di samping ikon baterai."),
            Toggle("mini_music", "Mini pemutar di pil", "Sampul album kecil dan bar animasi saat lagu diputar."),
        ] },
        Page { id: "perilaku", label: "Perilaku", group: "ISLAND", icon: "M4 12h4l3-8 4 16 3-8h2", lead: "Kapan dan di mana island tampil, serta cara berinteraksi.", preview: true, rows: vec![
            Seg("visibility", "Kapan island tampil", "Saat disembunyikan, buka lagi lewat ikon tray.", &[("always", "Selalu"), ("activity", "Saat ada aktivitas"), ("hidden", "Sembunyikan")]),
            Choice("position", "Letak island", "", &[("left", "Kiri atas"), ("center", "Tengah"), ("right", "Kanan atas")]),
            Slider("offset_y", "Jarak dari tepi atas", "Geser island sedikit ke bawah.", 0.0, 40.0, 1.0, " px"),
            Head("Tampilkan di atas aplikasi"),
            Seg("dodge", "Sembunyi saat kursor mendekat", "Supaya tab di bawah island bisa diklik. Untuk memanggil island lagi, tahan kursor sebentar di tepi paling atas layar.", &[("always-visible", "Tidak pernah"), ("browser", "Di browser saja"), ("auto", "Semua aplikasi")]),
            Seg("dodge_pill", "Pil jam kecil saat menyingkir", "Mati menyembunyikan island sepenuhnya. Jam dan Jam + Tanggal tetap terlihat kecil, tapi tidak pernah menghalangi klik.", &[("off", "Mati"), ("clock", "Jam"), ("clock-date", "Jam + Tanggal")]),
            Head("Interaksi mouse"),
            Toggle("hover_expand", "Buka saat kursor diam di atas island", "Tanpa perlu klik. Menonaktifkan menyingkir otomatis selama aktif."),
            Slider("hover_delay_ms", "Jeda sebelum terbuka", "", 150.0, 1500.0, 50.0, " ms"),
            Slider("auto_collapse_s", "Tutup otomatis setelah kursor pergi", "Berlaku untuk panel yang tidak sedang kamu ketik.", 0.5, 10.0, 0.5, " s"),
            Toggle("wheel", "Roda mouse di atas island", "Mengatur volume saat tertutup, atau berpindah tab saat panel terbuka."),
            Toggle("middle_hide", "Klik tengah untuk sembunyi", "Menyembunyikan island sementara. Klik ikon tray untuk memanggilnya lebih cepat."),
            Slider("middle_hide_minutes", "Lama sembunyi", "", 1.0, 60.0, 1.0, " menit"),
            Head("Animasi & notifikasi"),
            Slider("anim_ms", "Kecepatan animasi", "Durasi animasi pegas saat island membesar dan mengecil.", 120.0, 450.0, 10.0, " ms"),
            Slider("notify_seconds", "Lama notifikasi", "", 1.5, 8.0, 0.5, " s"),
            Toggle("sounds", "Suara notifikasi", "Memakai suara notifikasi Windows."),
            Toggle("music_auto_show", "Musik tampil otomatis", "Menampilkan judul lagu sebentar setiap lagu baru diputar."),
            Toggle("uniform_height", "Tinggi panel seragam", "Semua tab memakai tinggi yang sama sehingga bar tab tidak bergeser."),
        ] },
        Page { id: "dock", label: "Dock", group: "ISLAND", icon: "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z M7 16h2 M11 16h2 M15 16h2", lead: "Dock kaca di bawah layar, pengganti taskbar Windows.", preview: false, rows: vec![
            Toggle("dock_on", "Aktifkan dock", "Mematikannya langsung mengembalikan taskbar Windows."),
            Toggle("dock_hide_taskbar", "Gantikan taskbar Windows", "Taskbar disembunyikan selama dock aktif, dan otomatis kembali kalau rafLand ditutup atau berhenti mendadak."),
            Button("Ikon system tray", "Panah di ujung kanan dock membuka ikon yang tersembunyi. Ikon yang kamu pasang tetap di taskbar hanya terlihat di taskbar aslinya.", &[("dock-peek", "Tampilkan 15 detik")]),
            Seg("dock_hide", "Sembunyi otomatis", "Pintar: hanya saat jendela menutupi dock. Tidak pernah: jendela maksimal berhenti di atas dock. Sentuh tepi bawah layar untuk memanggilnya.", &[("smart", "Pintar"), ("always", "Selalu"), ("never", "Tidak pernah")]),
            Head("Ukuran"),
            Slider("dock_size", "Ukuran ikon", "Mengecil sendiri kalau aplikasinya terlalu banyak.", 32.0, 72.0, 2.0, " px"),
            Slider("dock_zoom", "Pembesaran", "Ikon membesar saat kursor lewat. 1 berarti mati.", 1.0, 2.0, 0.1, "x"),
            Slider("dock_gap", "Jarak dari bawah", "", 0.0, 24.0, 1.0, " px"),
            Head("Tampilan"),
            Seg("dock_tone", "Warna kaca", "Otomatis mengikuti mode gelap Windows.", &[("auto", "Otomatis"), ("light", "Terang"), ("dark", "Gelap")]),
            Slider("dock_clear", "Kejernihan kaca", "Makin tinggi, wallpaper makin terlihat.", 0.0, 1.0, 0.05, ""),
            Seg("dock_icons", "Bentuk ikon", "Gaya Mac menaruh semua ikon di kotak membulat yang seragam.", &[("mac", "Gaya Mac"), ("asli", "Asli")]),
            Toggle("dock_dots", "Titik aplikasi terbuka", ""),
            Toggle("dock_labels", "Nama aplikasi saat disorot", ""),
            Toggle("dock_badges", "Lencana jumlah pesan", "Untuk aplikasi yang menulis jumlahnya di judul jendela, misalnya WhatsApp."),
            Head("Isi dock"),
            Toggle("dock_start", "Tombol Start", ""),
            Toggle("dock_running", "Aplikasi terbuka yang tidak disimpan", "Muncul di sebelah kanan garis selama aplikasinya terbuka."),
            Toggle("dock_trash", "Recycle Bin", ""),
            Toggle("dock_status", "Ikon tray, Wi-Fi, suara, dan baterai", "Di ujung kanan, seperti taskbar. Klik untuk membuka pengaturan cepat Windows, scroll di atasnya untuk mengatur suara."),
            Toggle("dock_clock", "Jam dan tanggal", "Klik untuk membuka notifikasi dan kalender Windows."),
            Button("Tambah atau lepas aplikasi", "Bisa juga dengan menyeret aplikasi, file, atau folder dari Explorer atau desktop ke dock.", &[("go-apps", "Pilih aplikasi")]),
            Button("Pin dari taskbar Windows", "Pin baru masuk ke dock otomatis. Tombol ini memunculkan lagi yang pernah kamu lepas dari dock.", &[("dock-import", "Ambil semua")]),
            Note("Seret ikon untuk mengurutkan, atau tahan di atas ikon lain untuk membuat folder. Tarik ke atas untuk melepas. Klik judul folder untuk mengganti namanya.".into()),
            Head("Perilaku"),
            Toggle("dock_bounce", "Ikon memantul", "Saat aplikasi dibuka atau meminta perhatian."),
            Toggle("dock_click_min", "Klik aplikasi aktif untuk mengecilkan", "Seperti taskbar Windows. Dock Mac tidak melakukan ini."),
        ] },
        Page { id: "aplikasi", label: "Aplikasi di dock", group: "ISLAND", icon: "M5 4h5v5H5z M14 4h5v5h-5z M5 13h5v5H5z M16.5 13v5 M14 15.5h5", lead: "Pilih aplikasi yang selalu ada di dock. Aplikasi yang kamu pin ke taskbar Windows masuk sendiri.", preview: false, rows: vec![] },
        Page { id: "robot", label: "Karakter", group: "ISLAND", icon: "M8 7h8a4 4 0 0 1 4 4v4a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4v-4a4 4 0 0 1 4-4z M9 12v2 M15 12v2 M12 3v4", lead: "Pilih teman di island, aksesorisnya, dan ekspresinya.", preview: true, rows: vec![
            Step("mascot-hidden"),
            Choice("mascot", "Karakter", "", &[("robot", "Robot"), ("mata", "Mata saja"), ("kucing", "Kucing"), ("rubah", "Rubah"), ("panda", "Panda"), ("kelinci", "Kelinci"), ("kodok", "Kodok"), ("hantu", "Hantu"), ("astronot", "Astronot")]),
            Choice("accessory", "Aksesoris", "", &[("none", "Tanpa"), ("glasses", "Kacamata"), ("sunglasses", "Kacamata hitam"), ("cap", "Topi"), ("headphone", "Headphone"), ("crown", "Mahkota"), ("bow", "Pita"), ("santa", "Topi Santa")]),
            Colors("eye_color", "Warna mata", "Untuk Robot, Mata saja, dan Astronot. Merah dan hijau disimpan untuk ekspresi baterai."),
            Seg("eye_motion", "Gerak mata", "Santai melirik sendiri sesekali; Ikut kursor mengikuti arah mouse.", &[("relax", "Santai"), ("follow", "Ikut kursor")]),
            Head("Kapan tampil"),
            Seg("idle", "Isi island saat diam", "", &[("clock-battery", "Jam + Baterai"), ("clock-robot", "Jam + Karakter"), ("robot", "Karakter saja")]),
            Toggle("robot_on_idle", "Tampil saat laptop tidak disentuh", "Untuk isi Jam + Baterai: berganti menjadi Jam + Karakter ketika kamu diam."),
            Slider("robot_idle_seconds", "Muncul setelah", "", 10.0, 300.0, 5.0, " detik"),
            Head("Ekspresi"),
            Toggle("battery_expression", "Ekspresi baterai", "Marah merah di 10–20%, berkedip merah di bawah 10%, senyum hijau saat penuh atau charger dipasang."),
            Toggle("robot_holds", "Memegang barang", "Ikon kamera, mikrofon, atau charger saat perangkat itu dipakai."),
            Toggle("sleepy_at_night", "Mengantuk di malam hari", "Mata menyipit antara pukul 23.00 dan 05.00."),
        ] },
        Page { id: "kontrol", label: "Kontrol & baterai", group: "FITUR", icon: "M4 21v-7 M4 10V3 M12 21v-9 M12 8V3 M20 21v-5 M20 12V3 M1 14h6 M9 8h6 M17 16h6", lead: "Panel kontrol di island dan animasi baterai.", preview: false, rows: vec![
            Button("Panel kontrol", "Kecerahan, suara, Wi-Fi, Bluetooth, hotspot, mikrofon, dan mode gelap. Ada di tab Kontrol pada island dan di menu tray.", &[("control", "Buka panel")]),
            Head("Animasi baterai"),
            Toggle("battery_anim", "Animasi baterai", "Island membesar saat baterai lemah, saat charger dipasang, dan saat baterai penuh."),
            Slider("battery_low", "Peringatan baterai lemah", "Diingatkan lagi di 10% dan 5%.", 10.0, 50.0, 5.0, "%"),
            Button("Coba animasi", "Menampilkan contohnya di island tanpa mencabut atau memasang charger.", &[("bat-low", "Lemah"), ("bat-charge", "Mengisi"), ("bat-full", "Penuh")]),
        ] },
        Page { id: "musik", label: "Musik & lirik", group: "FITUR", icon: "M9 18V5l12-2v13 M3 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0 M15 16a3 3 0 1 0 6 0a3 3 0 1 0-6 0", lead: "Lirik tersinkronisasi dan gestur pemutar.", preview: false, rows: vec![
            Toggle("show_lyrics", "Tampilkan lirik", "Lirik bergulir mengikuti lagu di tab Musik."),
            Slider("lyric_px", "Ukuran lirik", "Di tab Musik.", 13.0, 26.0, 1.0, " px"),
            Toggle("lyric_anim", "Animasi lirik", "Di panel dan di pil. Mati saat mode hemat daya."),
            Seg("lyric_style", "Gaya animasi", "Karaoke: huruf menyala satu per satu mengikuti lagu. Per baris: satu baris langsung menyala.", &[("sweep", "Karaoke"), ("scroll", "Per baris")]),
            Toggle("lyrics_in_pill", "Lirik di Dynamic Island", "Baris lirik yang sedang dinyanyikan tampil di pil island saat lagu diputar. Pil melebar mengikuti panjang baris."),
            Toggle("lyrics_online", "Cari lirik online", "Judul dan artis lagu dikirim ke LRCLIB (lrclib.net) untuk mengambil lirik."),
            Slider("lyric_offset", "Geser waktu lirik", "Geser ke kanan jika lirik terlambat, ke kiri jika terlalu cepat.", -3.0, 3.0, 0.1, " s"),
            Note("Gestur: scroll di atas pil mengatur volume · klik dua kali pil memutar/menjeda · klik bar progress untuk lompat · klik baris lirik untuk lompat ke detiknya.".into()),
        ] },
        Page { id: "kesehatan", label: "Kesehatan", group: "FITUR", icon: "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0", lead: "Pengingat istirahat mata dan minum.", preview: false, rows: vec![
            Seg("eye_interval", "Pengingat istirahat mata", "Aturan 20-20-20: lihat sejauh 6 meter selama 20 detik.", &[("0", "Mati"), ("20", "20 mnt"), ("30", "30 mnt"), ("45", "45 mnt"), ("60", "60 mnt")]),
            Toggle("eye_alarm", "Bunyi pengingat mata", ""),
            Toggle("water_on", "Pengingat minum", "Mengingatkan secara berkala di antara jam mulai dan selesai."),
            Slider("water_target", "Target minum harian", "", 0.5, 5.0, 0.25, " L"),
            Slider("water_every", "Ingatkan setiap", "", 15.0, 180.0, 15.0, " menit"),
            Toggle("water_sound", "Bunyi pengingat minum", ""),
        ] },
        Page { id: "lokasi", label: "Lokasi & sholat", group: "FITUR", icon: "M12 21s-7-6.2-7-11.5A7 7 0 0 1 19 9.5C19 14.8 12 21 12 21z M9.5 9.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0", lead: "Dipakai untuk jadwal sholat, kalender, dan cuaca.", preview: false, rows: vec![
            Choice("city_pick", "Pilih kota cepat", "Mengisi nama kota dan koordinat sekaligus.", &[("Bogor|-6.5971|106.806", "Bogor"), ("Jakarta|-6.2088|106.8456", "Jakarta"), ("Bandung|-6.9175|107.6191", "Bandung"), ("Surabaya|-7.2575|112.7521", "Surabaya"), ("Yogyakarta|-7.7956|110.3695", "Yogyakarta"), ("Semarang|-6.9667|110.4167", "Semarang"), ("Medan|3.5952|98.6722", "Medan"), ("Makassar|-5.1477|119.4327", "Makassar"), ("Denpasar|-8.6705|115.2126", "Denpasar"), ("Palembang|-2.9761|104.7754", "Palembang")]),
            Text("city", "Nama kota", "Ditampilkan di modul Hari ini."),
            Text("lat", "Lintang (latitude)", "Contoh Bogor: -6.5971"),
            Text("lon", "Bujur (longitude)", "Contoh Bogor: 106.806"),
            Head("Sholat"),
            Seg("prayer_method", "Metode perhitungan", "Kemenag: Subuh 20°, Isya 18°.", &[("kemenag", "Kemenag RI"), ("mwl", "MWL"), ("isna", "ISNA"), ("umm", "Umm al-Qura")]),
            Toggle("asr_hanafi", "Ashar mazhab Hanafi", "Bayangan dua kali tinggi benda. Bawaan: Syafi'i."),
            Slider("ihtiyat", "Ihtiyat (waktu pengaman)", "", 0.0, 5.0, 1.0, " menit"),
            Toggle("prayer_notify", "Notifikasi waktu sholat", "Island menampilkan pengingat tepat saat masuk waktu."),
            Head("Cuaca"),
            Toggle("weather_online", "Cuaca online", "Koordinat dikirim ke Open-Meteo (open-meteo.com) setiap 20 menit."),
            Seg("temp_unit", "Satuan suhu", "", &[("c", "°C"), ("f", "°F")]),
        ] },
        Page { id: "lainnya", label: "Shelf & tangkap", group: "FITUR", icon: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", lead: "Riwayat clipboard, tangkapan layar, dan wallpaper.", preview: false, rows: vec![
            Toggle("clipboard_history", "Riwayat clipboard", "Teks yang kamu salin disimpan di perangkat ini dan tampil di Shelf › Clipboard."),
            Slider("clipboard_size", "Jumlah riwayat clipboard", "", 3.0, 50.0, 1.0, " item"),
            Button("Hapus riwayat clipboard", "Menghapus semua teks yang tersimpan.", &[("clip-clear", "Hapus")]),
            Text("shot_folder", "Folder tangkapan layar", "Kosongkan untuk memakai Gambar\\rafLand."),
            Toggle("shot_copy", "Salin tangkapan ke clipboard", ""),
            Seg("wallpaper_source", "Sumber wallpaper", "Dipakai di tab Gaya.", &[("rafland", "rafLand"), ("folder", "Folder"), ("bing", "Bing")]),
            Text("wallpaper_folder", "Folder wallpaper", "Dipakai saat sumber Folder dipilih."),
        ] },
        Page { id: "ai", label: "Izin AI", group: "FITUR", icon: "M4 17l6-6-6-6 M12 19h8", lead: "Setujui atau tolak permintaan izin dari AI coding langsung di island, tanpa pindah jendela.", preview: false, rows: vec![
            Head("Sambungkan Claude Code"),
            Step("ai-island"), Step("ai-link"), Step("ai-try"), Step("ai-use"),
            Head("Sambungkan Codex (kalau kamu memakainya)"),
            Step("cx-link"), Step("cx-trust"), Step("cx-try"),
            Head("Permintaan dari mana saja"),
            Toggle("ai_vscode", "VS Code", "Ekstensi dan terminal di dalam VS Code."),
            Toggle("ai_terminal", "Terminal", "PowerShell, Windows Terminal, dan lainnya."),
            Toggle("ai_desktop", "Aplikasi Claude desktop", "Tab Code di aplikasi Claude."),
            Head("Saat ada permintaan"),
            Slider("ai_timeout", "Waktu tunggu di island", "Setelah itu, kamu menjawab lewat prompt biasa di aplikasi AI-nya.", 10.0, 110.0, 5.0, " dtk"),
            Toggle("ai_sound", "Bunyi saat ada permintaan", ""),
            Toggle("ai_done_notify", "Beri tahu saat AI selesai", "Juga saat AI menunggu jawabanmu."),
            Toggle("ai_history", "Simpan riwayat", "Setiap permintaan dan keputusanmu, hanya di perangkat ini."),
            Slider("ai_history_days", "Simpan riwayat selama", "", 1.0, 365.0, 1.0, " hari"),
            Note("rafLand tidak pernah menyetujui sendiri. Kalau tidak dijawab atau rafLand tidak berjalan, prompt biasa di aplikasi AI tetap muncul.".into()),
        ] },
        Page { id: "riwayat", label: "Riwayat AI", group: "FITUR", icon: "M3 12a9 9 0 1 0 3-6.7L3 8 M3 3v5h5 M12 7v5l3 2", lead: "Semua permintaan izin dari AI, terbaru di atas.", preview: false, rows: vec![] },
    ]
}

/// Colours of the icon tile in the sidebar.
fn tile(id: &str) -> (u32, u32) {
    match id {
        "umum" => (0x9CA3AF, 0x6B7280), "tentang" => (0x60A5FA, 0x2563EB), "tampilan" => (0xA78BFA, 0x7C3AED), "perilaku" => (0x34D399, 0x059669),
        "dock" => (0x38BDF8, 0x0284C7), "aplikasi" => (0x818CF8, 0x4F46E5), "robot" => (0xFB923C, 0xEA580C), "kontrol" => (0x94A3B8, 0x475569),
        "musik" => (0xF472B6, 0xDB2777), "kesehatan" => (0xFB7185, 0xE11D48), "lokasi" => (0x4ADE80, 0x16A34A), "lainnya" => (0xFBBF24, 0xD97706),
        "ai" => (0xE08B6A, 0xC2552F), _ => (0x2DD4BF, 0x0F766E),
    }
}
fn col(c: u32) -> slint::Color { slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8 & 255) as u8, (c & 255) as u8) }
const SKIN_COLORS: [(&str, u32, u32); 8] = [("klasik", 0x0C0D10, 0x1b1e26), ("aurora", 0x1c3566, 0x0d1d3a), ("kaca", 0x4c5164, 0x262934), ("matcha", 0x3f6442, 0x2a452d),
    ("senja", 0x5b21b6, 0xc2410c), ("neon", 0x08080c, 0x5a0f68), ("sakura", 0x9a3a69, 0x6b2347), ("laut", 0x0e4c91, 0x0a2f5a)];

/// Result of the last "Uji sekarang" per agent.
static TRIED: std::sync::Mutex<[Option<Result<Option<bool>, String>>; 2]> = std::sync::Mutex::new([None, None]);
static TRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Update found by "Cek sekarang": (version, installer url, release page).
static UPDATE: std::sync::Mutex<Option<(String, String, String)>> = std::sync::Mutex::new(None);

/// Shows a toast that hides after a few seconds; a newer toast restarts the timer
/// so an old timer never wipes a newer message.
static TOAST_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn show_toast(ui: &SettingsWindow, msg: &str) {
    let gen = TOAST_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    ui.set_toast(msg.into());
    let w = ui.as_weak();
    let secs = 3.5 + msg.chars().count() as f32 / 40.0;
    slint::Timer::single_shot(std::time::Duration::from_secs_f32(secs), move || {
        if TOAST_GEN.load(std::sync::atomic::Ordering::SeqCst) == gen { if let Some(u) = w.upgrade() { u.set_toast(SharedString::new()); } }
    });
}

struct SApp { ui: SettingsWindow, s: RefCell<Settings>, page: RefCell<String>, query: RefCell<String>, filter: RefCell<String>, apps: RefCell<Option<Vec<AppRow>>>, find: RefCell<String> }
/// Installed app and its 64 px icon (premultiplied).
type Pixels = slint::SharedPixelBuffer<slint::Rgba8Pixel>;
struct AppRow { pin: Pin, img: Option<slint::Image> }

pub fn run(page: &str) {
    // one settings window at a time: focus the existing one
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::*;
        if let Ok(h) = FindWindowW(None, windows::core::w!("Pengaturan rafLand")) {
            if !h.is_invalid() {
                if page.is_empty() { let _ = ShowWindow(h, SW_RESTORE); let _ = SetForegroundWindow(h); return; }
                // asked for a certain page: replace the open window
                let _ = PostMessageW(h, WM_CLOSE, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(0));
                for _ in 0..40 { if !IsWindow(h).as_bool() { break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
            }
        }
    }
    let app = open(page);
    glass_frame();
    // what the agents do is not our doing: keep the steps up to date
    let last = RefCell::new(String::new());
    let watch = slint::Timer::default();
    let a = app.clone();
    watch.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(2), move || {
        if *a.page.borrow() != "ai" || !a.query.borrow().is_empty() { return; }
        let now = format!("{:?}{:?}{:?}{:?}", ai::link(Agent::Claude), ai::link(Agent::Codex), ai::seen(Agent::Claude), ai::seen(Agent::Codex));
        if !last.borrow().is_empty() && *last.borrow() != now { a.render(); }
        *last.borrow_mut() = now;
    });
    let _ = app.ui.run();
}

/// Dark title bar in the colour of the window.
fn glass_frame() {
    slint::Timer::single_shot(std::time::Duration::from_millis(30), || unsafe {
        use windows::Win32::Graphics::Dwm::*;
        let Ok(h) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(None, windows::core::w!("Pengaturan rafLand")) else { return };
        let (dark, caption) = (1u32, 0x00241A14u32); // BGR
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &caption as *const _ as _, 4);
    });
}

/// Blurred, dimmed wallpaper behind the glass and a small sharp one for the preview.
pub fn backdrop() -> (image::RgbaImage, image::RgbaImage) {
    let desk = image::open(crate::sys::wallpaper_path()).ok().map(|i| i.thumbnail(800, 800).to_rgba8())
        .or_else(|| std::fs::read(crate::sys::wallpaper_path()).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.thumbnail(800, 800).to_rgba8()))
        .unwrap_or_else(crate::wall::fallback);
    let small = image::imageops::thumbnail(&desk, 200, (200 * desk.height() / desk.width().max(1)).max(1));
    let mut b = image::imageops::resize(&image::imageops::fast_blur(&small, 9.0), 800, 800 * small.height() / small.width(), image::imageops::FilterType::Triangle);
    for p in b.pixels_mut() {
        let c = [p[0] as f32, p[1] as f32, p[2] as f32];
        let m = (c[0] + c[1] + c[2]) / 3.0;
        // white text has to stay readable on every wallpaper: more colour, and never brighter than this
        let v = c.map(|x| (m + (x - m) * 1.45).clamp(0.0, 255.0));
        let l = 0.3 * v[0] + 0.59 * v[1] + 0.11 * v[2];
        let k = (0.52f32).min(78.0 / l.max(1.0));
        for (i, base) in [14.0, 17.0, 27.0].into_iter().enumerate() { p[i] = (v[i] * k + base * 0.6).min(255.0) as u8; }
    }
    (b, desk)
}

/// Draws every page into a PNG without showing a window on screen.
#[cfg(debug_assertions)]
pub fn shots(dir: &str, only: &str) {
    let app = open("");
    let (dir, only) = (dir.to_string(), only.to_string());
    app.ui.window().set_position(slint::PhysicalPosition::new(-6000, -6000));
    // pages by id; "!name" presses that button, "?text" searches
    let ids: Vec<String> = if only.is_empty() { pages().iter().map(|p| p.id.to_string()).collect() } else { only.split(',').map(str::to_string).collect() };
    let (a, n) = (app.clone(), std::cell::Cell::new(0));
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(700), move || {
        let i = n.get(); n.set(i + 1);
        let Some(id) = ids.get(i / 2) else { std::process::exit(0) };
        if i % 2 == 0 {
            match id.split_at(1) { ("!", c) => a.ui.invoke_action(c.into()), ("?", q) => { a.ui.set_query(q.into()); a.ui.invoke_search(q.into()); } _ => a.ui.invoke_go(id.into()) }
        } else if let Ok(b) = a.ui.window().take_snapshot() { let _ = image::save_buffer(format!("{dir}/{}{}.png", i / 2, id.replace(['!', '?'], "_")), b.as_bytes(), b.width(), b.height(), image::ExtendedColorType::Rgba8); }
        else { println!("no snapshot"); }
    });
    let _ = app.ui.run();
}

fn open(page: &str) -> Rc<SApp> {
    std::env::set_var("SLINT_BACKEND", "winit-software");
    let ui = SettingsWindow::new().unwrap();
    let app = Rc::new(SApp { ui, s: RefCell::new(settings::load_settings()), page: RefCell::new(if page.is_empty() { "tampilan".into() } else { page.into() }),
        query: RefCell::new(String::new()), filter: RefCell::new("semua".into()), apps: RefCell::new(None), find: RefCell::new(String::new()) });
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(&app));
    let nav: Vec<NavItem> = pages().iter().map(|p| NavItem { id: p.id.into(), label: p.label.into(), group: p.group.into(), icon: p.icon.into(), c1: col(tile(p.id).0), c2: col(tile(p.id).1) }).collect();
    app.ui.set_nav(ModelRc::new(VecModel::from(nav)));
    app.render();

    let a = app.clone(); app.ui.on_go(move |p| { *a.page.borrow_mut() = p.to_string(); *a.query.borrow_mut() = String::new(); a.render(); });
    let a = app.clone(); app.ui.on_search(move |q| { *a.query.borrow_mut() = q.to_string(); a.render(); });
    let a = app.clone(); app.ui.on_set_bool(move |k, v| a.set(&k, serde_json::Value::Bool(v)));
    let a = app.clone(); app.ui.on_set_num(move |k, v| { let v = (v as f64 * 1000.0).round() / 1000.0; a.set(&k, serde_json::json!(v)); });
    let a = app.clone(); app.ui.on_set_str(move |k, v| a.set_str(&k, &v));
    let a = app.clone(); app.ui.on_action(move |c| a.action(&c));
    let a = app.clone(); app.ui.on_hist_filter_set(move |f| { *a.filter.borrow_mut() = f.to_string(); a.render(); });
    let a = app.clone(); app.ui.on_apps_search(move |q| { *a.find.borrow_mut() = q.to_lowercase(); a.show_apps(); });
    let a = app.clone(); app.ui.on_app_toggle(move |k| a.toggle_app(&k));
    std::thread::spawn(|| {
        let (bg, desk) = backdrop();
        with_app(move |a| { a.ui.set_bg(crate::sys::to_slint(&bg)); a.ui.set_desk(crate::sys::to_slint(&desk)); });
    });
    app
}

thread_local! { static APP: RefCell<std::rc::Weak<SApp>> = const { RefCell::new(std::rc::Weak::new()) }; }
/// Runs on the UI thread with the open settings window.
fn with_app(f: impl FnOnce(&SApp) + Send + 'static) { let _ = slint::invoke_from_event_loop(move || APP.with(|a| if let Some(a) = a.borrow().upgrade() { f(&a) })); }

impl SApp {
    /// Reads the installed apps in the background, then their icons a few at a time.
    fn load_apps(&self) {
        if self.apps.borrow().is_some() { return self.show_apps(); }
        *self.apps.borrow_mut() = Some(vec![]);
        self.ui.set_apps_note("Membaca daftar aplikasi…".into());
        std::thread::spawn(|| {
            unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
            let list = dock_apps::installed();
            let l = list.clone();
            with_app(move |a| { *a.apps.borrow_mut() = Some(l.into_iter().map(|pin| AppRow { pin, img: None }).collect()); a.show_apps(); });
            for part in list.chunks(12) {
                let got: Vec<(String, Pixels)> = part.iter().filter_map(|p| dock_apps::icon(&p.key, &p.path, true).map(|i| {
                    let n = (dock_apps::ICON / 2) as u32;
                    let mut b = Pixels::new(n, n);
                    for (o, p) in b.make_mut_slice().iter_mut().zip(&i.small) { *o = slint::Rgba8Pixel { r: (p >> 16) as u8, g: (p >> 8) as u8, b: *p as u8, a: (p >> 24) as u8 }; }
                    (p.key.clone(), b)
                })).collect();
                with_app(move |a| a.set_icons(got));
            }
        });
    }
    fn set_icons(&self, got: Vec<(String, Pixels)>) {
        let model = self.ui.get_apps();
        for (key, b) in got {
            let img = slint::Image::from_rgba8_premultiplied(b);
            if let Some(r) = self.apps.borrow_mut().as_mut().and_then(|v| v.iter_mut().find(|r| r.pin.key == key)) { r.img = Some(img.clone()); }
            if let Some((i, mut row)) = model.iter().enumerate().find(|(_, r)| r.key == key) { row.img = img; row.has_img = true; model.set_row_data(i, row); }
        }
    }
    fn show_apps(&self) {
        let (pins, q) = (dock_apps::load_pins(), self.find.borrow().clone());
        let apps = self.apps.borrow();
        let Some(all) = apps.as_ref().filter(|a| !a.is_empty()) else { return };
        let mut v: Vec<SDockApp> = all.iter().filter(|r| r.pin.name.to_lowercase().contains(&q))
            .map(|r| SDockApp { key: r.pin.key.clone().into(), name: r.pin.name.clone().into(), on: dock_pins::contains(&pins, &r.pin.key), has_img: r.img.is_some(), img: r.img.clone().unwrap_or_default() }).collect();
        v.sort_by_key(|r| !r.on); // the ones in the dock first
        self.ui.set_apps_note(if v.is_empty() { "Tidak ada aplikasi dengan nama itu.".into() } else { format!("{} aplikasi, {} di dock", v.len(), v.iter().filter(|r| r.on).count()).into() });
        self.ui.set_apps(ModelRc::new(VecModel::from(v)));
    }
    /// The dock notices the changed file within a second.
    fn toggle_app(&self, key: &str) {
        let Some(pin) = self.apps.borrow().as_ref().and_then(|v| v.iter().find(|r| r.pin.key == key).map(|r| r.pin.clone())) else { return };
        let mut pins = dock_apps::load_pins();
        let on = dock_pins::take(&mut pins, key).is_none();
        if on { pins.push(pin.clone()); }
        dock_apps::save_pins(&pins);
        let model = self.ui.get_apps();
        if let Some((i, mut r)) = model.iter().enumerate().find(|(_, r)| r.key == key) { r.on = on; model.set_row_data(i, r); }
        self.toast(&if on { format!("{} ditambahkan ke dock.", pin.name) } else { format!("{} dilepas dari dock.", pin.name) });
    }
    fn toast(&self, msg: &str) { show_toast(&self.ui, msg); }
    fn save(&self) { settings::save_settings(&self.s.borrow()); }
    fn set(&self, key: &str, v: serde_json::Value) {
        let before = self.s.borrow().clone();
        self.s.borrow_mut().set(key, v);
        let after = self.s.borrow().clone();
        if key == "autostart" { crate::sys::set_autostart(after.autostart); }
        if key == "visibility" && after.visibility != "hidden" && before.visibility == "hidden" { crate::ai::send_command("open"); }
        self.save();
        self.render();
    }
    fn connect(&self, agent: Agent, on: bool) {
        match if on { ai::install(agent) } else { ai::uninstall(agent) } {
            Ok(()) => {
                TRIED.lock().unwrap()[agent as usize] = None;
                self.set(if agent == Agent::Claude { "ai_claude" } else { "ai_codex" }, on.into());
                self.toast(&match (on, agent) {
                    (false, _) => format!("{} diputus dari rafLand.", agent.name()),
                    (true, Agent::Claude) => "Tersambung. Lanjut ke langkah 3: Uji sekarang.".to_string(),
                    (true, Agent::Codex) => "Tersambung. Sekarang setujui hook-nya di Codex.".to_string(),
                });
            }
            Err(e) => self.toast(&format!("Gagal menyambungkan {}: {e}", agent.name())),
        }
    }
    /// Sends an example request through the same path the agent uses.
    fn try_agent(&self, agent: Agent) {
        use std::sync::atomic::Ordering::SeqCst;
        if TRYING.swap(true, SeqCst) { return; }
        TRIED.lock().unwrap()[agent as usize] = None;
        self.render();
        self.toast("Lihat island di atas layar, lalu klik Setujui atau Tolak.");
        std::thread::spawn(move || {
            let r = ai::try_link(agent);
            TRYING.store(false, SeqCst);
            let msg = match &r {
                Ok(Some(_)) => "Uji berhasil. Jawabanmu sampai ke rafLand dan kembali.".to_string(),
                Ok(None) => "Tidak ada jawaban yang kembali. Pastikan rafLand berjalan, lalu coba lagi.".to_string(),
                Err(e) => format!("Uji gagal: {e}"),
            };
            TRIED.lock().unwrap()[agent as usize] = Some(r);
            with_app(move |a| { a.render(); a.toast(&msg); });
        });
    }
    /// (state, title, explanation, buttons) of a setup step; None hides it.
    fn step(&self, key: &str) -> Option<(i32, i32, String, String, Vec<(&'static str, &'static str)>)> {
        let s = self.s.borrow();
        let linked = |a: Agent, on: bool| on && ai::link(a) == Link::Ok;
        let tried = |a: Agent| TRIED.lock().unwrap()[a as usize].clone();
        let busy = TRYING.load(std::sync::atomic::Ordering::SeqCst);
        let link_step = |n: i32, a: Agent, on: bool, add: &'static str, del: &'static str| {
            let (st, text, b): (i32, String, Vec<_>) = match ai::link(a) {
                Link::Ok if on => (1, format!("Tersambung lewat {}.", a.config_path()), vec![(del, "Putuskan")]),
                Link::Ok | Link::OtherExe => (2, "Sambungan lama perlu diperbarui.".into(), vec![(add, "Perbaiki"), (del, "Putuskan")]),
                Link::HooksOff => (2, format!("Semua hook dimatikan di {} (disableAllHooks). Hapus baris itu supaya izin bisa muncul di island.", a.config_path()), vec![(del, "Putuskan")]),
                Link::Broken => (2, format!("{} rusak, jadi tidak diubah. Perbaiki isi file itu dulu.", a.config_path()), vec![]),
                Link::Missing => (0, if a.present() { format!("Cukup sekali klik. rafLand menambahkan hook ke pengaturan {} dan menyimpan salinan aslinya.", a.name()) } else { format!("{} belum ditemukan di laptop ini. Kalau baru dipasang, buka dulu sekali.", a.name()) }, vec![(add, "Sambungkan")]),
            };
            Some((n, st, format!("Sambungkan ke {}", a.name()), text, b))
        };
        let try_step = |n: i32, a: Agent, on: bool, act: &'static str| {
            let (st, text) = match tried(a) {
                _ if busy => (0, "Menunggu jawabanmu di island…"),
                Some(Ok(Some(_))) => (1, "Berhasil. Contoh permintaan muncul dan jawabanmu diterima."),
                Some(_) => (2, "Jawaban tidak kembali. Pastikan rafLand berjalan, lalu coba lagi."),
                None => (0, "Contoh permintaan muncul di island. Klik Setujui atau Tolak; tidak ada perintah yang dijalankan."),
            };
            Some((n, st, "Uji sambungan".to_string(), text.to_string(), if busy || !linked(a, on) { vec![] } else { vec![(act, if st == 1 { "Uji lagi" } else { "Uji sekarang" })] }))
        };
        match key {
            "mascot-hidden" => if s.idle == "clock-battery" { Some((0, 2, "Karakter belum selalu tampil di island".into(),
                if s.robot_on_idle { format!("Island sekarang berisi Jam + Baterai, jadi karakter dan aksesorisnya baru muncul setelah laptop diam {} detik.", s.robot_idle_seconds as i32) } else { "Island sekarang berisi Jam + Baterai, jadi karakter dan aksesorisnya tidak terlihat.".into() },
                vec![("mascot-show", "Tampilkan sekarang")])) } else { None },
            "ai-island" => {
                let up = ai::send_command("ping");
                Some((1, if up { 1 } else { 2 }, "rafLand berjalan".into(), if up { "Island siap menerima permintaan izin.".into() } else { "Island tidak menjawab. Buka rafLand dari menu Start, lalu kembali ke sini.".into() }, vec![]))
            }
            "ai-link" => link_step(2, Agent::Claude, s.ai_claude, "ai-on", "ai-off"),
            "ai-try" => try_step(3, Agent::Claude, s.ai_claude, "ai-try"),
            "ai-use" => {
                let seen = ai::seen(Agent::Claude).filter(|_| linked(Agent::Claude, s.ai_claude));
                let how = "Mulai sesi baru di Claude Code dan pakai mode izin biasa. Di mode Auto atau Bypass, Claude jarang atau tidak pernah bertanya, jadi tidak ada yang muncul di island. Coba minta: \u{201c}buat file halo.txt\u{201d}.";
                Some((4, seen.is_some() as i32, "Pakai di Claude Code".into(), match seen { Some((t, src)) => format!("Terakhir terhubung {} dari {src}. {how}", ai::fmt_ts(t)), None => how.into() }, vec![]))
            }
            "cx-link" => link_step(1, Agent::Codex, s.ai_codex, "cx-on", "cx-off"),
            "cx-trust" => {
                let seen = ai::seen(Agent::Codex).filter(|_| linked(Agent::Codex, s.ai_codex));
                Some((2, seen.is_some() as i32, "Setujui hook di Codex".into(), match seen { Some((t, src)) => format!("Terakhir terhubung {} dari {src}.", ai::fmt_ts(t)),
                    None => "Codex menahan hook baru sampai kamu menyetujuinya. Buka Codex di terminal, ketik /hooks, lalu percayai hook rafLand.".into() }, vec![]))
            }
            "cx-try" => try_step(3, Agent::Codex, s.ai_codex, "cx-try"),
            _ => None,
        }
    }
    fn set_str(&self, key: &str, v: &str) {
        match key {
            "city_pick" => {
                let p: Vec<&str> = v.split('|').collect();
                if p.len() == 3 {
                    { let mut s = self.s.borrow_mut(); s.city = p[0].into(); s.lat = p[1].parse().unwrap_or(s.lat); s.lon = p[2].parse().unwrap_or(s.lon); }
                    self.save(); self.render(); self.toast(&format!("Lokasi diatur ke {}", p[0]));
                }
            }
            "lat" | "lon" => match v.trim().replace(',', ".").parse::<f64>() {
                Ok(n) if (key == "lat" && n.abs() <= 90.0) || (key == "lon" && n.abs() <= 180.0) => self.set(key, serde_json::json!(n)),
                _ => { self.toast("Koordinat tidak valid. Gunakan angka desimal, misalnya -6.5971."); self.render(); }
            },
            "eye_interval" => self.set(key, serde_json::json!(v.parse::<i64>().unwrap_or(0))),
            _ => self.set(key, serde_json::Value::String(v.to_string())),
        }
    }
    fn action(&self, c: &str) {
        match c {
            "update" => {
                let repo = self.s.borrow().update_repo.clone();
                self.toast("Memeriksa pembaruan…");
                let weak = self.ui.as_weak();
                std::thread::spawn(move || {
                    let cur = env!("CARGO_PKG_VERSION");
                    let msg = match crate::net::latest_release(&repo) {
                        Ok(r) if crate::net::newer(&r.version, cur) => {
                            let m = if r.installer.is_some() { format!("Versi {} tersedia. Klik Perbarui sekarang.", r.version) } else { format!("Versi {} tersedia di {}", r.version, r.page) };
                            *UPDATE.lock().unwrap() = Some((r.version, r.installer.unwrap_or_default(), r.page));
                            m
                        }
                        Ok(r) => format!("Kamu sudah memakai versi terbaru ({cur}{}).", if r.version.is_empty() { String::new() } else { format!(", rilis terbaru {}", r.version) }),
                        Err(e) => e,
                    };
                    let _ = weak.upgrade_in_event_loop(move |ui| { show_toast(&ui, &msg); ui.invoke_action("refresh".into()); });
                });
            }
            "update-install" => {
                let Some((v, url, page)) = UPDATE.lock().unwrap().clone() else { return };
                if url.is_empty() { crate::sys::shell_open(&page); return; }
                static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if BUSY.swap(true, std::sync::atomic::Ordering::SeqCst) { return; } // a second click must not start it twice
                let ui = &self.ui;
                ui.set_dl_failed(false); ui.set_dl_progress(0.0);
                ui.set_dl_title(format!("Mengunduh rafLand {v}").into()); ui.set_dl_note("Menghubungi GitHub…".into());
                let weak = ui.as_weak();
                std::thread::spawn(move || {
                    let w = weak.clone();
                    let mb = |n: usize| format!("{:.1}", n as f64 / 1e6).replace('.', ",");
                    let r = crate::net::download_installer(&url, &v, &move |n, all| {
                        let t = if all > 0 { format!("{} dari {} MB. Biarkan jendela ini terbuka.", mb(n), mb(all)) } else { format!("{} MB terunduh", mb(n)) };
                        let _ = w.upgrade_in_event_loop(move |ui| { ui.set_dl_progress(if all > 0 { n as f32 / all as f32 } else { 0.0 }); ui.set_dl_note(t.into()); });
                    });
                    // the setup window takes over from here and starts rafLand again
                    let r = r.and_then(|p| std::process::Command::new(p).arg("/UPDATE").spawn().map_err(|e| format!("Installer tidak bisa dibuka: {e}")));
                    BUSY.store(false, std::sync::atomic::Ordering::SeqCst);
                    let _ = weak.upgrade_in_event_loop(move |ui| match r {
                        Ok(_) => { ui.set_dl_progress(1.0); ui.set_dl_title("Memasang pembaruan".into()); ui.set_dl_note("rafLand akan terbuka lagi sebentar lagi.".into()); }
                        Err(e) => { ui.set_dl_failed(true); ui.set_dl_title("Pembaruan belum terunduh".into()); ui.set_dl_note(e.into()); }
                    });
                });
            }
            "dl-close" => self.ui.set_dl_title("".into()),
            "dl-page" => { self.ui.set_dl_title("".into()); if let Some((_, _, page)) = UPDATE.lock().unwrap().clone() { crate::sys::shell_open(&page); } }
            #[cfg(debug_assertions)]
            "dl-demo" => { let ui = &self.ui; ui.set_dl_title("Mengunduh rafLand 2.7.0".into()); ui.set_dl_note("3,1 dari 4,8 MB. Biarkan jendela ini terbuka.".into()); ui.set_dl_progress(0.64); }
            #[cfg(debug_assertions)]
            "dl-demo-fail" => { let ui = &self.ui; ui.set_dl_failed(true); ui.set_dl_title("Pembaruan belum terunduh".into()); ui.set_dl_note("Koneksi ke GitHub terputus terus. Coba lagi, atau unduh dari halaman rilis.".into()); }
            "refresh" => self.render(),
            "mascot-show" => { self.set("idle", "clock-robot".into()); self.toast("Karakter sekarang tampil di samping jam."); }
            "ai-on" => self.connect(Agent::Claude, true),
            "ai-off" => self.connect(Agent::Claude, false),
            "ai-try" => self.try_agent(Agent::Claude),
            "cx-on" => self.connect(Agent::Codex, true),
            "cx-off" => self.connect(Agent::Codex, false),
            "cx-try" => self.try_agent(Agent::Codex),
            "go-apps" => { *self.page.borrow_mut() = "aplikasi".into(); *self.query.borrow_mut() = String::new(); self.ui.set_query("".into()); self.render(); }
            "go-ai" => { *self.page.borrow_mut() = "ai".into(); *self.query.borrow_mut() = String::new(); self.ui.set_query("".into()); self.render(); }
            "tour" => { self.s.borrow_mut().tour_done = false; self.save(); self.toast("Tur dimulai di island."); }
            "test-notify" | "test-ai" | "control" | "dock-peek" | "dock-import" | "bat-low" | "bat-charge" | "bat-full" => { if !crate::ai::send_command(c) { self.toast("Island tidak sedang berjalan."); } }
            "export" => {
                let p = crate::sys::pictures_dir().parent().map(|p| p.join("Documents").join("rafland-cadangan.json")).unwrap_or_default();
                let p = if p.parent().map(|d| d.exists()).unwrap_or(false) { p } else { settings::dir().join("rafland-cadangan.json") };
                match std::fs::write(&p, serde_json::to_vec_pretty(&*self.s.borrow()).unwrap()) { Ok(_) => self.toast(&format!("Cadangan disimpan: {}", p.display())), Err(e) => self.toast(&e.to_string()) }
            }
            "import" => {
                let p = crate::sys::pictures_dir().parent().map(|p| p.join("Documents").join("rafland-cadangan.json")).unwrap_or_default();
                let p = if p.exists() { p } else { settings::dir().join("rafland-cadangan.json") };
                match std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok()) {
                    Some(s) => { *self.s.borrow_mut() = s; self.save(); self.render(); self.toast("Pengaturan dipulihkan."); }
                    None => self.toast(&format!("File cadangan tidak ditemukan di {}", p.display())),
                }
            }
            "reset" => {
                let (keep_ai, keep_cx) = { let s = self.s.borrow(); (s.ai_claude, s.ai_codex) };
                let mut s = Settings::default(); s.ai_claude = keep_ai; s.ai_codex = keep_cx; s.tour_done = true;
                *self.s.borrow_mut() = s; self.save(); self.render(); self.toast("Pengaturan dikembalikan ke bawaan.");
            }
            "clip-clear" => { let mut d = settings::load_data(); d.clips.clear(); settings::save_data(&d); self.toast("Riwayat clipboard dihapus."); }
            "hist-clear" => { crate::ai::hist_clear(); crate::ai::send_command("hist"); self.render(); self.toast("Riwayat AI dihapus."); }
            _ => {}
        }
    }

    fn row(&self, k: &K, page: &str) -> SRow {
        let m = self.s.borrow().to_map();
        let num = |key: &str| m.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let st = |key: &str| match m.get(key) { Some(serde_json::Value::String(s)) => s.clone(), Some(v) => v.to_string(), None => String::new() };
        let b = |key: &str| m.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
        let mut r = SRow { page: page.into(), ..Default::default() };
        let opts = |o: &[(&str, &str)]| (ModelRc::new(VecModel::from(o.iter().map(|x| SharedString::from(x.0)).collect::<Vec<_>>())), ModelRc::new(VecModel::from(o.iter().map(|x| SharedString::from(x.1)).collect::<Vec<_>>())));
        match k {
            K::Head(l) => { r.kind = "head".into(); r.label = (*l).into(); }
            K::Note(t) => { r.kind = "note".into(); r.desc = t.clone().into(); }
            K::Step(key) => if let Some((n, state, title, text, buttons)) = self.step(key) {
                r.kind = "step".into(); r.num = n as f32; r.state = state; r.label = title.into(); r.desc = text.into();
                r.on = !buttons.first().is_some_and(|b| matches!(b.0, "ai-off" | "cx-off")) && state != 1;
                let (a, bb) = opts(&buttons); r.options = a; r.labels = bb;
            },
            K::Toggle(key, l, d) => { r.kind = "toggle".into(); r.key = (*key).into(); r.label = (*l).into(); r.desc = (*d).into(); r.on = b(key); }
            K::Seg(key, l, d, o) | K::Choice(key, l, d, o) => {
                r.kind = if matches!(k, K::Seg(..)) { "seg" } else { "choice" }.into();
                r.key = (*key).into(); r.label = (*l).into(); r.desc = (*d).into();
                r.str = if *key == "city_pick" { let s = self.s.borrow(); format!("{}|{}|{}", s.city, s.lat, s.lon) } else { st(key) }.into();
                let (a, bb) = opts(o); r.options = a; r.labels = bb;
                if *key == "skin" {
                    let find = |k: &str| SKIN_COLORS.iter().find(|c| c.0 == k).unwrap();
                    r.c1 = ModelRc::new(VecModel::from(o.iter().map(|x| col(find(x.0).1)).collect::<Vec<_>>()));
                    r.c2 = ModelRc::new(VecModel::from(o.iter().map(|x| col(find(x.0).2)).collect::<Vec<_>>()));
                }
            }
            K::Slider(key, l, d, mn, mx, stp, unit) => { r.kind = "slider".into(); r.key = (*key).into(); r.label = (*l).into(); r.desc = (*d).into(); r.num = num(key); r.min = *mn; r.max = *mx; r.step = *stp; r.unit = (*unit).into(); }
            K::Colors(key, l, d) => { r.kind = "colors".into(); r.key = (*key).into(); r.label = (*l).into(); r.desc = (*d).into(); r.str = st(key).into();
                r.options = ModelRc::new(VecModel::from(["#67E8F9", "#60A5FA", "#A78BFA", "#F472B6", "#FACC15", "#FB923C", "#E2E8F0"].map(SharedString::from).to_vec())); }
            K::Text(key, l, d) => { r.kind = "text".into(); r.key = (*key).into(); r.label = (*l).into(); r.desc = (*d).into(); r.str = st(key).into(); }
            K::Button(l, d, o) => {
                r.kind = "button".into(); r.desc = (*d).into();
                r.on = false; // the update is the only thing worth a bright button
                let (a, bb) = opts(o); r.options = a; r.labels = bb;
                r.label = (*l).into();
                if *l == "__version__" {
                    r.label = format!("Versi {} (native)", env!("CARGO_PKG_VERSION")).into();
                    if let Some((v, url, _)) = UPDATE.lock().unwrap().clone() {
                        r.desc = format!("Versi {v} tersedia.").into(); r.on = true;
                        let (a, bb) = opts(&[("update", "Cek lagi")]);
                        let label = if url.is_empty() { "Buka halaman rilis".to_string() } else { format!("Perbarui ke {v}") };
                        r.options = ModelRc::new(VecModel::from(vec![SharedString::from("update-install"), a.row_data(0).unwrap()]));
                        r.labels = ModelRc::new(VecModel::from(vec![SharedString::from(label), bb.row_data(0).unwrap()]));
                    }
                }
            }
        }
        r
    }

    fn render(&self) {
        let all = pages();
        let q = self.query.borrow().to_lowercase();
        let page = self.page.borrow().clone();
        let s = self.s.borrow().clone();
        let ui = &self.ui;
        ui.set_page(page.clone().into());
        let mut rows = vec![];
        if !q.is_empty() {
            ui.set_page_title(format!("Hasil untuk “{q}”").into()); ui.set_page_lead("".into()); ui.set_show_preview(false); ui.set_history_page(false); ui.set_apps_page(false);
            for p in &all { for k in &p.rows {
                let r = self.row(k, p.label);
                if matches!(r.kind.as_str(), "" | "head" | "note" | "step") { continue; }
                let names: String = r.labels.iter().map(|l| format!(" {l}")).collect();
                if format!("{} {} {}{names}", r.label, r.desc, p.label).to_lowercase().contains(&q) { rows.push(r); }
            } }
            if "izin ai claude code codex hook setup sambungkan vs code".contains(&q) {
                rows.insert(0, self.row(&K::Button("Sambungkan Claude Code atau Codex", "Langkah menyambungkan dan menguji izin AI.", &[("go-ai", "Buka")]), "Izin AI"));
            }
            if rows.is_empty() { rows.push(SRow { kind: "note".into(), desc: "Tidak ada pengaturan yang cocok.".into(), ..Default::default() }); }
        } else {
            let p = all.iter().find(|p| p.id == page).unwrap_or(&all[2]);
            ui.set_page_title(p.label.into()); ui.set_page_lead(p.lead.into()); ui.set_show_preview(p.preview);
            ui.set_history_page(p.id == "riwayat");
            ui.set_apps_page(p.id == "aplikasi");
            if p.id == "aplikasi" { self.load_apps(); }
            rows = p.rows.iter().map(|k| self.row(k, "")).filter(|r| !r.kind.is_empty()).collect();
            if p.id == "riwayat" {
                let f = self.filter.borrow().clone();
                let hist: Vec<SHist> = crate::ai::hist_read().into_iter().filter(|h| f == "semua" || h.decision == f || (f == "lain" && h.decision != "Disetujui" && h.decision != "Ditolak"))
                    .take(500).map(|h| SHist { time: crate::ai::fmt_ts(h.ts).into(), agent: h.agent.into(), source: h.source.into(), project: h.project.into(), tool: h.tool.into(), detail: h.detail.into(), decision: h.decision.into() }).collect();
                ui.set_hist(ModelRc::new(VecModel::from(hist)));
                ui.set_hist_filter(f.into());
            }
        }
        // rows that follow each other form one card
        let card = |r: Option<&SRow>| r.is_some_and(|r| !matches!(r.kind.as_str(), "head" | "note" | "choice"));
        for i in 0..rows.len() {
            if !card(rows.get(i)) { continue; }
            let (f, l) = (i == 0 || !card(rows.get(i - 1)), !card(rows.get(i + 1)));
            rows[i].first = f; rows[i].last = l;
        }
        ui.set_rows(ModelRc::new(VecModel::from(rows)));
        // live preview
        let &(_, c1, c2) = SKIN_COLORS.iter().find(|c| c.0 == s.skin).unwrap_or(&SKIN_COLORS[2]);
        ui.set_pv_c1(col(c1)); ui.set_pv_c2(col(c2));
        ui.set_pv_notch(s.shape == "notch"); ui.set_pv_align(s.position.clone().into());
        ui.set_pv_idle(if page == "robot" && s.idle == "clock-battery" { "clock-robot".into() } else { s.idle.clone().into() });
        ui.set_pv_eye(u32::from_str_radix(s.eye_color.trim_start_matches('#'), 16).map(col).unwrap_or(col(0x60A5FA)));
        ui.set_pv_mascot(s.mascot.clone().into()); ui.set_pv_accessory(s.accessory.clone().into());
        let (_, _, _, h, mi, ..) = crate::sys::local_now();
        ui.set_pv_clock(format!("{h:02}.{mi:02}").into());
    }
}
