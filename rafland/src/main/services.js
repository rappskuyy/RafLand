// Background services: PowerShell system helper, lyrics (LRCLIB), weather (Open-Meteo), wallpapers.
const { spawn, execFile } = require('child_process');
const { nativeImage, app } = require('electron');
const fs = require('fs');
const path = require('path');
const os = require('os');

const UA = 'rafLand/2.0.0 (desktop app)';

function scriptsDir() {
  return app.isPackaged ? path.join(process.resourcesPath, 'scripts') : path.join(__dirname, '..', '..', 'scripts');
}

// ---------------- system helper ----------------
class Helper {
  constructor(onState) { this.onState = onState; this.proc = null; this.buf = ''; this.restarts = 0; }
  start() {
    const ps = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', path.join(scriptsDir(), 'helper.ps1')],
      { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] });
    this.proc = ps;
    ps.stdout.setEncoding('utf8');
    ps.stdout.on('data', d => {
      this.buf += d;
      let i;
      while ((i = this.buf.indexOf('\n')) >= 0) {
        const line = this.buf.slice(0, i).trim(); this.buf = this.buf.slice(i + 1);
        if (line.startsWith('{')) { try { this.onState(JSON.parse(line)); } catch {} }
      }
    });
    ps.on('exit', () => {
      this.proc = null;
      if (this.stopped || this.restarts++ > 20) return;
      setTimeout(() => this.start(), 2000);
    });
  }
  send(cmd) { try { this.proc && this.proc.stdin.write(cmd + '\n'); } catch {} }
  stop() { this.stopped = true; try { this.proc && this.proc.kill(); } catch {} }
}

// ---------------- lyrics ----------------
const lyricCache = new Map();
function parseLRC(text) {
  const out = [];
  for (const line of (text || '').split(/\r?\n/)) {
    const tags = [...line.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)];
    if (!tags.length) continue;
    const words = line.replace(/\[[^\]]*\]/g, '').trim();
    for (const t of tags) out.push({ t: +t[1] * 60 + +t[2], text: words || '♪' });
  }
  return out.sort((a, b) => a.t - b.t);
}
async function fetchLyrics({ title, artist, album, dur }) {
  const key = `${title}|${artist}`;
  if (lyricCache.has(key)) return lyricCache.get(key);
  let res = null;
  try {
    const q = new URLSearchParams({ track_name: title || '', artist_name: artist || '' });
    if (album) q.set('album_name', album);
    if (dur > 0) q.set('duration', Math.round(dur));
    let r = await fetch('https://lrclib.net/api/get?' + q, { headers: { 'User-Agent': UA } });
    let j = r.ok ? await r.json() : null;
    if (!j || !j.syncedLyrics) {
      r = await fetch('https://lrclib.net/api/search?' + new URLSearchParams({ q: `${artist || ''} ${title || ''}`.trim() }), { headers: { 'User-Agent': UA } });
      const arr = r.ok ? await r.json() : [];
      j = (arr || []).find(x => x.syncedLyrics) || null;
    }
    if (j && j.syncedLyrics) res = { synced: true, lines: parseLRC(j.syncedLyrics) };
    else if (j && j.plainLyrics) res = { synced: false, lines: j.plainLyrics.split(/\r?\n/).filter(Boolean).map(text => ({ t: -1, text })) };
  } catch { res = null; }
  lyricCache.set(key, res);
  return res;
}

// ---------------- weather ----------------
const WMO = { 0: 'Cerah', 1: 'Cerah berawan', 2: 'Berawan', 3: 'Mendung', 45: 'Berkabut', 48: 'Berkabut', 51: 'Gerimis', 53: 'Gerimis', 55: 'Gerimis',
  61: 'Hujan ringan', 63: 'Hujan', 65: 'Hujan lebat', 80: 'Hujan lokal', 81: 'Hujan lokal', 82: 'Hujan deras', 95: 'Badai petir', 96: 'Badai petir', 99: 'Badai petir' };
async function fetchWeather(lat, lon) {
  try {
    const q = new URLSearchParams({ latitude: lat, longitude: lon, current: 'temperature_2m,weather_code,is_day', timezone: 'auto' });
    const r = await fetch('https://api.open-meteo.com/v1/forecast?' + q, { headers: { 'User-Agent': UA } });
    const j = await r.json();
    return { temp: Math.round(j.current.temperature_2m), text: WMO[j.current.weather_code] || 'Berawan', code: j.current.weather_code };
  } catch { return null; }
}

// ---------------- wallpapers ----------------
function currentWallpaperPath() {
  return new Promise(resolve => {
    execFile('reg', ['query', 'HKCU\\Control Panel\\Desktop', '/v', 'WallPaper'], { windowsHide: true }, (err, out) => {
      const m = !err && /WallPaper\s+REG_SZ\s+(.+)/i.exec(out || '');
      let p = m ? m[1].trim() : '';
      if (!p || !fs.existsSync(p)) p = path.join(process.env.APPDATA || '', 'Microsoft', 'Windows', 'Themes', 'TranscodedWallpaper');
      resolve(fs.existsSync(p) ? p : '');
    });
  });
}
// A tiny downscaled copy: stretched back up by the island it reads as a soft blur of the real desktop.
async function blurredWallpaper() {
  const p = await currentWallpaperPath();
  if (!p) return null;
  let img = nativeImage.createFromPath(p);
  if (img.isEmpty()) { try { img = nativeImage.createFromBuffer(fs.readFileSync(p)); } catch { return null; } }
  if (img.isEmpty()) return null;
  return img.resize({ width: 96, quality: 'good' }).toDataURL();
}
function wallDir() { const d = path.join(app.getPath('userData'), 'wallpapers'); fs.mkdirSync(d, { recursive: true }); return d; }
async function listBing() {
  const r = await fetch('https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt=id-ID', { headers: { 'User-Agent': UA } });
  const j = await r.json();
  return (j.images || []).map(im => ({ id: im.hsh || im.startdate, title: im.title || im.copyright || 'Bing',
    thumb: 'https://www.bing.com' + im.url.replace(/_1920x1080/, '_400x240'), full: 'https://www.bing.com' + im.url, remote: true }));
}
async function downloadTo(url, file) {
  const r = await fetch(url, { headers: { 'User-Agent': UA } });
  if (!r.ok) throw new Error('download failed');
  fs.writeFileSync(file, Buffer.from(await r.arrayBuffer()));
  return file;
}
function listFolder(dir) {
  try {
    return fs.readdirSync(dir).filter(f => /\.(jpe?g|png|bmp|webp)$/i.test(f)).slice(0, 40)
      .map(f => { const full = path.join(dir, f); return { id: full, title: f, thumb: 'file:///' + full.replace(/\\/g, '/'), full }; });
  } catch { return []; }
}
function listGenerated() {
  return fs.readdirSync(wallDir()).filter(f => f.startsWith('rafland-')).sort()
    .map(f => { const full = path.join(wallDir(), f); return { id: full, title: f, thumb: 'file:///' + full.replace(/\\/g, '/'), full }; });
}
function saveDataURL(name, dataURL) {
  const file = path.join(wallDir(), name);
  fs.writeFileSync(file, Buffer.from(dataURL.split(',')[1], 'base64'));
  return file;
}

module.exports = { Helper, fetchLyrics, fetchWeather, currentWallpaperPath, blurredWallpaper, listBing, downloadTo, listFolder, listGenerated, saveDataURL, wallDir, scriptsDir };
