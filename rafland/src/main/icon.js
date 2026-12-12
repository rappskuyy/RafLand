// Draws the rafLand icon (dark glass pill with two blue robot eyes) as a PNG buffer, no image files needed.
const zlib = require('zlib');

function crc32(buf) {
  let c, crc = 0xffffffff;
  for (let n = 0; n < buf.length; n++) {
    c = (crc ^ buf[n]) & 0xff;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crc = (crc >>> 8) ^ c;
  }
  return (crc ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
// signed distance to a rounded rect centred at (cx,cy)
function sdRound(x, y, cx, cy, hw, hh, r) {
  const qx = Math.abs(x - cx) - hw + r, qy = Math.abs(y - cy) - hh + r;
  return Math.min(Math.max(qx, qy), 0) + Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) - r;
}
function makeIcon(size = 256) {
  const px = Buffer.alloc(size * size * 4);
  const s = size / 256;
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const i = (y * size + x) * 4;
    // background squircle
    const d = sdRound(x, y, size / 2, size / 2, 118 * s, 118 * s, 64 * s);
    let a = Math.max(0, Math.min(1, 0.5 - d));
    const t = y / size;
    let r = 18 + 14 * (1 - t), g = 20 + 16 * (1 - t), b = 28 + 26 * (1 - t);
    // top sheen
    if (y < size * 0.42) { const k = (1 - y / (size * 0.42)) * 0.16; r += 255 * k; g += 255 * k; b += 255 * k; }
    // cyan rim
    if (d > -6 * s && d <= 0) { r = r * 0.4 + 92 * 0.6; g = g * 0.4 + 225 * 0.6; b = b * 0.4 + 230 * 0.6; }
    // eyes
    for (const ex of [98, 158]) {
      const de = sdRound(x, y, ex * s, 128 * s, 17 * s, 38 * s, 17 * s);
      const glow = Math.max(0, 1 - Math.max(0, de) / (22 * s)) * 0.45;
      const core = Math.max(0, Math.min(1, 0.5 - de));
      r = r * (1 - glow) + 96 * glow; g = g * (1 - glow) + 165 * glow; b = b * (1 - glow) + 250 * glow;
      r = r * (1 - core) + 120 * core; g = g * (1 - core) + 180 * core; b = b * (1 - core) + 252 * core;
    }
    px[i] = Math.min(255, r); px[i + 1] = Math.min(255, g); px[i + 2] = Math.min(255, b); px[i + 3] = Math.round(a * 255);
  }
  const raw = Buffer.alloc((size * 4 + 1) * size);
  for (let y = 0; y < size; y++) { raw[y * (size * 4 + 1)] = 0; px.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4); }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4); ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
module.exports = { makeIcon };

if (require.main === module) {
  const fs = require('fs'), path = require('path');
  const out = path.join(__dirname, '..', '..', 'assets', 'icon.png');
  fs.writeFileSync(out, makeIcon(256));
  console.log('wrote', out);
}
