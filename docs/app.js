{
const VERSION = '2.7.0', REPO = 'rappskuyy/RafLand';
const $ = (q, r = document) => r.querySelector(q), $$ = (q, r = document) => [...r.querySelectorAll(q)];
const calm = matchMedia('(prefers-reduced-motion:reduce)').matches;
const ico = d => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
const I = {
  home: 'M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1z', music: 'M9 18V5l12-2v13M3 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0M15 16a3 3 0 1 0 6 0a3 3 0 1 0-6 0', term: 'M4 17l6-6-6-6M12 19h8',
  face: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M8.5 14.5c1.8 2.4 5.2 2.4 7 0M9 9.5v.5M15 9.5v.5', grid: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z', box: 'M12 3v12M7 11l5 5 5-5M4 20h16',
  wifi: 'M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0M12 19.5v.1', bt: 'M6.5 6.5l11 11L12 23V1l5.5 5.5-11 11', hot: 'M10 12a2 2 0 1 0 4 0a2 2 0 1 0-4 0M7.8 16.2a6 6 0 0 1 0-8.4M16.2 7.8a6 6 0 0 1 0 8.4M5 19a10 10 0 0 1 0-14M19 5a10 10 0 0 1 0 14', moon: 'M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z',
};
const look = { kind: 'kucing', acc: 'glasses', skin: 'klasik' };
const me = face => `<span class="m">${mascot(look.kind, look.acc, face)}</span>`;

// ------------------------------------------------------------ the island
const SIZE = { idle: [214, 42], lyric: [400, 46], music: [390, 214], ai: [420, 204], note: [370, 78], control: [390, 182], dl: [390, 96] };
const isl = $('#island');
isl.innerHTML = Object.keys(SIZE).map(v => `<div class="v-${v}"></div>`).join('');
const V = Object.fromEntries(Object.keys(SIZE).map(v => [v, $('.v-' + v, isl)]));
let view = '', back = 0, section = 'beranda', asking = null;
function show(v, ms = 0) {
  clearTimeout(back);
  if (v !== view) {
    view = v; isl.dataset.v = v;
    for (const k in V) { V[k].classList.toggle('on', k === v); V[k].inert = k !== v; }
    isl.style.width = SIZE[v][0] + 'px'; isl.style.height = SIZE[v][1] + 'px';
    $$('#chips button').forEach(b => b.setAttribute('aria-pressed', b.dataset.v === v));
  }
  if (ms) back = setTimeout(rest, ms);
}
// what the island shows when nothing asks for attention
function rest() { show(asking ? 'ai' : section === 'beranda' ? 'music' : section === 'musik' ? 'lyric' : 'idle'); }
function note(pic, title, sub, ms = 4200) {
  V.note.innerHTML = `<span>${pic}</span><div class="t"><b></b><small></small></div>`;
  $('b', V.note).textContent = title; $('small', V.note).textContent = sub;
  $('#say').textContent = `${title}. ${sub}`;
  show('note', ms);
}
const clock = () => new Date().toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
const KEYS = $('.player').innerHTML.split('<p>')[0].replace(/round( big)?/g, '');
function paint() {
  V.idle.innerHTML = `<span class="clk">${clock()}</span>${me()}<span>82%</span>`;
  V.lyric.innerHTML = `<p></p>`;
  $('#big').innerHTML = `<span class="m">${mascot(look.kind, look.acc)}</span>`;
  $('#skinpill').innerHTML = `<span class="clk">${clock()}</span>${me()}`;
  setupFace?.();
}
let setupFace;
setInterval(() => $$('.clk').forEach(e => e.textContent = clock()), 5000);
isl.addEventListener('click', e => {
  if (e.target.closest('button,a,input,label') || asking) return;
  if (view === 'idle' || view === 'lyric') show('music', 9000); else show('idle', 6000);
});

// ------------------------------------------------------------ music: own sample songs
const art = (sky, sun, hill, sea) => `<svg class="pic" viewBox="0 0 200 200" preserveAspectRatio="xMidYMid slice"><rect width="200" height="200" fill="${sky}"/><circle cx="128" cy="86" r="40" fill="${sun}"/><path d="M0 120L44 78l30 28 38-46 52 60 36-22v102H0z" fill="${hill}"/><path d="M0 142c30-14 60 10 100 0s70-8 100 2v56H0z" fill="${sea}"/><path d="M96 152h64M108 164h44M100 177h34" stroke="${sun}" stroke-width="4" stroke-linecap="round"/></svg>`;
const SONGS = [
  { t: 'Pulang Lewat Pantai', a: 'Contoh rafLand', art: art('#f7a98b', '#fff0c4', '#3b7f8f', '#125068'), l: ['Lampu kota mulai menyala', 'kita pulang lewat pantai', 'angin menyimpan cerita', 'yang belum sempat selesai', 'tunggu aku di ujung senja', 'biar ombak yang memandu'] },
  { t: 'Hujan di Jendela', a: 'Contoh rafLand', art: art('#2d5d8f', '#e7f3ff', '#183b63', '#0b2341'), l: ['Hujan turun di jendela', 'kopi hangat di meja', 'layar masih menyala', 'satu baris lagi saja', 'lalu malam jadi pelan', 'dan kita bisa istirahat'] },
];
const PER = 70, GAP = 750; // ms per letter, pause between lines
let song = 0, at = 0, playing = !calm, line = -1, lastT = 0;
const dur = l => l.length * PER + GAP, total = () => SONGS[song].l.reduce((n, l) => n + dur(l), 0);
const letters = t => t.split(' ').map(w => `<span style="white-space:nowrap">${[...w].map(c => `<span class="ch">${c}</span>`).join('')}</span>`).join('<span class="ch"> </span>');
function loadSong() {
  const s = SONGS[song]; line = -1;
  $('#cover').innerHTML = s.art;
  V.music.innerHTML = `<div class="art">${s.art}</div><div><b>${s.t}</b><small>${s.a}</small></div><p class="now"></p><div class="track"><i></i></div><div class="keys">${KEYS}</div>`;
  keys();
}
function keys() { $$('[data-pp]').forEach(p => p.setAttribute('d', playing ? 'M6 4.5h4v15H6zM14 4.5h4v15h-4z' : 'M7 4.5l12.5 7.5L7 19.5z')); }
function sing() {
  const L = SONGS[song].l;
  let n = 0, t = at;
  while (n < L.length - 1 && t >= dur(L[n])) { t -= dur(L[n]); n++; }
  if (n !== line) {
    line = n;
    $('#lines').innerHTML = [n - 1, n, n + 1].map(i => `<p${i === n ? ' class="now"' : ''}><span>${L[i] === undefined ? '' : i === n ? letters(L[i]) : `<span class="ch${i < n ? ' lit' : ''}">${L[i]}</span>`}</span></p>`).join('');
    for (const p of [$('.now', V.music), $('p', V.lyric)]) if (p) p.innerHTML = letters(L[n]);
  }
  const lit = Math.floor(t / PER) + 1;
  for (const box of [$('#lines .now'), $('.now', V.music), $('p', V.lyric)]) if (box) $$('.ch', box).forEach((c, i) => c.classList.toggle('lit', i < lit));
  const bar = $('.track i', V.music); if (bar) bar.style.width = at / total() * 100 + '%';
}
function step(now) {
  const d = Math.min(100, now - lastT); lastT = now;
  if (playing) { at += d; if (at >= total()) { song = (song + 1) % SONGS.length; at = 0; loadSong(); } sing(); }
  requestAnimationFrame(step);
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-m]'); if (!b) return;
  if (b.dataset.m === 'play') playing = !playing; else { song = (song + (b.dataset.m === 'next' ? 1 : SONGS.length - 1)) % SONGS.length; at = 0; playing = true; loadSong(); }
  keys(); sing();
});

