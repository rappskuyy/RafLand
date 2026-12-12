/* rafLand settings window */
(() => {
const $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let S = { ...RAF_DEFAULTS }, page = (location.hash || '#tampilan').slice(1), aiState = null;

const IC = {
  umum: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1"/>',
  tentang: '<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5v.01"/>',
  tampilan: '<rect x="3" y="4" width="18" height="14" rx="2"/><rect x="8" y="6" width="8" height="3" rx="1.5"/>',
  perilaku: '<path d="M4 12h4l3-8 4 16 3-8h2"/>',
  robot: '<rect x="4" y="7" width="16" height="12" rx="4"/><path d="M9 12v2M15 12v2M12 3v4"/>',
  musik: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>',
  lokasi: '<path d="M12 21s-7-6.2-7-11.5A7 7 0 0 1 19 9.5C19 14.8 12 21 12 21z"/><circle cx="12" cy="9.5" r="2.5"/>',
  ai: '<path d="M4 17l6-6-6-6M12 19h8"/>'
};
const SKINS = [['klasik', 'Klasik', 'Hitam pekat', '#0C0D10'], ['aurora', 'Aurora', 'Kaca biru, ikut warna cover', 'linear-gradient(135deg,#1e3a8a,#0e7490)'],
  ['kaca', 'Kaca', 'Transparan ringan', 'linear-gradient(135deg,#94a3b8,#cbd5e1)'], ['matcha', 'Matcha', 'Hijau teh lembut', '#4d7350'],
  ['senja', 'Senja', 'Gradasi ungu-oranye', 'linear-gradient(120deg,#6d28d9,#ea580c)'], ['neon', 'Neon', 'Tepi menyala ikut cover', '#0a0a0e;box-shadow:0 0 0 2px #e879f9'],
  ['sakura', 'Sakura', 'Merah muda', '#9d3b66'], ['laut', 'Laut', 'Biru laut dalam', '#0b3f73']];
const EYES = ['#67E8F9', '#60A5FA', '#A78BFA', '#F472B6', '#FACC15', '#FB923C', '#E2E8F0'];
const pic = inner => `<div class="pic"><div class="scr"></div>${inner}</div>`;

const PAGES = [
  { id: 'umum', grp: 'Dasar', label: 'Umum', lead: 'Bahasa, startup, dan layar tempat island tampil.', items: [
    { t: 'seg', k: 'language', label: 'Bahasa antarmuka', desc: 'Versi ini baru tersedia dalam Bahasa Indonesia; pilihan English disimpan untuk rilis berikutnya.', opts: [['id', 'Bahasa Indonesia'], ['en', 'English']] },
    { t: 'toggle', k: 'autostart', label: 'Jalankan saat Windows mulai', desc: 'rafLand terbuka otomatis setelah kamu masuk ke Windows.' },
    { t: 'seg', k: 'display', label: 'Tampilkan di', desc: 'Monitor utama, atau pindah ke monitor tempat kursor berada.', opts: [['primary', 'Monitor utama'], ['cursor', 'Ikuti kursor']] }
  ] },
  { id: 'tentang', grp: 'Dasar', label: 'Tentang', lead: 'Versi, pembaruan, tur, dan cadangan pengaturan.', items: [
    { t: 'custom', label: 'Versi 2.0.0', desc: 'rafLand · Windows Dynamic Island & Productivity Companion', html: '<button class="btn pri" data-act="update">Cek sekarang</button>' },
    { t: 'toggle', k: 'updateNotify', label: 'Beri tahu saat ada versi baru', desc: 'Memeriksa GitHub Releases paling sering 12 jam sekali.' },
    { t: 'custom', label: 'Tur pengenalan', desc: 'Panduan singkat: arahkan kursor, klik, geser, dan scroll.', html: '<button class="btn" data-act="tour">Mulai tur</button>' },
    { t: 'custom', label: 'Cadangan pengaturan', desc: 'Simpan semua pengaturan ke file JSON, atau pulihkan dari file.', html: '<button class="btn" data-act="export">Simpan cadangan</button><button class="btn" data-act="import">Pulihkan</button>' },
    { t: 'custom', label: 'Kembalikan ke bawaan', desc: 'Mengatur ulang semua pengaturan. Tugas dan isi Shelf tetap disimpan.', html: '<button class="btn" data-act="reset">Atur ulang</button>' }
  ] },
  { id: 'tampilan', grp: 'Island', label: 'Tampilan', preview: true, lead: 'Bentuk, isi, dan tema island.', items: [
    { t: 'cards', k: 'shape', label: 'Gaya island', opts: [
      ['dynamic', 'Dynamic', 'Pil melayang dengan bayangan', pic('<div class="pl"></div>')],
      ['notch', 'Notch', 'Menempel rata di tepi atas', pic('<div class="pl notch"></div>')]] },
    { t: 'cards', k: 'idle', label: 'Isi island saat idle', opts: [
      ['clock-battery', 'Jam + Baterai', '13.36 · 82%', '<div class="pic" style="background:#0C0D10"><div class="tx">13.36 &nbsp;&nbsp; 82%</div></div>'],
      ['clock-robot', 'Jam + Robot', 'Jam dengan mata robot', '<div class="pic" style="background:#0C0D10"><div class="tx" style="justify-content:start;padding-left:22px">14.30</div><div class="eye2" style="left:72%"><i style="width:6px;height:14px"></i><i style="width:6px;height:14px"></i></div></div>'],
      ['robot', 'Robot saja', 'Hanya mata robot', '<div class="pic" style="background:#0C0D10"><div class="eye2"><i></i><i></i></div></div>']] },
    { t: 'cards', k: 'skin', label: 'Tema warna', opts: SKINS.map(([v, l, d, bg]) => [v, l, d, `<div class="pic" style="background:#E7E5DE"><div class="theme-pic" style="background:${bg}"></div></div>`]) }
  ] },
  { id: 'perilaku', grp: 'Island', label: 'Perilaku', preview: true, lead: 'Kapan dan di mana island tampil, serta cara berinteraksi.', items: [
    { t: 'seg', k: 'visibility', label: 'Kapan island tampil', desc: 'Saat disembunyikan, buka lagi lewat ikon rafLand di system tray.', opts: [['always', 'Selalu tampil'], ['activity', 'Saat ada aktivitas'], ['hidden', 'Sembunyikan']] },
    { t: 'cards', k: 'position', label: 'Letak island', opts: [
      ['left', 'Kiri atas', 'Jauh dari tab browser', pic('<div class="pl l"></div>')],
      ['center', 'Tengah', 'Seperti Dynamic Island', pic('<div class="pl"></div>')],
      ['right', 'Kanan atas', 'Dekat tombol jendela', pic('<div class="pl r"></div>')]] },
    { t: 'head', label: 'Tampilkan di atas aplikasi' },
    { t: 'seg', k: 'dodge', label: 'Saat kursor mendekat', desc: 'Menyingkir otomatis mengecilkan island agar tab browser di bawahnya bisa diklik.', opts: [['always-visible', 'Selalu terlihat'], ['auto', 'Menyingkir otomatis']] },
    { t: 'cards', k: 'dodgePill', label: 'Pil jam kecil saat menyingkir', opts: [
      ['off', 'Mati', 'Island menghilang', pic('')],
      ['clock', 'Jam', '14.30', pic('<div class="pl sm"></div>')],
      ['clock-date', 'Jam + Tanggal', '14.30 · Kam 26 Nov', pic('<div class="pl sm" style="width:40%"></div>')]] },
    { t: 'head', label: 'Interaksi mouse' },
    { t: 'toggle', k: 'wheel', label: 'Roda mouse di atas island', desc: 'Mengatur volume saat tertutup, atau berpindah halaman saat panel terbuka.' },
    { t: 'toggle', k: 'middleHide', label: 'Klik tengah untuk sembunyi', desc: 'Menyembunyikan island sementara. Klik ikon tray untuk memanggilnya kembali lebih cepat.' },
    { t: 'slider', k: 'middleHideMinutes', label: 'Lama sembunyi', min: 1, max: 60, step: 1, fmt: v => v + ' menit' },
    { t: 'head', label: 'Otomatisasi' },
    { t: 'toggle', k: 'musicAutoShow', label: 'Musik tampil otomatis', desc: 'Menampilkan judul lagu sebentar setiap lagu baru diputar.' },
    { t: 'toggle', k: 'uniformHeight', label: 'Tinggi panel seragam', desc: 'Semua tab memakai tinggi yang sama sehingga bar tab tidak bergeser.' }
  ] },
  { id: 'robot', grp: 'Island', label: 'Robot', preview: true, lead: 'Warna, aksesoris, dan ekspresi asisten robot.', items: [
    { t: 'colors', k: 'eyeColor', label: 'Warna mata', desc: 'Merah dan hijau disimpan khusus untuk ekspresi baterai.', colors: EYES },
    { t: 'cards', k: 'accessory', label: 'Aksesoris', opts: [
      ['none', 'Tanpa', 'Mata saja', '<div class="pic" style="background:#0C0D10"><div class="eye2"><i></i><i></i></div></div>'],
      ['glasses', 'Kacamata', 'Bingkai tipis putih', '<div class="pic" style="background:#0C0D10"><div class="eye2"><i style="outline:2px solid #fff;outline-offset:5px;border-radius:50%"></i><i style="outline:2px solid #fff;outline-offset:5px;border-radius:50%"></i></div></div>'],
      ['cap', 'Topi', 'Cap kasual merah koral', '<div class="pic" style="background:#0C0D10"><div style="position:absolute;left:50%;top:10px;transform:translateX(-50%);width:54px;height:20px;border-radius:30px 30px 4px 4px;background:#F87171"></div><div class="eye2" style="top:62%"><i></i><i></i></div></div>'],
      ['headphone', 'Headphone', 'Band dan earcup putih', '<div class="pic" style="background:#0C0D10"><div style="position:absolute;left:50%;top:12px;transform:translateX(-50%);width:66px;height:46px;border:5px solid #F1F5F9;border-bottom:0;border-radius:40px 40px 0 0"></div><div class="eye2"><i></i><i></i></div></div>']] },
    { t: 'seg', k: 'eyeMotion', label: 'Gerak mata', desc: 'Santai melirik sendiri sesekali; Ikut kursor mengikuti arah mouse di layar.', opts: [['relax', 'Santai'], ['follow', 'Ikut kursor']] },
    { t: 'head', label: 'Pemicu & ekspresi' },
    { t: 'toggle', k: 'robotOnIdle', label: 'Tampilkan robot saat laptop tidak disentuh', desc: 'Mengganti isi Jam + Baterai menjadi Jam + Robot ketika kamu diam.' },
    { t: 'slider', k: 'robotIdleSeconds', label: 'Muncul setelah', min: 10, max: 300, step: 5, fmt: v => v + ' detik' },
    { t: 'toggle', k: 'batteryExpression', label: 'Ekspresi baterai', desc: 'Marah merah di 10–20%, berkedip merah di bawah 10%, senyum hijau saat penuh atau charger dipasang.' },
    { t: 'toggle', k: 'robotHolds', label: 'Robot memegang barang', desc: 'Menampilkan ikon kamera, mikrofon, atau charger saat perangkat itu sedang dipakai.' }
  ] },
  { id: 'musik', grp: 'Fitur', label: 'Musik & lirik', lead: 'Lirik tersinkronisasi dan gestur pemutar.', items: [
    { t: 'toggle', k: 'lyricsOnline', label: 'Cari lirik online', desc: 'Judul dan artis lagu dikirim ke LRCLIB (lrclib.net) untuk mengambil lirik tersinkronisasi.' },
    { t: 'slider', k: 'lyricOffset', label: 'Geser waktu lirik', desc: 'Geser ke kanan jika lirik terlambat, ke kiri jika terlalu cepat.', min: -3, max: 3, step: 0.1, fmt: v => (v > 0 ? '+' : '') + (+v).toFixed(1).replace('.', ',') + ' s', ends: ['Lebih lambat', 'Lebih awal'] },
    { t: 'custom-block', label: 'Gestur', html: `<div class="gest">
      <div><b>Scroll</b><span>Volume saat tertutup, pindah tab saat terbuka</span></div>
      <div><b>Klik dua kali</b><span>Putar atau jeda lagu dari pil island</span></div>
      <div><b>Klik / geser bar progress</b><span>Lompat ke bagian lagu</span></div>
      <div><b>Klik baris lirik</b><span>Lompat ke detik lirik itu</span></div></div>` }
  ] },
  { id: 'lokasi', grp: 'Fitur', label: 'Lokasi & cuaca', lead: 'Dipakai untuk jadwal sholat, kalender, dan cuaca.', items: [
    { t: 'text', k: 'city', label: 'Nama kota', desc: 'Ditampilkan di modul Hari ini.' },
    { t: 'num', k: 'lat', label: 'Lintang (latitude)', desc: 'Contoh Bogor: -6.5971', step: 0.0001 },
    { t: 'num', k: 'lon', label: 'Bujur (longitude)', desc: 'Contoh Bogor: 106.806', step: 0.0001 },
    { t: 'custom', label: 'Pilih kota cepat', desc: 'Mengisi koordinat otomatis.', html: `<select data-act="city"><option value="">Pilih…</option>${[['Bogor', -6.5971, 106.806], ['Jakarta', -6.2088, 106.8456], ['Bandung', -6.9175, 107.6191], ['Surabaya', -7.2575, 112.7521], ['Yogyakarta', -7.7956, 110.3695], ['Semarang', -6.9667, 110.4167], ['Medan', 3.5952, 98.6722], ['Makassar', -5.1477, 119.4327], ['Denpasar', -8.6705, 115.2126], ['Palembang', -2.9761, 104.7754]].map(c => `<option value="${c.join('|')}">${c[0]}</option>`).join('')}</select>` },
    { t: 'toggle', k: 'weatherOnline', label: 'Cuaca online', desc: 'Koordinat dikirim ke Open-Meteo (open-meteo.com) setiap 20 menit untuk mengambil suhu dan kondisi cuaca.' },
    { t: 'note', html: 'Jadwal sholat dihitung di perangkat ini memakai parameter Kemenag RI (Subuh 20°, Isya 18°, Ashar Syafi\'i, ihtiyat 2 menit), jadi tetap jalan tanpa internet.' }
  ] },
  { id: 'ai', grp: 'Fitur', label: 'AI coding', lead: 'Setujui permintaan izin agen AI langsung dari island.', items: [
    { t: 'custom', id: 'aiClaudeRow', label: 'Claude Code', desc: 'Memasang hook PermissionRequest, Stop, dan Notification di ~/.claude/settings.json.', html: '<span class="badge off" id="aiBadge">Memeriksa…</span><button class="tg" role="switch" data-k="aiClaude" aria-label="Claude Code"></button>' },
    { t: 'toggle', k: 'aiGemini', label: 'Antigravity CLI (Gemini)', desc: 'Belum didukung di versi ini: format hook-nya belum bisa diverifikasi.', disabled: true },
    { t: 'note', id: 'aiNote', html: '' }
  ] }
];

/* ---------------- render ---------------- */
function nav() {
  let g = '', h = '';
  for (const p of PAGES) {
    if (p.grp !== g) { g = p.grp; h += `<div class="grp">${g}</div>`; }
    h += `<button data-page="${p.id}" class="${p.id === page ? 'on' : ''}"><svg viewBox="0 0 24 24">${IC[p.id]}</svg>${p.label}</button>`;
  }
  $('#nav').innerHTML = h;
}
function itemHTML(it) {
  const lbl = `<div class="lbl"><b>${esc(it.label)}</b>${it.desc ? `<span>${esc(it.desc)}</span>` : ''}</div>`;
  const v = S[it.k];
  switch (it.t) {
    case 'head': return `<h2>${esc(it.label)}</h2>`;
    case 'note': return `<div class="note" ${it.id ? `id="${it.id}"` : ''}>${it.html}</div>`;
    case 'toggle': return `<div class="row">${lbl}<div class="ctl"><button class="tg" role="switch" aria-checked="${!!v}" data-k="${it.k}" ${it.disabled ? 'disabled' : ''} aria-label="${esc(it.label)}"></button></div></div>`;
    case 'seg': return `<div class="row">${lbl}<div class="ctl"><div class="seg" role="radiogroup">${it.opts.map(([o, l]) => `<button role="radio" aria-checked="${v === o}" class="${v === o ? 'on' : ''}" data-k="${it.k}" data-v="${o}">${esc(l)}</button>`).join('')}</div></div></div>`;
    case 'cards': return `<div class="sec"><h2>${esc(it.label)}</h2><div class="cards">${it.opts.map(([o, l, d, p]) => `<button class="oc ${v === o ? 'on' : ''}" data-k="${it.k}" data-v="${o}" aria-pressed="${v === o}">${p}<b>${esc(l)}</b><span>${esc(d)}</span></button>`).join('')}</div></div>`;
    case 'slider': return `<div class="row">${lbl}<div class="ctl"><div class="sl">${it.ends ? `<small>${it.ends[0]}</small>` : ''}<input type="range" min="${it.min}" max="${it.max}" step="${it.step}" value="${v}" data-k="${it.k}" data-num="1" aria-label="${esc(it.label)}">${it.ends ? `<small>${it.ends[1]}</small>` : ''}<output>${it.fmt(v)}</output></div></div></div>`;
    case 'colors': return `<div class="row">${lbl}<div class="ctl"><div class="colors">${it.colors.map(c => `<button style="background:${c}" class="${String(v).toLowerCase() === c.toLowerCase() ? 'on' : ''}" data-k="${it.k}" data-v="${c}" aria-label="Warna ${c}"></button>`).join('')}</div></div></div>`;
    case 'text': return `<div class="row">${lbl}<div class="ctl"><input type="text" value="${esc(v)}" data-k="${it.k}" style="width:180px"></div></div>`;
    case 'num': return `<div class="row">${lbl}<div class="ctl"><input type="number" step="${it.step}" value="${v}" data-k="${it.k}" data-num="1"></div></div>`;
    case 'custom': return `<div class="row" ${it.id ? `id="${it.id}"` : ''}>${lbl}<div class="ctl">${it.html}</div></div>`;
    case 'custom-block': return `<div class="sec"><h2>${esc(it.label)}</h2>${it.html}</div>`;
  }
  return '';
}
function previewHTML() {
  const pos = S.position === 'left' ? ' l' : S.position === 'right' ? ' r' : '';
  const bg = { klasik: '#0C0D10', aurora: 'linear-gradient(135deg,#1c3566,#0d1d3a)', kaca: 'linear-gradient(135deg,rgba(60,64,78,.82),rgba(30,32,40,.82))', matcha: '#2f4a31', senja: 'linear-gradient(120deg,#5b21b6,#c2410c)', neon: '#08080c', sakura: '#7a2a52', laut: '#0a3566' }[S.skin] || '#0C0D10';
  const glow = S.skin === 'neon' ? ';box-shadow:0 0 18px rgba(232,121,249,.8),inset 0 1px 0 rgba(255,255,255,.3)' : '';
  const t = new Date(), clock = String(t.getHours()).padStart(2, '0') + '.' + String(t.getMinutes()).padStart(2, '0');
  const eyes = '<span class="eyes"><i></i><i></i></span>';
  const idle = page === 'robot' && S.idle === 'clock-battery' ? 'clock-robot' : S.idle;
  let inner = idle === 'robot' ? eyes : idle === 'clock-robot' ? `<span class="t">${clock}</span>${eyes}` : `<span class="t">${clock}</span><span class="b">82%</span>`;
  return `<div class="preview"><div class="pv${S.shape === 'notch' ? ' notch' : ''}${pos}" style="background:${bg};--pv-eye:${S.eyeColor}${glow}">${inner}</div><span class="lab">Pratinjau langsung</span></div>`;
}
function render() {
  nav();
  const q = $('#q').value.trim().toLowerCase();
  let html;
  if (q) {
    const hits = [];
    for (const p of PAGES) for (const it of p.items) if (it.t !== 'head' && it.t !== 'note' && ((it.label || '') + ' ' + (it.desc || '') + ' ' + p.label).toLowerCase().includes(q)) hits.push([p, it]);
    html = `<div class="page"><h1>Hasil untuk “${esc(q)}”</h1>${hits.length ? hits.map(([p, it]) => `<div class="sec"><h2>${esc(p.label)}</h2>${itemHTML(it)}</div>`).join('') : '<div class="empty-search">Tidak ada pengaturan yang cocok.</div>'}</div>`;
  } else {
    const p = PAGES.find(x => x.id === page) || PAGES[2];
    html = `<div class="page"><h1>${esc(p.label)}</h1><p class="lead">${esc(p.lead)}</p>${p.preview ? previewHTML() : ''}${p.items.map(itemHTML).join('')}</div>`;
  }
  const sc = $('#content').scrollTop;
  $('#content').innerHTML = html; $('#content').scrollTop = sc;
  if (page === 'ai' || q) renderAI();
}
async function renderAI() {
  aiState = await raf.aiStatus().catch(() => null);
  const b = $('#aiBadge'), t = $('#aiClaudeRow .tg'), n = $('#aiNote');
  if (b) { const on = aiState && aiState.claude; b.textContent = on ? 'Terpasang' : 'Tidak terpasang'; b.className = 'badge ' + (on ? 'ok' : 'off'); }
  if (t) t.setAttribute('aria-checked', !!S.aiClaude);
  if (n) n.innerHTML = `Saat pertama kali dinyalakan, rafLand menyimpan salinan asli <code>${esc(aiState ? aiState.settingsPath : '~/.claude/settings.json')}</code> sebagai <code>settings.json.rafland-backup</code>. Mematikan saklar ini melepas hook rafLand dan membiarkan pengaturanmu yang lain.<br><br><b>Aturan fail-safe 110 detik:</b> rafLand tidak pernah menyetujui otomatis. Jika kamu tidak menjawab dalam 110 detik, atau rafLand ditutup, permintaan izin dikembalikan ke prompt biasa di terminal Claude Code.`;
}

/* ---------------- events ---------------- */
let toastT;
function toast(msg) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toastT); toastT = setTimeout(() => t.hidden = true, 3200); }
async function set(patch) {
  Object.assign(S, patch);
  const r = await raf.setSettings(patch);
  if (r && r._error) toast(r._error);
}
$('#nav').addEventListener('click', e => { const b = e.target.closest('[data-page]'); if (!b) return; page = b.dataset.page; $('#q').value = ''; history.replaceState(null, '', '#' + page); $('#content').scrollTop = 0; render(); });
$('#content').addEventListener('click', async e => {
  const el = e.target.closest('[data-k],[data-act]'); if (!el || el.disabled) return;
  if (el.dataset.act) return act(el.dataset.act, el);
  const k = el.dataset.k;
  if (el.classList.contains('tg')) { await set({ [k]: el.getAttribute('aria-checked') !== 'true' }); if (k === 'aiClaude') toast(S.aiClaude ? 'Hook Claude Code dipasang. Mulai ulang sesi Claude Code agar aktif.' : 'Hook Claude Code dilepas.'); }
  else if (el.dataset.v != null && el.tagName === 'BUTTON') await set({ [k]: el.dataset.v });
});
$('#content').addEventListener('input', e => {
  const el = e.target; if (el.type !== 'range') return;
  const it = PAGES.flatMap(p => p.items).find(i => i.k === el.dataset.k);
  el.parentNode.querySelector('output').textContent = it.fmt(+el.value);
});
$('#content').addEventListener('change', async e => {
  const el = e.target;
  if (el.dataset.act === 'city') { if (!el.value) return; const [city, lat, lon] = el.value.split('|'); return set({ city, lat: +lat, lon: +lon }); }
  if (!el.dataset.k || el.classList.contains('tg')) return;
  let v = el.dataset.num ? +el.value : el.value;
  if (el.dataset.num && !isFinite(v)) return;
  await set({ [el.dataset.k]: v });
});
async function act(a, el) {
  if (a === 'update') { el.textContent = 'Memeriksa…'; const r = await raf.checkUpdate(); el.textContent = 'Cek sekarang'; toast(r.ok ? (r.newer ? `Versi ${r.latest} tersedia di GitHub.` : 'Kamu sudah memakai versi terbaru.') : r.message); }
  if (a === 'tour') { await set({ tourDone: false }); toast('Tur dimulai di island.'); }
  if (a === 'export') { const p = await raf.exportSettings(); if (p) toast('Cadangan disimpan: ' + p); }
  if (a === 'import') { try { const r = await raf.importSettings(); if (r) toast('Pengaturan dipulihkan.'); } catch { toast('File cadangan tidak bisa dibaca.'); } }
  if (a === 'reset') { if (el.dataset.confirm) { await raf.resetSettings(); toast('Pengaturan dikembalikan ke bawaan.'); } else { el.dataset.confirm = 1; el.textContent = 'Klik lagi untuk yakin'; setTimeout(() => { delete el.dataset.confirm; el.textContent = 'Atur ulang'; }, 3000); } }
}
$('#q').addEventListener('input', render);
document.addEventListener('keydown', e => { if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); $('#q').focus(); $('#q').select(); } });
raf.on('settings', s => { S = { ...RAF_DEFAULTS, ...s }; if (!(document.activeElement && document.activeElement.matches('input[type=text],input[type=number],input[type=range]'))) render(); });
raf.on('goto', p => { page = p; $('#q').value = ''; render(); });
raf.getSettings().then(s => { S = { ...RAF_DEFAULTS, ...s }; if (!PAGES.some(p => p.id === page)) page = 'tampilan'; render(); });
})();
