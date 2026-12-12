/* rafLand island renderer */
(() => {
const $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const p2 = n => String(n).padStart(2, '0');
const hm = m => p2(Math.floor(m / 60) % 24) + '.' + p2(Math.round(m) % 60);
const fmt = s => { s = Math.max(0, Math.floor(s || 0)); return Math.floor(s / 60) + ':' + p2(s % 60); };
const DAYS = ['Minggu', 'Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu'], DS = ['Min', 'Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab'];
const MONTHS = ['Januari', 'Februari', 'Maret', 'April', 'Mei', 'Juni', 'Juli', 'Agustus', 'September', 'Oktober', 'November', 'Desember'];
const HOLIDAYS = { '01-01': 'Tahun Baru Masehi', '05-01': 'Hari Buruh', '06-01': 'Hari Lahir Pancasila', '08-17': 'Hari Kemerdekaan RI', '12-25': 'Natal' };
const isl = $('#island');
// the island clips its content; never let focus or anything else scroll it
isl.addEventListener('scroll', () => { isl.scrollTop = 0; isl.scrollLeft = 0; });

let S = { ...RAF_DEFAULTS };          // settings (+ user data kept in the same store)
let mode = 'collapsed';
const ico = (id, st = '') => `<svg class="ic" style="${st}"><use href="#i-${id}"/></svg>`;

/* ================= sound ================= */
let actx = null;
function chime(kind = 'soft') {
  try {
    actx = actx || new AudioContext();
    const notes = kind === 'alert' ? [880, 1175, 880] : [660, 990];
    notes.forEach((f, i) => {
      const o = actx.createOscillator(), g = actx.createGain(), t = actx.currentTime + i * 0.16;
      o.type = 'sine'; o.frequency.value = f; o.connect(g); g.connect(actx.destination);
      g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(0.18, t + 0.02); g.gain.exponentialRampToValueAtTime(0.001, t + 0.5);
      o.start(t); o.stop(t + 0.55);
    });
  } catch {}
}

/* ================= modes ================= */
let notifyT = null, afterNotify = 'collapsed';
function setMode(m) {
  clearTimeout(notifyT);
  mode = m; isl.dataset.mode = m;
  if (m === 'expanded') { renderTabNow(); }
  updateGhost();
}
function notify(icon, title, text, ms = 2800, opts = {}) {
  const art = opts.art ? `<span class="nic art" style="background-image:url('${opts.art}')"></span>` : `<span class="nic">${ico(icon, 'width:18px;height:18px')}</span>`;
  $('#notify').innerHTML = `${art}<span class="ntx"><b>${esc(title)}</b><span>${esc(text)}</span></span>`;
  if (mode === 'alert' && !opts.force) return;           // never cover a pending approval
  afterNotify = opts.after || (mode === 'expanded' ? 'expanded' : 'collapsed');
  if (afterNotify === 'notify') afterNotify = 'collapsed';
  mode = 'notify'; isl.dataset.mode = 'notify'; updateGhost();
  clearTimeout(notifyT); notifyT = setTimeout(() => { if (aiQueue.length) showAI(); else setMode(afterNotify); }, ms);
}
function updateGhost() {
  const playing = media && media.playing;
  const quiet = S.visibility === 'activity' && mode === 'collapsed' && !playing;
  isl.classList.toggle('ghost', quiet);
}

/* ================= cursor: click-through, dodge, eyes ================= */
let captured = false, cur = { x: -999, y: -999 }, dodgeLeave = 0, outsideSince = 0;
raf.on('cursor', p => {
  cur = p;
  const r = isl.getBoundingClientRect();
  const ghost = isl.classList.contains('ghost');
  const inside = !ghost && p.x >= r.left - 2 && p.x <= r.right + 2 && p.y >= r.top - 2 && p.y <= r.bottom + 2;
  if (inside !== captured) { captured = inside; raf.capture(inside); }

  // auto-dodge: shrink when the cursor comes near the top edge under the pill
  if (S.dodge === 'auto') {
    const cx = r.left + r.width / 2;
    const near = Math.abs(p.x - cx) < 130 && p.y >= -4 && p.y < 62;
    if (mode === 'collapsed' && near) setMode('dodge');
    else if (mode === 'dodge') {
      if (near) dodgeLeave = 0;
      else if (!dodgeLeave) dodgeLeave = Date.now();
      else if (Date.now() - dodgeLeave > 280) { dodgeLeave = 0; setMode('collapsed'); }
    }
  }
  // auto-collapse a panel that opened by itself once the cursor has stayed away
  if (mode === 'expanded' && !document.hasFocus()) {
    if (inside) outsideSince = 0; else if (!outsideSince) outsideSince = Date.now();
    else if (Date.now() - outsideSince > 1800) { outsideSince = 0; setMode('collapsed'); }
  } else outsideSince = 0;
  if (S.eyeMotion === 'follow') aimEyes();
});
function aimEyes() {
  $$('[data-track]').forEach(r => {
    const b = r.getBoundingClientRect(); if (!b.width) return;
    const dx = cur.x - (b.left + b.width / 2), dy = cur.y - (b.top + b.height / 2), l = Math.hypot(dx, dy) || 1, k = Math.min(1, l / 260);
    const s = r.classList.contains('md') ? 5 : 3;
    r.style.setProperty('--ex', (dx / l * k * s).toFixed(2) + 'px'); r.style.setProperty('--ey', (dy / l * k * s * 0.7).toFixed(2) + 'px');
  });
}
setInterval(() => {
  if (S.eyeMotion !== 'relax') return;
  const a = Math.random() * Math.PI * 2, m = Math.random() < 0.4 ? 0 : 1;
  $$('[data-track]').forEach(r => { const s = r.classList.contains('md') ? 5 : 3; r.style.setProperty('--ex', (Math.cos(a) * s * m).toFixed(2) + 'px'); r.style.setProperty('--ey', (Math.sin(a) * s * 0.6 * m).toFixed(2) + 'px'); });
}, 2400);
setInterval(() => { $$('.robot').forEach(r => r.classList.add('blink')); setTimeout(() => $$('.robot').forEach(r => r.classList.remove('blink')), 130); }, 4200);
$$('.robot').forEach(r => r.insertAdjacentHTML('beforeend', '<span class="hold"></span>'));

/* ================= island interactions ================= */
let clickT = null;
isl.addEventListener('click', e => {
  if (!(mode === 'collapsed' || mode === 'dodge' || mode === 'notify')) return;
  clearTimeout(clickT);
  clickT = setTimeout(() => { setMode('expanded'); raf.focus(); }, media ? 220 : 0);
});
isl.addEventListener('dblclick', () => {
  if (mode === 'expanded' || mode === 'alert') return;
  clearTimeout(clickT); if (media) raf.media('play');
});
isl.addEventListener('auxclick', e => {
  if (e.button === 1 && S.middleHide) { e.preventDefault(); setMode('collapsed'); raf.capture(false); captured = false; raf.hideFor(S.middleHideMinutes || 10); }
});
isl.addEventListener('mousedown', e => { if (e.button === 1) e.preventDefault(); });
window.addEventListener('blur', () => { if (mode === 'expanded') setMode('collapsed'); });
document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && mode === 'expanded') setMode('collapsed');
  if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); raf.openSettings(); }
});