// ------------------------------------------------------------ AI approval
const ASKS = [
  { what: 'Bash', cmd: 'npm install dayjs', yes: 'added 1 package in 2s', tool: 'menjalankan perintah' },
  { what: 'Edit', cmd: 'src/kalender.ts', yes: 'Updated src/kalender.ts (+12 -3)', tool: 'mengubah file' },
  { what: 'Bash', cmd: 'git push origin main', yes: 'main -> main', tool: 'menjalankan perintah' },
];
let turn = 0;
const log = (t, c = '') => { const s = document.createElement('span'); s.className = c; s.textContent = t + '\n'; $('#term').append(s); $('#term').scrollTop = 1e6; };
log('> tambahkan format tanggal ke kalender', 'u');
log('Aku butuh pustaka kecil untuk itu.');
function ask() {
  if (asking) return;
  const a = asking = ASKS[turn++ % ASKS.length];
  $('#ask').disabled = true;
  log(`● ${a.what}(${a.cmd})`); log('  Menunggu izin di island…', 'q');
  V.ai.innerHTML = `<header>${me()}<div><b>Claude Code</b><br><small>ingin ${a.tool}</small></div></header><code></code><div class="two"><button data-a="0">Tolak</button><button data-a="1">Setujui</button></div>`;
  $('code', V.ai).textContent = a.cmd;
  $('#say').textContent = `Claude Code ingin ${a.tool}: ${a.cmd}. Setujui atau tolak di island.`;
  show('ai');
}
V.ai.addEventListener('click', e => {
  const b = e.target.closest('[data-a]'); if (!b || !asking) return;
  const a = asking, ok = b.dataset.a === '1'; asking = null;
  log(ok ? '  Disetujui dari island' : '  Ditolak dari island', ok ? 'ok' : 'no');
  log(ok ? `  ${a.yes}` : '  Baik, aku cari cara lain.');
  $('#ask').disabled = false; $('#ask').textContent = 'Kirim permintaan lagi';
  note(me(ok ? 'happy' : ''), ok ? 'Disetujui' : 'Ditolak', ok ? 'Claude Code lanjut bekerja' : 'Claude Code diberi tahu', 2600);
});
$('#ask').onclick = ask;