let wheelLock = 0;
isl.addEventListener('wheel', e => {
  e.preventDefault();
  if (!S.wheel) return;
  const now = Date.now();
  if (mode === 'expanded') {
    if (e.target.closest('.thumbs,.todo,.clip,.cmd,.drop')) return;
    if (now - wheelLock < 260) return; wheelLock = now; stepTab(e.deltaY > 0 ? 1 : -1);
  } else if (mode === 'collapsed' || mode === 'dodge' || mode === 'notify') {
    vol = Math.max(0, Math.min(1, (vol < 0 ? 0.5 : vol) + (e.deltaY > 0 ? -0.04 : 0.04)));
    raf.media('vol ' + vol.toFixed(2)); volHoldUntil = now + 1200; renderVol();
    const pct = Math.round(vol * 100);
    $('#notify').innerHTML = `<span class="nic">${ico(pct ? 'vol' : 'mute', 'width:18px;height:18px')}</span><div class="vbar"><b style="width:${pct}%"></b></div><b class="num" style="font-size:13px;width:38px;text-align:right">${pct}%</b>`;
    clearTimeout(notifyT); mode = 'notify'; isl.dataset.mode = 'notify'; updateGhost();
    notifyT = setTimeout(() => setMode('collapsed'), 1300);
  }
}, { passive: false });

/* ================= tabs ================= */
const TABS = [['musik', 'Musik', 'music'], ['hari', 'Hari ini', 'cal'], ['sholat', 'Sholat', 'moon'], ['shelf', 'Shelf', 'folder'], ['mata', 'Pengingat', 'eye'], ['minum', 'Minum', 'drop'], ['tangkap', 'Tangkap', 'camera'], ['gaya', 'Gaya', 'palette']];
const PANEL_H = { musik: 250, hari: 334, sholat: 300, shelf: 300, mata: 290, minum: 300, tangkap: 260, gaya: 300 };
$('#strip').innerHTML = TABS.map(([id, l, ic]) => `<button class="tab" data-tab="${id}" title="${l}" aria-label="${l}">${ico(ic)}<span>${l}</span></button>`).join('') +
  `<button class="tab" data-act="settings" title="Pengaturan" aria-label="Pengaturan">${ico('gear')}</button>`;
function setTab(id) {
  isl.dataset.tab = id;
  $$('.tab[data-tab]').forEach(b => b.classList.toggle('on', b.dataset.tab === id));
  $$('.mod').forEach(m => m.classList.toggle('on', m.dataset.mod === id));
  isl.style.setProperty('--panel-h', (S.uniformHeight ? 334 : PANEL_H[id]) + 'px');
  // scroll only the tab strip; scrollIntoView would also scroll the clipped island itself
  const on = $(`.tab[data-tab="${id}"]`), strip = $('#strip');
  if (on) { const l = on.offsetLeft - strip.offsetLeft, r = l + on.offsetWidth + 80; if (l < strip.scrollLeft) strip.scrollLeft = l - 8; else if (r > strip.scrollLeft + strip.clientWidth) strip.scrollLeft = r - strip.clientWidth; }
  renderTabNow();
}
function renderTabNow() {
  const t = isl.dataset.tab;
  if (t === 'sholat') renderPrayer(); if (t === 'gaya') loadWalls(); if (t === 'hari') renderCal();
}
$('#strip').addEventListener('click', e => {
  const b = e.target.closest('.tab'); if (!b) return;
  if (b.dataset.act === 'settings') { raf.openSettings(); setMode('collapsed'); return; }
  setTab(b.dataset.tab);
});
const stepTab = d => { const i = TABS.findIndex(t => t[0] === isl.dataset.tab); setTab(TABS[(i + d + TABS.length) % TABS.length][0]); };
$('#dockL').onclick = () => $('#strip').scrollBy({ left: -140 });
$('#dockR').onclick = () => $('#strip').scrollBy({ left: 140 });

/* ================= settings ================= */
const SKINS = {
  klasik: { name: 'Klasik', bg: 'rgba(12,13,16,.92)', sheen: .35, sw: '#0C0D10' },
  aurora: { name: 'Aurora', bg: 'linear-gradient(135deg,rgba(24,46,92,.60),rgba(10,22,44,.66))', sheen: .8, glow: 'rgba(96,165,250,.35)', sw: 'linear-gradient(135deg,#1e3a8a,#0e7490)', adaptive: true },
  kaca: { name: 'Kaca', bg: 'linear-gradient(180deg,rgba(14,16,22,.52),rgba(14,16,22,.42))', sheen: 1, sw: 'linear-gradient(135deg,rgba(255,255,255,.55),rgba(255,255,255,.12))' },
  matcha: { name: 'Matcha', bg: 'rgba(40,64,42,.72)', sheen: .7, sw: '#5f8a5c' },
  senja: { name: 'Senja', bg: 'linear-gradient(120deg,rgba(91,33,182,.66),rgba(234,88,12,.58))', sheen: .7, sw: 'linear-gradient(135deg,#7c3aed,#f97316)' },
  neon: { name: 'Neon', bg: 'rgba(8,8,12,.88)', sheen: .4, glow: 'rgba(232,121,249,.75)', sw: 'linear-gradient(135deg,#e879f9,#22d3ee)', adaptive: true },
  sakura: { name: 'Sakura', bg: 'rgba(120,40,78,.62)', sheen: .8, sw: '#f9a8d4' },
  laut: { name: 'Laut', bg: 'rgba(8,47,92,.70)', sheen: .7, sw: '#0c4a6e' }
};
const asImg = v => v.startsWith('linear') ? v : `linear-gradient(${v},${v})`;
function applySkin() {
  const s = SKINS[S.skin] || SKINS.kaca;
  let bg = s.bg, glow = s.glow || 'transparent';
  if (s.adaptive && albumColors) {          // Aurora / Neon take on the cover colour
    if (S.skin === 'aurora') bg = `linear-gradient(135deg,${rgba(albumColors[0], .58)},${rgba(albumColors[1], .66)})`;
    if (S.skin === 'neon') glow = rgba(albumColors[0], .85);
  }
  isl.style.setProperty('--isl-bg', asImg(bg));
  isl.style.setProperty('--isl-sheen', s.sheen);
  isl.style.setProperty('--isl-glow', glow);
  $('#skinName').textContent = s.name;
  $$('#swatches .sw').forEach(b => b.classList.toggle('on', b.dataset.k === S.skin));
}
$('#swatches').innerHTML = Object.entries(SKINS).map(([k, s]) => `<button class="sw" data-k="${k}" title="${s.name}" aria-label="Tema ${s.name}" style="background:${s.sw}"></button>`).join('');
$('#swatches').addEventListener('click', e => { const b = e.target.closest('.sw'); if (b) raf.setSettings({ skin: b.dataset.k }); });