// ------------------------------------------------------------ control panel
const on = { wifi: true, bt: true, hot: false, moon: false };
V.control.innerHTML = [['wifi', 'Wi-Fi'], ['bt', 'Bluetooth'], ['hot', 'Hotspot'], ['moon', 'Fokus']].map(([k, l]) => `<button data-c="${k}" aria-pressed="${on[k]}">${ico(I[k])}${l}</button>`).join('')
  + '<label><span>Kecerahan</span><input id="bright" type="range" min="35" max="100" value="100"></label><label><span>Suara</span><input id="vol" type="range" value="60"></label>';
V.control.addEventListener('click', e => { const b = e.target.closest('[data-c]'); if (b) b.setAttribute('aria-pressed', b.getAttribute('aria-pressed') !== 'true'); });
V.control.addEventListener('pointerdown', () => clearTimeout(back));
$('#bright').oninput = e => { clearTimeout(back); $('.wall').style.filter = `brightness(${e.target.value}%)`; };

// ------------------------------------------------------------ pictures and small events
const bat = (p, c, bolt) => `<svg class="pic" viewBox="0 0 84 84"><rect x="6" y="22" width="64" height="40" rx="13" fill="#ffffff33"/><rect x="72" y="35" width="6" height="14" rx="3" fill="#ffffff66"/><rect x="11" y="27" width="${54 * p}" height="30" rx="9" fill="${c}"/>${bolt ? '<path d="M42 27L30 44h9l-3 13 13-18h-9z" fill="#fff"/>' : ''}</svg>`;
const PIC = {
  low: bat(.18, '#ff6f61'), charge: bat(.8, '#3fd07f', 1),
  water: '<svg class="pic" viewBox="0 0 84 84"><path d="M18 14h48l-6 54a8 8 0 0 1-8 7H32a8 8 0 0 1-8-7z" fill="#ffffff38"/><path d="M21.3 40c8-6 14 5 21 0s14-5 20.5 0L60 67a6 6 0 0 1-6 5H30a6 6 0 0 1-6-5z" fill="#4cb8ff"/><path d="M50 6L44 52" stroke="#ffb27a" stroke-width="5" stroke-linecap="round"/></svg>',
  dial: '<svg class="pic" viewBox="0 0 84 84"><rect x="8" y="10" width="30" height="30" rx="11" fill="#3b9eff"/><rect x="46" y="10" width="30" height="30" rx="11" fill="#ffffff33"/><rect x="8" y="50" width="68" height="9" rx="4.5" fill="#ffffff33"/><rect x="8" y="50" width="46" height="9" rx="4.5" fill="#fff"/><rect x="8" y="67" width="68" height="9" rx="4.5" fill="#ffffff33"/><rect x="8" y="67" width="28" height="9" rx="4.5" fill="#fff"/></svg>',
  mosque: '<svg class="pic" viewBox="0 0 84 84"><path d="M42 8c3 10 22 16 22 34H20C20 24 39 18 42 8z" fill="#ffd28a"/><path d="M16 42h52v32H16z" fill="#fff"/><path d="M34 74V60a8 8 0 0 1 16 0v14z" fill="#1c5a6c"/><path d="M6 30l4-8 4 8v44H6zM70 30l4-8 4 8v44h-8z" fill="#ffe3bd"/></svg>',
  shelf: '<svg class="pic" viewBox="0 0 84 84"><path d="M8 24a7 7 0 0 1 7-7h16l8 9h30a7 7 0 0 1 7 7v32a7 7 0 0 1-7 7H15a7 7 0 0 1-7-7z" fill="#ffb84d"/><rect x="24" y="8" width="34" height="40" rx="5" fill="#fff"/><path d="M31 18h20M31 26h20M31 34h12" stroke="#7fb3c4" stroke-width="3" stroke-linecap="round"/><path d="M8 38h68v27a7 7 0 0 1-7 7H15a7 7 0 0 1-7-7z" fill="#ffcd74"/></svg>',
  shot: '<svg class="pic" viewBox="0 0 84 84"><rect x="6" y="22" width="72" height="48" rx="13" fill="#fff"/><path d="M28 22l5-9h18l5 9z" fill="#fff"/><circle cx="42" cy="46" r="17" fill="#1c5a6c"/><circle cx="42" cy="46" r="9" fill="#6fc2d4"/><circle cx="67" cy="32" r="3.5" fill="#ff6f61"/></svg>',
  dock: '<svg class="pic" viewBox="0 0 84 84"><rect x="4" y="42" width="76" height="30" rx="12" fill="#ffffff33"/><rect x="10" y="50" width="15" height="15" rx="5" fill="#ff6f61"/><rect x="29" y="34" width="31" height="31" rx="9" fill="#3b9eff"/><rect x="64" y="50" width="12" height="15" rx="5" fill="#ffc94d"/></svg>',
};
const DO = {
  low: () => note(PIC.low, 'Baterai tinggal 18%', 'Sambungkan pengisi daya'), charge: () => note(PIC.charge, 'Mengisi daya', '80%, penuh sebentar lagi'),
  water: () => note(PIC.water, 'Waktunya minum', 'Gelas ke-4 dari 8 hari ini'), control: () => show('control', 12000),
  pray: () => note(PIC.mosque, 'Maghrib 12 menit lagi', 'Di aplikasi ikut lokasimu'), shelf: () => note(PIC.shelf, 'laporan.pdf disimpan', 'Seret lagi ke mana pun saat butuh'),
  shot: () => note(PIC.shot, 'Tangkapan layar disimpan', 'Ada di folder Gambar'), dock: () => note(PIC.dock, 'Dock ada di bawah halaman', 'Arahkan kursor ke ikonnya'),
};
$('#tiles').innerHTML = [['control', 'dial', 'Panel kontrol', 'Kecerahan, suara, Wi-Fi, Bluetooth, hotspot. Geser kecerahannya.'], ['low', 'low', 'Baterai lemah', 'Peringatan sebelum laptop mati, dan animasi saat dicas.'], ['pray', 'mosque', 'Jadwal sholat', 'Hitung mundur ke waktu sholat berikutnya.'], ['water', 'water', 'Istirahat dan minum', 'Pengingat minum dan mengistirahatkan mata.'],
  ['shelf', 'shelf', 'Shelf file', 'Titip file atau teks di island, ambil lagi nanti.'], ['shot', 'shot', 'Tangkap layar', 'Satu klik, hasilnya langsung di island.'], ['dock', 'dock', 'Dock pengganti taskbar', 'Ikon membesar, bisa dikelompokkan jadi folder.'], ['charge', 'charge', 'Sedang dicas', 'Island memberi tahu begitu kabelnya terpasang.']]
  .map(([k, p, t, d]) => `<button data-do="${k}">${PIC[p]}<b>${t}</b><span>${d}</span></button>`).join('');
$('#tiles').onclick = e => { const b = e.target.closest('[data-do]'); if (b && !asking) DO[b.dataset.do](); };
$('#chips').innerHTML = [['music', 'Musik'], ['ai', 'Izin AI'], ['control', 'Panel kontrol'], ['low', 'Baterai'], ['idle', 'Kecil']].map(([k, l]) => `<button data-v="${k}" aria-pressed="false">${l}</button>`).join('');
$('#chips').onclick = e => { const k = e.target.closest('button')?.dataset.v; if (!k || (asking && k !== 'ai')) return; k === 'ai' ? ask() : k === 'low' ? DO.low() : show(k, k === 'music' ? 0 : 15000); };

// ------------------------------------------------------------ dressing room
const KINDS = { robot: 'Robot', mata: 'Mata saja', kucing: 'Kucing', rubah: 'Rubah', panda: 'Panda', kelinci: 'Kelinci', kodok: 'Kodok', hantu: 'Hantu', astronot: 'Astronot' };
const ACCS = { none: 'Tanpa', glasses: 'Kacamata', sunglasses: 'Kacamata hitam', cap: 'Topi', headphone: 'Headphone', crown: 'Mahkota', bow: 'Pita', santa: 'Topi Santa' };
const SKINS = { klasik: ['#0c0d10', '#1b1e26'], aurora: ['#1c3566', '#0d1d3a'], kaca: ['#4c5164', '#262934'], matcha: ['#3f6442', '#2a452d'], senja: ['#5b21b6', '#c2410c'], neon: ['#08080c', '#5a0f68'], sakura: ['#9a3a69', '#6b2347'], laut: ['#0e4c91', '#0a2f5a'] };
$('#kinds').innerHTML = Object.entries(KINDS).map(([k, l]) => `<button data-k="${k}" aria-label="${l}" title="${l}"><span class="m">${mascot(k)}</span></button>`).join('');
$('#accs').innerHTML = Object.entries(ACCS).map(([k, l]) => `<button data-k="${k}">${l}</button>`).join('');
$('#skins').innerHTML = Object.entries(SKINS).map(([k, c]) => `<button data-k="${k}" aria-label="${k}" title="${k[0].toUpperCase() + k.slice(1)}" style="background:linear-gradient(135deg,${c})"></button>`).join('');
$('#crew').innerHTML = ['rubah', 'panda', 'kucing', 'robot', 'kelinci', 'kodok'].map((k, i) => `<span class="m">${mascot(k, ['none', 'headphone', 'glasses', 'cap', 'bow', 'crown'][i])}</span>`).join('');
function dress() {
  for (const [id, f] of [['kinds', 'kind'], ['accs', 'acc'], ['skins', 'skin']]) $$(`#${id} button`).forEach(b => b.setAttribute('aria-pressed', b.dataset.k === look[f]));
  const [a, b] = SKINS[look.skin]; document.documentElement.style.setProperty('--c1', a); document.documentElement.style.setProperty('--c2', b);
  paint();
}
for (const [id, f] of [['kinds', 'kind'], ['accs', 'acc'], ['skins', 'skin']]) $('#' + id).onclick = e => { const b = e.target.closest('button'); if (b) { look[f] = b.dataset.k; dress(); if (!asking) show('idle'); } };
$('#big').onclick = () => { $('#big').innerHTML = `<span class="m">${mascot(look.kind, look.acc, 'happy')}</span>`; setTimeout(paint, 1200); };
// eyes follow the pointer
let px = 0, py = 0, due = false;
if (!calm) addEventListener('pointermove', e => {
  px = e.clientX; py = e.clientY;
  if (due) return; due = true;
  requestAnimationFrame(() => {
    due = false;
    for (const g of $$('#big .eyes,#crew .eyes,#island .on .eyes,.pill .eyes')) {
      const r = g.closest('svg').getBoundingClientRect(); if (r.bottom < 0 || r.top > innerHeight) continue;
      const x = px - r.x - r.width / 2, y = py - r.y - r.height / 2, n = Math.hypot(x, y) || 1, k = Math.min(1, n / 160) * 1.7;
      g.setAttribute('transform', `translate(${(x / n * k).toFixed(2)} ${(y / n * k).toFixed(2)})`);
    }
  });
});