let tourStarted = false, booted = false;
function applySettings(next) {
  const prev = S; S = { ...RAF_DEFAULTS, ...next };
  isl.dataset.shape = S.shape; isl.dataset.pos = S.position; isl.dataset.dodge = S.dodgePill;
  if (S.dodge !== 'auto' && mode === 'dodge') setMode('collapsed');
  applyIdle();
  applySkin();
  document.documentElement.style.setProperty('--eye', S.eyeColor);
  $$('.robot').forEach(r => r.dataset.acc = S.accessory);
  isl.style.setProperty('--panel-h', (S.uniformHeight ? 334 : PANEL_H[isl.dataset.tab]) + 'px');
  $('#cityTx').textContent = S.city || 'Lokasi';
  renderEye(); renderWater(); renderTodo(); renderShelf(); renderClip();
  if (prev.lat !== S.lat || prev.lon !== S.lon) renderPrayer();
  if (prev.eyeInterval !== S.eyeInterval) eyeNext = S.eyeInterval ? Date.now() + S.eyeInterval * 60000 : 0;
  if (prev.tourDone === true && S.tourDone === false) setTimeout(runTour, 600);   // "Mulai tur" in Settings
  updateGhost(); updateFace();
}
raf.on('settings', applySettings);
raf.on('tour', () => runTour());

let idleSecs = 0;
raf.on('idle', s => { idleSecs = s; applyIdle(); });
function applyIdle() {
  const robotTime = S.robotOnIdle && idleSecs >= (S.robotIdleSeconds || 30);
  isl.dataset.idle = robotTime && S.idle === 'clock-battery' ? 'clock-robot' : S.idle;
}

/* ================= glass: real wallpaper behind the pill ================= */
let geo = { winX: 0, winY: 0, screenW: screen.width, screenH: screen.height }, wallURL = null, wallSize = null;
raf.on('geometry', g => { geo = g; layoutWall(); });
raf.on('wallpaper', url => {
  wallURL = url;
  if (!url) { isl.style.setProperty('--wall-img', 'none'); return; }
  const im = new Image(); im.onload = () => { wallSize = [im.naturalWidth, im.naturalHeight]; layoutWall(); }; im.src = url;
});
function layoutWall() {
  if (!wallURL || !wallSize) return;
  const [iw, ih] = wallSize, k = Math.max(geo.screenW / iw, geo.screenH / ih), w = iw * k, h = ih * k;
  isl.style.setProperty('--wall-img', `url("${wallURL}")`);
  isl.style.setProperty('--wall-size', `${w}px ${h}px`);
  isl.style.setProperty('--wall-pos', `${(geo.screenW - w) / 2 - geo.winX}px ${(geo.screenH - h) / 2 - geo.winY}px`);
}

/* ================= clock & battery ================= */
function tick() {
  const d = new Date(), t = p2(d.getHours()) + '.' + p2(d.getMinutes());
  $$('[data-clock]').forEach(el => el.textContent = t);
  $('#dodgeDate').textContent = `${DS[d.getDay()]} ${d.getDate()} ${MONTHS[d.getMonth()].slice(0, 3)}`;
  checkReminders(d);
}

let batt = null, plugAt = 0, cam = false, mic = false;
if (navigator.getBattery) navigator.getBattery().then(b => {
  batt = b;
  const upd = () => {
    const pct = Math.round(b.level * 100);
    $('#battTx').textContent = pct + '%';
    const ic = $('#battIc'); ic.style.setProperty('--lvl', Math.max(6, pct) + '%');
    ic.classList.toggle('low', pct <= 20 && !b.charging); ic.classList.toggle('chg', b.charging);
    updateFace();
  };
  b.addEventListener('levelchange', upd);
  b.addEventListener('chargingchange', () => { if (b.charging) { plugAt = Date.now(); setTimeout(updateFace, 8100); } upd(); });
  upd();
});
function updateFace() {
  let face = '';
  const h = new Date().getHours();
  if (batt && S.batteryExpression) {
    const lvl = batt.level;
    if (!batt.charging && lvl < 0.10) face = 'critical';
    else if (!batt.charging && lvl <= 0.20) face = 'angry';
    else if (batt.charging && (lvl >= 0.99 || Date.now() - plugAt < 8000)) face = 'happy';
  }
  if (!face && (h >= 23 || h < 5)) face = 'sleepy';
  $$('.robot').forEach(r => r.dataset.face = face);
  let hold = '';
  if (S.robotHolds) hold = cam ? 'camera' : mic ? 'mic' : (batt && batt.charging && Date.now() - plugAt < 8000) ? 'plug' : '';
  $$('.robot').forEach(r => { r.classList.toggle('holding', !!hold); const el = r.querySelector('.hold'); if (el) el.innerHTML = hold ? `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><use href="#i-${hold}"/></svg>` : ''; });
}
setInterval(updateFace, 60000);

/* ================= music ================= */
let media = null, mediaAt = 0, lastKey = '', vol = -1, volHoldUntil = 0, muted = false, lyr = null, albumColors = null, lastLyIdx = -99, sleepAt = 0, sleepMin = 0;
function appName(id) {
  id = (id || '').toLowerCase();
  if (id.includes('spotify')) return 'Spotify'; if (id.includes('chrome')) return 'Chrome'; if (id.includes('msedge')) return 'Edge';
  if (id.includes('firefox')) return 'Firefox'; if (id.includes('zune') || id.includes('media')) return 'Media Player'; if (id.includes('youtube')) return 'YouTube';
  const s = id.split('!')[0].split('\\').pop().replace(/\.exe$/, '').split('_')[0].split('.').pop();
  return s ? s[0].toUpperCase() + s.slice(1) : 'Pemutar';
}
const rgba = (c, a) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
function extractColors(url) {
  const im = new Image();
  im.onload = () => {
    const c = document.createElement('canvas'); c.width = c.height = 8; const x = c.getContext('2d');
    x.drawImage(im, 0, 0, 8, 8); const d = x.getImageData(0, 0, 8, 8).data;
    const avg = (x0, y0) => { let r = 0, g = 0, b = 0; for (let y = y0; y < y0 + 4; y++) for (let xx = x0; xx < x0 + 4; xx++) { const i = (y * 8 + xx) * 4; r += d[i]; g += d[i + 1]; b += d[i + 2]; } return [r / 16, g / 16, b / 16].map(v => Math.round(v)); };
    const boost = c => { const m = (c[0] + c[1] + c[2]) / 3; return c.map(v => Math.max(0, Math.min(255, Math.round(m + (v - m) * 1.5)))); };
    albumColors = [boost(avg(0, 0)), boost(avg(4, 4))];
    isl.style.setProperty('--album-a', rgba(albumColors[0], 1)); isl.style.setProperty('--album-b', rgba(albumColors[1], 1));
    applySkin();
  };
  im.src = url;
}
raf.on('state', st => {
  if (st.vol >= 0 && Date.now() > volHoldUntil) { vol = st.vol; muted = st.muted; renderVol(); }
  if (cam !== !!st.cam || mic !== !!st.mic) { cam = !!st.cam; mic = !!st.mic; updateFace(); }
  const m = st.media && st.media.title ? st.media : null;
  const wasPlaying = media && media.playing;
  media = m; mediaAt = performance.now();
  isl.classList.toggle('has-media', !!m);
  $('#mEmpty').hidden = !!m; $('#mBody').hidden = !m;
  if (!m) { lastKey = ''; updateGhost(); return; }
  if (m.key !== lastKey) {
    lastKey = m.key; lastLyIdx = -99;
    $('#mTitle').textContent = m.title; $('#mSub').textContent = [m.artist, appName(m.app)].filter(Boolean).join(' · ');
    $('#art').style.backgroundImage = m.thumb ? `url("${m.thumb}")` : '';
    if (m.thumb) extractColors(m.thumb); else albumColors = null;
    if (S.musicAutoShow && m.playing && (mode === 'collapsed' || mode === 'dodge')) notify('music', m.title, m.artist || appName(m.app), 3200, { art: m.thumb });
  }
  $('#mPlay use').setAttribute('href', m.playing ? '#i-pause' : '#i-play');
  if (!!wasPlaying !== !!m.playing) updateGhost();
});
raf.on('lyrics', l => { lyr = l; lastLyIdx = -99; });
function curPos() { if (!media) return 0; const p = media.pos + (media.playing ? (performance.now() - mediaAt) / 1000 : 0); return media.dur > 0 ? Math.min(p, media.dur) : p; }
function renderVol() {
  $('#volFill').style.width = Math.round(Math.max(0, vol) * 100) + '%';
  $('#muteBtn use').setAttribute('href', muted || vol === 0 ? '#i-mute' : '#i-vol');
}
function lyricIndex(lines, t) { let i = -1; for (let k = 0; k < lines.length; k++) { if (lines[k].t <= t) i = k; else break; } return i; }
function renderLyrics(pos) {
  const rows = $$('#lyrics .ly');
  if (!lyr || lyr.key !== (media && media.key) || lyr.loading || !lyr.data || !lyr.data.lines.length) {
    const msg = lyr && lyr.loading ? 'Mencari lirik…' : S.lyricsOnline ? 'Lirik tidak tersedia untuk lagu ini' : 'Pencarian lirik online dimatikan';
    if (lastLyIdx !== -50) { lastLyIdx = -50; rows.forEach((r, i) => { r.querySelector('.t').textContent = i === 1 ? msg : ''; r.dataset.t = ''; }); rows[1].classList.add('act'); }
    return;
  }
  const L = lyr.data.lines;
  if (!lyr.data.synced) {
    if (lastLyIdx !== -60) { lastLyIdx = -60; rows.forEach((r, i) => { r.querySelector('.t').textContent = L[i] ? L[i].text : ''; r.dataset.t = ''; r.classList.toggle('act', i === 1); }); }
    return;
  }
  const i = lyricIndex(L, pos + (S.lyricOffset || 0));
  if (i === lastLyIdx) return; lastLyIdx = i;
  rows.forEach(r => {
    const j = i + +r.dataset.k, line = j >= 0 ? L[j] : (j === -1 ? { t: 0, text: '♪' } : null);
    r.querySelector('.t').textContent = line ? line.text : '';
    r.dataset.t = line ? line.t : '';
  });
}
setInterval(() => {
  if (!media) return;
  const pos = curPos();
  $('#mCur').textContent = fmt(pos); $('#mDur').textContent = fmt(media.dur);
  $('#seekFill').style.width = (media.dur > 0 ? pos / media.dur * 100 : 0) + '%';
  renderLyrics(pos);
  if (sleepAt && Date.now() >= sleepAt) { sleepAt = 0; sleepMin = 0; $('#sleepTx').textContent = ''; $('#mSleep').classList.remove('on'); if (media.playing) raf.media('play'); notify('sleep', 'Sleep timer selesai', 'Musik dijeda'); }
}, 250);
$$('[data-media]').forEach(b => b.onclick = () => raf.media(b.dataset.media));
$('#seek').onclick = e => { if (!media || !(media.dur > 0)) return; const r = e.currentTarget.getBoundingClientRect(); const t = (e.clientX - r.left) / r.width * media.dur; raf.media('seek ' + t.toFixed(1)); media.pos = t; mediaAt = performance.now(); };
$('#volTrk').onclick = e => { const r = e.currentTarget.getBoundingClientRect(); vol = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)); volHoldUntil = Date.now() + 1500; raf.media('vol ' + vol.toFixed(2)); renderVol(); };
$('#muteBtn').onclick = () => { muted = !muted; raf.media('mute'); renderVol(); };
$('#lyrics').onclick = e => {
  if (e.target.closest('#lyMore')) { raf.openSettings('musik'); setMode('collapsed'); return; }
  const b = e.target.closest('.ly'); if (!b || b.dataset.t === '' || !media) return;
  const t = Math.max(0, +b.dataset.t - (S.lyricOffset || 0)); raf.media('seek ' + t.toFixed(2)); media.pos = t; mediaAt = performance.now(); lastLyIdx = -99;
};
$('#mSleep').onclick = () => {
  const opts = [0, 15, 30, 60]; sleepMin = opts[(opts.indexOf(sleepMin) + 1) % opts.length];
  sleepAt = sleepMin ? Date.now() + sleepMin * 60000 : 0;
  $('#sleepTx').textContent = sleepMin || ''; $('#mSleep').classList.toggle('on', !!sleepMin);
  notify('sleep', sleepMin ? `Sleep timer ${sleepMin} menit` : 'Sleep timer mati', sleepMin ? 'Musik dijeda pukul ' + hm(new Date().getHours() * 60 + new Date().getMinutes() + sleepMin) : 'Musik terus diputar', 2200, { after: 'expanded' });
};