// ------------------------------------------------------------ pretend installer
{
  const box = $('#setup'); let busy = false, auto = false;
  const page = (pill, wide, t, s, rest) => { box.innerHTML = `<div class="pill" style="width:${wide}px">${pill}</div><p class="t">${t}</p><p class="s">${s}</p>${rest}`; };
  const start = () => page(me(), 200, 'Pasang rafLand', `Versi ${VERSION}, tanpa izin admin.`, `<div class="opts"><div><span>Lokasi<small>C:\\Users\\kamu\\AppData\\Local\\Programs\\rafLand</small></span></div><button aria-pressed="${auto}"><span>Jalankan saat Windows mulai</span><span class="sw"></span></button></div><button class="btn" data-go>Pasang</button><p class="hint">Simulasi, tidak memasang apa pun.</p>`);
  const run = async () => {
    busy = true;
    page(`${me()}<div class="p"><div><span></span><b>0%</b></div><div class="track"><i></i></div></div>`, 380, 'Memasang rafLand', 'Hanya beberapa detik.', '');
    for (const [t, p] of [['Menyalin aplikasi', 30], ['Merapikan taskbar', 55], ['Membuat pintasan', 72], ['Mendaftarkan ke Windows', 88], ['Selesai', 100]]) {
      $('.p span', box).textContent = t; $('.p b', box).textContent = p + '%'; $('.track i', box).style.width = p + '%';
      await new Promise(r => setTimeout(r, 650));
    }
    page(me('happy') + '<b>Selesai</b>', 230, 'rafLand siap dipakai', 'Buka Pengaturan dari ikon di dekat jam.', '<button class="btn" data-again>Ulangi simulasi</button>');
    busy = false;
    if (!asking) note(me('happy'), 'Halo!', 'rafLand sudah jalan', 3000);
  };
  box.onclick = e => {
    if (e.target.closest('[data-go]')) run(); else if (e.target.closest('[data-again]')) start();
    else { const s = e.target.closest('[aria-pressed]'); if (s) { auto = !auto; s.setAttribute('aria-pressed', auto); } }
  };
  setupFace = () => { if (!busy) start(); };
}