/* ================= Hari ini ================= */
const today0 = () => { const d = new Date(); return new Date(d.getFullYear(), d.getMonth(), d.getDate()); };
let vy = new Date().getFullYear(), vm = new Date().getMonth(), sel = today0();
const hkey = d => p2(d.getMonth() + 1) + '-' + p2(d.getDate());
function nextHoliday(from) {
  for (let i = 0; i < 370; i++) { const d = new Date(from.getFullYear(), from.getMonth(), from.getDate() + i); if (HOLIDAYS[hkey(d)]) return { d, name: HOLIDAYS[hkey(d)], n: i }; }
  return null;
}
function renderCal() {
  const t = today0();
  $('#calToday').textContent = `${DAYS[t.getDay()]}, ${t.getDate()} ${MONTHS[t.getMonth()]} ${t.getFullYear()}`;
  $('#calTitle').textContent = `${MONTHS[vm]} ${vy}`;
  const first = new Date(vy, vm, 1), off = (first.getDay() + 6) % 7, dim = new Date(vy, vm + 1, 0).getDate();
  const cells = Math.ceil((off + dim) / 7) * 7;
  let h = ['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'].map(d => `<span class="dn">${d}</span>`).join('');
  for (let c = 0; c < cells; c++) {
    const d = new Date(vy, vm, 1 - off + c), out = d.getMonth() !== vm;
    const isT = +d === +t, isS = +d === +sel;
    h += `<button class="d${out ? ' out' : ''}${!out && d.getDay() === 0 ? ' wk' : ''}${!out && HOLIDAYS[hkey(d)] ? ' hol' : ''}${isT ? ' today' : ''}${isS && !isT ? ' sel' : ''}" data-d="${+d}">${d.getDate()}</button>`;
  }
  $('#calGrid').innerHTML = h;
  // events for the selected day
  const same = +sel === +t, label = same ? 'Hari ini' : `${DS[sel.getDay()]}, ${sel.getDate()} ${MONTHS[sel.getMonth()].slice(0, 3)}`;
  $('#evtHead').textContent = label;
  const hol = HOLIDAYS[hkey(sel)];
  const nh = nextHoliday(new Date(t.getFullYear(), t.getMonth(), t.getDate() + 1));
  $('#evt').innerHTML = (hol ? `Libur nasional: <b>${esc(hol)}</b>` : 'Tidak ada acara.') +
    (nh ? `<br><em>Libur: ${esc(nh.name)} · ${DS[nh.d.getDay()]}, ${nh.d.getDate()} ${MONTHS[nh.d.getMonth()].slice(0, 3)} (${nh.n + 1} hari lagi)</em>` : '');
}
$('#calGrid').onclick = e => { const b = e.target.closest('.d'); if (!b) return; sel = new Date(+b.dataset.d); vy = sel.getFullYear(); vm = sel.getMonth(); renderCal(); };
$('#calPrev').onclick = () => { vm--; if (vm < 0) { vm = 11; vy--; } renderCal(); };
$('#calNext').onclick = () => { vm++; if (vm > 11) { vm = 0; vy++; } renderCal(); };
raf.on('weather', w => { $('#wx').hidden = !w && !S.weatherOnline; $('#wxTx').textContent = w ? `${w.temp}° · ${w.text}` : (S.weatherOnline ? 'Cuaca tidak tersedia' : ''); });

function renderTodo() {
  const tasks = S.tasks || [];
  $('#todo').innerHTML = tasks.length ? tasks.map((x, i) => `<div class="it${x.d ? ' done' : ''}"><button class="ck" data-i="${i}" aria-label="Tandai selesai">${x.d ? '<svg class="ic" style="width:10px;height:10px;stroke:#052628;stroke-width:3"><use href="#i-check"/></svg>' : ''}</button><span class="tx">${esc(x.t)}</span><button class="del" data-del="${i}" aria-label="Hapus">${ico('x', 'width:12px;height:12px')}</button></div>`).join('')
    : `<div class="empty"><span class="robot" data-track data-acc="${S.accessory}"><i></i><i></i><b class="acc"></b><span class="hold"></span></span>Belum ada tugas</div>`;
}
function saveTasks(tasks) { S.tasks = tasks; raf.setData({ tasks }); renderTodo(); }
$('#todo').onclick = e => {
  const c = e.target.closest('[data-i]'), d = e.target.closest('[data-del]'); const tasks = [...(S.tasks || [])];
  if (c) { tasks[+c.dataset.i] = { ...tasks[+c.dataset.i], d: !tasks[+c.dataset.i].d }; saveTasks(tasks); }
  if (d) { tasks.splice(+d.dataset.del, 1); saveTasks(tasks); }
};
$('#todoIn').addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.value.trim()) { saveTasks([...(S.tasks || []), { t: e.target.value.trim(), d: false }]); e.target.value = ''; } });

/* ================= Sholat ================= */
const PR_NAMES = ['Subuh', 'Dzuhur', 'Ashar', 'Maghrib', 'Isya'];
$('#stars').innerHTML = [...Array(28)].map(() => `<circle cx="${(Math.random() * 300).toFixed(1)}" cy="${(Math.random() * 100).toFixed(1)}" r="${(Math.random() * .9 + .3).toFixed(2)}" fill="#fff" opacity="${(Math.random() * .6 + .3).toFixed(2)}"/>`).join('');
let prToday = null, prDay = '';
function prayerTimes() {
  const d = new Date(), key = d.toDateString() + S.lat + S.lon;
  if (key !== prDay) { prDay = key; prToday = RafPrayer.compute(d, S.lat, S.lon); }
  return prToday;
}
function renderPrayer() {
  const T = prayerTimes(), d = new Date(), now = d.getHours() * 60 + d.getMinutes() + d.getSeconds() / 60;
  const list = PR_NAMES.map(n => [n, T[n]]);
  let ni = list.findIndex(p => p[1] > now), next, prev;
  if (ni === -1) { ni = 0; next = list[0][1] + 1440; prev = list[4][1]; } else { next = list[ni][1]; prev = ni === 0 ? list[4][1] - 1440 : list[ni - 1][1]; }
  const left = Math.max(0, Math.round(next - now)), f = Math.min(1, Math.max(0, (now - prev) / (next - prev)));
  $('#nxName').textContent = `${list[ni][0]} ${hm(list[ni][1])}`;
  $('#nxCd').textContent = (left >= 60 ? `${Math.floor(left / 60)} j ` : '') + `${left % 60} m lagi`;
  const h = d.getHours() + d.getMinutes() / 60, rise = T.Terbit / 60, set = T.Maghrib / 60;
  const night = h >= set + 1 || h < rise - 1.2, dawn = h >= rise - 1.2 && h < rise + 1, dusk = h >= set - 1.5 && h < set + 1;
  const sky = night ? 'radial-gradient(120% 90% at 50% 120%,#1e3a8a,#0b1230 55%,#060914)' : dawn ? 'linear-gradient(180deg,#1e3a8a,#7c3aed 60%,#fb923c)' : dusk ? 'linear-gradient(180deg,#312e81,#be185d 55%,#f97316)' : 'linear-gradient(180deg,#0369a1,#38bdf8 70%,#bae6fd)';
  $('#sky').style.setProperty('--sky', sky); $('#stars').style.opacity = night || dawn ? 1 : 0;
  const P0 = [16, 118], P1 = [150, -14], P2 = [284, 118], u = 1 - f;
  const x = u * u * P0[0] + 2 * u * f * P1[0] + f * f * P2[0], y = u * u * P0[1] + 2 * u * f * P1[1] + f * f * P2[1];
  const orb = $('#orb'), moon = night || h < rise;
  orb.style.left = (x / 300 * 100) + '%'; orb.style.top = (y / 126 * 100) + '%';
  orb.style.background = moon ? 'radial-gradient(circle at 35% 35%,#fff,#cbd5e1)' : 'radial-gradient(circle,#fff7cc,#facc15)';
  orb.style.boxShadow = moon ? '0 0 16px rgba(226,232,240,.7)' : '0 0 22px rgba(250,204,21,.9)';
  $('#prGrid').innerHTML = list.map((p, i) => `<div class="card${i === ni ? ' nx' : ''}"><span>${p[0]}</span><b class="num">${hm(p[1])}</b></div>`).join('');
}
setInterval(() => { if (isl.dataset.tab === 'sholat' && mode === 'expanded') renderPrayer(); }, 15000);

/* ================= Shelf ================= */
const drop = $('#drop');
function renderShelf() {
  const files = S.shelf || [];
  $('#files').innerHTML = files.map((f, i) => `<span class="chip" draggable="true" data-i="${i}" title="${esc(f.path)}">${ico('file', 'width:12px;height:12px')}<span class="nm">${esc(f.name)}</span><button class="x" data-rm="${i}" aria-label="Hapus dari shelf">${ico('x', 'width:11px;height:11px')}</button></span>`).join('');
  $('#shelfCount').textContent = `Shelf · ${files.length} file`;
  drop.classList.toggle('has', files.length > 0);
  $('#dropTx').textContent = files.length ? 'Seret file keluar ke aplikasi lain, atau tambah file lagi' : 'Seret file ke sini untuk disimpan sementara';
}
function saveShelf(list) { S.shelf = list; raf.setData({ shelf: list }); renderShelf(); }
['dragenter', 'dragover'].forEach(ev => isl.addEventListener(ev, e => {
  if (dragOut) return;
  e.preventDefault();
  if (mode !== 'expanded') setMode('expanded');
  if (isl.dataset.tab !== 'shelf') setTab('shelf');
  if ($('#clip').hidden === false) $('[data-seg="file"]').click();
  drop.classList.add('hot');
}));
isl.addEventListener('dragleave', e => { if (!isl.contains(e.relatedTarget)) drop.classList.remove('hot'); });
isl.addEventListener('drop', e => {
  e.preventDefault(); drop.classList.remove('hot'); if (dragOut) return;
  const add = [...e.dataTransfer.files].map(f => ({ name: f.name, path: raf.filePath(f) })).filter(f => f.path);
  const have = new Set((S.shelf || []).map(f => f.path));
  if (add.length) saveShelf([...(S.shelf || []), ...add.filter(f => !have.has(f.path))]);
});
let dragOut = false;
$('#files').addEventListener('dragstart', e => {
  const c = e.target.closest('[data-i]'); if (!c) return;
  e.preventDefault(); dragOut = true; setTimeout(() => dragOut = false, 1500);
  raf.shelfDrag(S.shelf[+c.dataset.i].path);
});
$('#files').addEventListener('click', e => { const r = e.target.closest('[data-rm]'); if (r) { const l = [...S.shelf]; l.splice(+r.dataset.rm, 1); saveShelf(l); } });
$('#files').addEventListener('dblclick', e => { const c = e.target.closest('[data-i]'); if (c) raf.openPath(S.shelf[+c.dataset.i].path); });
$$('#shelfSeg button').forEach(b => b.onclick = () => { $$('#shelfSeg button').forEach(x => x.classList.toggle('on', x === b)); const c = b.dataset.seg === 'clip'; drop.hidden = c; $('#clip').hidden = !c; });
function ago(t) { const m = Math.round((Date.now() - t) / 60000); return m < 1 ? 'baru' : m < 60 ? m + ' mnt' : Math.round(m / 60) + ' j'; }
function renderClip() {
  const l = S.clipHistory || [];
  $('#clip').innerHTML = l.length ? l.map((c, i) => `<button class="card" data-c="${i}"><span>${esc(c.text.replace(/\s+/g, ' '))}</span><span class="sub">${ago(c.at)}</span></button>`).join('') : '<span class="none">Teks yang kamu salin akan muncul di sini.</span>';
}
raf.on('clip', l => { S.clipHistory = l; renderClip(); });
$('#clip').onclick = e => { const b = e.target.closest('[data-c]'); if (!b) return; raf.clipCopy(S.clipHistory[+b.dataset.c].text); notify('copy', 'Disalin ke clipboard', S.clipHistory[+b.dataset.c].text.slice(0, 60), 1800, { after: 'expanded' }); };
$('#hp').onclick = () => { raf.phone(); notify('phone', 'Membuka Phone Link', 'Sambungkan HP lewat aplikasi Phone Link Windows', 2600, { after: 'expanded' }); };

/* ================= Pengingat mata ================= */
let eyeNext = 0;
function renderEye() {
  const v = S.eyeInterval || 0;
  $$('#eyePills .chip').forEach(b => b.classList.toggle('on', +b.dataset.v === v));
  const s = $('#eyeStatus'); s.textContent = v ? 'Aktif' : 'Mati'; s.classList.toggle('live', !!v);
  const a = $('#eyeAlarm'); a.classList.toggle('amber', !!S.eyeAlarm); a.querySelector('span').textContent = S.eyeAlarm ? 'Alarm menyala' : 'Alarm mati';
  $('#eyeNote').innerHTML = v ? `Setiap <b>${v} menit</b>, lihat benda sejauh 6 meter selama 20 detik.` : 'Pengingat mati. Pilih interval untuk menyalakannya lagi.';
  if (v && !eyeNext) eyeNext = Date.now() + v * 60000;
}
$('#eyePills').onclick = e => { const b = e.target.closest('.chip'); if (b) raf.setSettings({ eyeInterval: +b.dataset.v }); };
$('#eyeAlarm').onclick = () => raf.setSettings({ eyeAlarm: !S.eyeAlarm });
const eyeAlert = () => { if (S.eyeAlarm) chime(); notify('eye', 'Istirahatkan matamu', 'Lihat sejauh 6 meter selama 20 detik', 6000); };
$('#eyeTry').onclick = eyeAlert;