// ------------------------------------------------------------ dock
const DOCK = [['beranda', 'Beranda', 'home', '#2b9fb3,#14607a'], ['musik', 'Musik dan lirik', 'music', '#ff7d6b,#e0405e'], ['ai', 'Izin AI', 'term', '#48566a,#1c2632'], ['karakter', 'Karakter', 'face', '#ffbd55,#f08a2c'], ['fitur', 'Fitur lain', 'grid', '#4cc487,#1c8a62'], ['pasang', 'Cara pasang', 'box', '#53acff,#1f6fe0']];
$('#dock').innerHTML = DOCK.map(([id, l, i, c]) => `<a href="#${id}" aria-label="${l}" style="background:linear-gradient(160deg,${c})">${ico(I[i])}</a>`).join('');
const dock = $('#dock');
if (matchMedia('(hover:hover)').matches && !calm) {
  dock.onpointermove = e => $$('a', dock).forEach(a => { const r = a.getBoundingClientRect(), d = Math.abs(e.clientX - r.x - r.width / 2); a.style.setProperty('--s', 1 + .55 * Math.max(0, 1 - d / 130)); });
  dock.onpointerleave = () => $$('a', dock).forEach(a => a.style.setProperty('--s', 1));
}

// ------------------------------------------------------------ scrolling: night falls, the island follows
$('#stars').innerHTML = Array.from({ length: 90 }, (_, i) => `<circle cx="${(i * 197.3) % 1600}" cy="${(i * i * 31.7) % 520}" r="${1 + i % 3 * .6}" opacity="${.4 + i % 5 * .14}"/>`).join('');
let asked = false;
function scrolled() {
  const max = document.documentElement.scrollHeight - innerHeight;
  $('#night').style.opacity = Math.min(1, Math.max(0, scrollY / max * 1.7 - .35)).toFixed(3);
  let now = 'beranda';
  for (const s of $$('main section')) if (s.getBoundingClientRect().top < innerHeight * .5) now = s.id;
  if (now === section) return;
  section = now;
  $$('a', dock).forEach(a => a.toggleAttribute('aria-current', a.hash === '#' + now));
  if (['music', 'lyric', 'idle', 'control'].includes(view)) rest();
  if (now === 'ai' && !asked) { asked = true; setTimeout(() => section === 'ai' && ask(), 700); }
}
addEventListener('scroll', scrolled, { passive: true });