/* ================= Minum ================= */
const L = v => (+v).toLocaleString('id-ID', { maximumFractionDigits: 2 }) + ' L';
function waterToday() { const day = new Date().toDateString(); const w = S.water || {}; return w.day === day ? w : { day, ml: 0 }; }
function waterPlan() { const n = Math.max(1, Math.floor((S.waterEnd - S.waterStart) / S.waterEvery)); return { n, ml: Math.round(S.waterTarget * 1000 / n / 10) * 10 }; }
function renderWater() {
  const w = waterToday(), { n, ml } = waterPlan(), pct = Math.min(100, Math.round(w.ml / (S.waterTarget * 1000) * 100));
  $('#wNow').textContent = L(w.ml / 1000); $('#wOf').textContent = `dari ${L(S.waterTarget)} · ${pct}%`; $('#wLevel').style.height = pct + '%';
  $('#wAdd').textContent = `+${ml} ml`; $('#wFreq').textContent = `${n} kali sehari, sekitar ${ml} ml`;
  $('#sTarget').textContent = L(S.waterTarget); $('#sStart').textContent = hm(S.waterStart); $('#sEnd').textContent = hm(S.waterEnd); $('#sEvery').textContent = S.waterEvery + ' mnt';
  const on = $('#wOn'); on.textContent = S.waterOn ? 'Aktif' : 'Mati'; on.classList.toggle('live', !!S.waterOn);
  $('#wSound').classList.toggle('on', !!S.waterSound);
}
$('#wAdd').onclick = () => { const w = waterToday(); w.ml += waterPlan().ml; S.water = w; raf.setData({ water: w }); renderWater(); };
$('#wOn').onclick = () => raf.setSettings({ waterOn: !S.waterOn });
$$('[data-st]').forEach(b => b.onclick = () => {
  const k = b.dataset.st, d = +b.dataset.d, p = {};
  if (k === 'waterTarget') p[k] = Math.min(5, Math.max(0.5, S.waterTarget + d * 0.25));
  if (k === 'waterStart') p[k] = Math.min(S.waterEnd - 60, Math.max(0, S.waterStart + d * 30));
  if (k === 'waterEnd') p[k] = Math.max(S.waterStart + 60, Math.min(1410, S.waterEnd + d * 30));
  if (k === 'waterEvery') p[k] = Math.min(180, Math.max(15, S.waterEvery + d * 15));
  raf.setSettings(p);
});
const waterAlert = () => { if (S.waterSound) chime(); notify('drop', 'Waktunya minum', `Satu gelas, sekitar ${waterPlan().ml} ml`, 5000); };
$('#wTest').onclick = waterAlert;
$('#wSound').onclick = () => raf.setSettings({ waterSound: !S.waterSound });

/* ================= reminders (eye, water, prayer) ================= */
let lastWaterSlot = -1, lastPrayer = '';
function checkReminders(d) {
  const now = Date.now(), min = d.getHours() * 60 + d.getMinutes();
  if (S.eyeInterval && eyeNext && now >= eyeNext) { eyeNext = now + S.eyeInterval * 60000; eyeAlert(); }
  if (S.waterOn && min >= S.waterStart && min <= S.waterEnd) {
    const slot = Math.floor((min - S.waterStart) / S.waterEvery);
    if (lastWaterSlot === -1) lastWaterSlot = slot;
    else if (slot !== lastWaterSlot) { lastWaterSlot = slot; waterAlert(); }
  }
  const T = prayerTimes();
  for (const n of PR_NAMES) if (T[n] === min && lastPrayer !== n + min) { lastPrayer = n + min; chime(); notify('moon', 'Waktu ' + n, `${hm(T[n])} · ${S.city || ''}`, 8000); }
  if (d.getSeconds() === 0) { if (isl.dataset.tab === 'hari' && mode === 'expanded' && d.getHours() === 0 && d.getMinutes() === 0) renderCal(); renderWater(); }
}

/* ================= Tangkap ================= */
$$('[data-cap]').forEach(b => b.onclick = async () => {
  const m = b.dataset.cap; setMode('collapsed');
  const r = await raf.shot(m);
  if (!r || !r.ok) return notify('x', 'Gagal menangkap layar', (r && r.error) || 'Coba lagi', 3000);
  if (r.file) notify('camera', 'Tangkapan tersimpan', r.file.split('\\').pop() + ' · disalin ke clipboard', 3200);
});

/* ================= Gaya: wallpapers ================= */
let walls = [], wallBusy = false;
async function makeRaflandWalls() {
  const sets = [['#1a1033', '#7C3AED', '#06B6D4', '#F97316'], ['#0f172a', '#1e3a5f', '#0e7490', '#5CE1E6'], ['#3b0764', '#9d174d', '#f59e0b', '#fb7185'],
    ['#052e16', '#166534', '#a3e635', '#0d9488'], ['#111827', '#374151', '#60A5FA', '#94a3b8'], ['#2a0a18', '#be185d', '#f9a8d4', '#7c3aed']];
  const out = [];
  for (let i = 0; i < sets.length; i++) {
    const [bg, a, b, c] = sets[i], cv = document.createElement('canvas'); cv.width = 1920; cv.height = 1080; const x = cv.getContext('2d');
    x.fillStyle = bg; x.fillRect(0, 0, 1920, 1080); x.filter = 'blur(140px)';
    [[a, 380, 220, 520], [b, 1560, 360, 480], [c, 900, 1050, 460]].forEach(([col, cx, cy, r]) => { x.fillStyle = col; x.globalAlpha = .85; x.beginPath(); x.arc(cx, cy, r, 0, Math.PI * 2); x.fill(); });
    out.push({ name: `rafland-${i + 1}.jpg`, url: cv.toDataURL('image/jpeg', 0.92) });
  }
  await raf.wallSaveGenerated(out);
}
async function loadWalls(force) {
  const src = S.wallpaperSource || 'rafland';
  $$('#wpSrc button').forEach(b => b.classList.toggle('on', b.dataset.src === src));
  if (wallBusy || (!force && walls.src === src && walls.length)) return renderThumbs();
  wallBusy = true; $('#thumbs').innerHTML = '<span class="none">Memuat…</span>';
  try {
    let list = await raf.wallList(src);
    if (src === 'rafland' && !list.length) { await makeRaflandWalls(); list = await raf.wallList(src); }
    walls = list; walls.src = src;
  } finally { wallBusy = false; }
  renderThumbs();
}
function renderThumbs() {
  if (!walls.length) {
    $('#thumbs').innerHTML = S.wallpaperSource === 'folder' ? '<button class="chip" id="pickFolder" style="width:auto;aspect-ratio:auto">Pilih folder…</button>' : '<span class="none">Tidak ada wallpaper. Periksa koneksi internet.</span>';
    const pf = $('#pickFolder'); if (pf) pf.onclick = pickFolder; return;
  }
  $('#thumbs').innerHTML = walls.map((w, i) => `<button data-w="${i}" title="${esc(w.title)}" style="background-image:url('${esc(w.thumb).replace(/'/g, '%27')}')"></button>`).join('');
}
async function pickFolder() { const f = await raf.wallPickFolder(); if (f) loadWalls(true); }
$('#wpSrc').onclick = async e => {
  const b = e.target.closest('button'); if (!b) return;
  await raf.setSettings({ wallpaperSource: b.dataset.src });
  if (b.dataset.src === 'folder' && !S.wallpaperFolder) return pickFolder();
  loadWalls(true);
};
async function setWall(i) {
  const w = walls[i]; if (!w) return;
  $('#wpStatus').textContent = 'Mengganti…';
  try { await raf.wallSet(w); $('#wpStatus').textContent = 'Wallpaper diganti'; $$('#thumbs button').forEach((b, k) => b.classList.toggle('on', k === i)); }
  catch { $('#wpStatus').textContent = 'Gagal mengganti'; }
}
$('#thumbs').onclick = e => { const b = e.target.closest('[data-w]'); if (b) setWall(+b.dataset.w); };
$('#wpShuffle').onclick = () => walls.length && setWall(Math.floor(Math.random() * walls.length));
$('#wpReset').onclick = async () => { const ok = await raf.wallReset(); $('#wpStatus').textContent = ok ? 'Wallpaper dikembalikan' : 'Belum ada wallpaper asli tersimpan'; $$('#thumbs button').forEach(b => b.classList.remove('on')); };
$('#wpDark').onclick = () => { const dark = !S.winDark; S.winDark = dark; raf.setData({ winDark: dark }); raf.theme(dark ? 'dark' : 'light'); $('#wpDark').classList.toggle('on', dark); $('#wpStatus').textContent = dark ? 'Mode gelap Windows' : 'Mode terang Windows'; };