// ------------------------------------------------------------ download
let file = { v: VERSION, url: `https://github.com/${REPO}/releases/download/v${VERSION}/rafLand-Setup-${VERSION}.exe`, mb: '4,8' };
function links() {
  $$('[data-dl]').forEach(a => a.href = file.url);
  $$('[data-ver]').forEach(e => e.textContent = `Versi ${file.v}${file.mb && ` · ${file.mb} MB`}`);
  $('[data-file]').textContent = `rafLand-Setup-${file.v}.exe`;
}
links();
// a newer release changes the links without a new version of this page
fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { cache: 'no-cache' }).then(r => r.ok ? r.json() : null).then(j => {
  const a = j?.assets?.find(x => x.name.endsWith('.exe')); if (!a || !a.browser_download_url.startsWith(`https://github.com/${REPO}/`)) return;
  const v = j.tag_name.replace(/^v/i, '');
  if (v.localeCompare(VERSION, 'en', { numeric: true }) < 0) return; // an old answer from a cache
  file = { v, url: a.browser_download_url, mb: (a.size / 1e6).toFixed(1).replace('.', ',') };
  links();
  if (a.digest?.startsWith('sha256:')) { $('#sha').hidden = false; $('#sha code').textContent = a.digest.slice(7); }
}).catch(() => {});
const windows = /Windows/.test(navigator.userAgent);
if (!windows) $('.other').hidden = false;
$$('[data-dl]').forEach(a => a.addEventListener('click', () => {
  if (asking) return;
  V.dl.innerHTML = `<b>Unduhan dimulai</b><small></small><a href="#pasang">Lihat cara memasangnya</a>`;
  $('small', V.dl).textContent = `rafLand-Setup-${file.v}.exe masuk ke folder Unduhan`;
  $('#say').textContent = 'Unduhan dimulai.';
  show('dl', 12000);
}));

isl.classList.add('still'); loadSong(); dress(); sing(); rest(); scrolled(); isl.offsetWidth; isl.classList.remove('still'); // no growing on the first paint
$('#dock a').setAttribute('aria-current', '');
requestAnimationFrame(t => { lastT = t; step(t); });
}