/* ================= AI coding approvals ================= */
let aiQueue = [], aiTimer = null;
const AGENTS = { claude: 'Claude Code', gemini: 'Antigravity CLI' };
function describe(req) {
  const t = req.tool || '', inp = req.input || {};
  if (t === 'Bash' || t === 'PowerShell') return ['Izinkan menjalankan perintah ini?', '<span class="p">$</span> ' + esc(inp.command || '')];
  if (/^(Edit|Write|MultiEdit|NotebookEdit)$/.test(t)) return [t === 'Write' ? 'Izinkan menulis file ini?' : 'Izinkan mengubah file ini?', esc(inp.file_path || inp.notebook_path || '')];
  if (t === 'WebFetch' || t === 'WebSearch') return ['Izinkan mengakses web?', esc(inp.url || inp.query || '')];
  if (t.startsWith('mcp__')) return ['Izinkan memakai alat MCP?', esc(t.replace(/^mcp__/, '').replace(/__/g, ' › ')) + '\n' + esc(JSON.stringify(inp).slice(0, 300))];
  return [`Izinkan memakai ${esc(t)}?`, esc(JSON.stringify(inp).slice(0, 400))];
}
function showAI() {
  const req = aiQueue[0]; if (!req) { setMode('collapsed'); return; }
  const [q, cmd] = describe(req);
  const proj = (req.cwd || '').split(/[\\/]/).filter(Boolean).pop();
  $('#aiAgent').textContent = (AGENTS[req.agent] || req.agent) + (proj ? ' · ' + proj : '') + (aiQueue.length > 1 ? ` · +${aiQueue.length - 1}` : '');
  $('#aiQ').innerHTML = q; $('#aiCmd').innerHTML = cmd;
  setMode('alert');
  clearInterval(aiTimer);
  const upd = () => {
    const left = Math.max(0, Math.round((req.expires - Date.now()) / 1000));
    $('#aiLeft').textContent = left + ' dtk'; $('#ringArc').setAttribute('stroke-dashoffset', (56.5 * (1 - left / 110)).toFixed(1));
  };
  upd(); aiTimer = setInterval(upd, 1000);
}
function aiDone(decision) {
  const req = aiQueue.shift(); clearInterval(aiTimer); if (!req) return;
  raf.aiDecide(req.id, decision);
  if (aiQueue.length) showAI();
  else notify(decision === 'allow' ? 'check' : 'x', decision === 'allow' ? 'Disetujui' : 'Ditolak', decision === 'allow' ? 'Claude Code melanjutkan pekerjaannya' : 'Claude Code diberi tahu, aksi tidak dijalankan', 2400, { force: true, after: 'collapsed' });
}
$('#aiOk').onclick = e => { e.stopPropagation(); aiDone('allow'); };
$('#aiDeny').onclick = e => { e.stopPropagation(); aiDone('deny'); };
raf.on('ai:request', req => { aiQueue.push(req); chime('alert'); if (mode !== 'alert') showAI(); else $('#aiAgent').textContent += ''; });
raf.on('ai:notify', n => {
  const name = AGENTS[n.agent] || 'rafLand';
  if (n.kind === 'cancel' || n.kind === 'timeout') {
    const wasHead = aiQueue[0] && aiQueue[0].id === n.id;
    aiQueue = aiQueue.filter(r => r.id !== n.id);
    if (wasHead) { clearInterval(aiTimer); if (aiQueue.length) showAI(); else if (n.kind === 'timeout') notify('term', 'Waktu habis', 'Izin dikembalikan ke terminal ' + name, 3200, { force: true }); else setMode('collapsed'); }
    return;
  }
  if (n.kind === 'done' || n.kind === 'idle') { chime(); notify('term', name + ' selesai', n.message || 'Menunggu input kamu', 4200); }
  if (n.kind === 'update') notify('refresh', 'Pembaruan tersedia', n.message, 5000);
});

/* ================= shortcuts & tour ================= */
raf.on('shortcut', t => { setTab(t); setMode('expanded'); raf.focus(); });
function runTour() {
  if (tourStarted) return; tourStarted = true; setTimeout(() => tourStarted = false, 20000);
  const steps = [['spark', 'Selamat datang di rafLand', 'Island ini selalu ada di atas layarmu'], ['cal', 'Klik island', 'untuk membuka panel fitur'],
    ['music', 'Scroll di atas island', 'mengatur volume, atau pindah tab saat terbuka'], ['eye', 'Klik tengah', `menyembunyikan island ${S.middleHideMinutes} menit`],
    ['gear', 'Ubah semuanya', 'di Pengaturan, lewat ikon gir atau tray']];
  steps.forEach((s, i) => setTimeout(() => notify(s[0], s[1], s[2], 3300), i * 3500));
  setTimeout(() => raf.setSettings({ tourDone: true }), steps.length * 3500);
}

/* ================= boot ================= */
tick(); setInterval(tick, 1000);
raf.getSettings().then(s => { applySettings(s); setTab('musik'); renderCal(); renderPrayer(); });
})();
