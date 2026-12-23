// The characters of the app (rafland-rs/ui/common.slint) as SVG, on the same 44 x 36 grid.
const box = (x, y, w, h, r, f) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${Math.min(r, w / 2, h / 2)}" fill="${f}"/>`;
const fill = (d, f) => `<path d="${d}" fill="${f}"/>`;
const line = (d, c, w) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}"/>`;
const HEADS = {
  mata: '',
  robot: box(21,3,2,6,0,'#94A3B8') + box(19.5,0,5,5,2.5,'EYE') + box(.5,16,5,10,2.5,'#94A3B8') + box(38.5,16,5,10,2.5,'#94A3B8') + box(3,8,38,27,11,'#E8EDF5') + box(7,12,30,18.5,8,'#0B1020'),
  astronot: box(.5,14,5,9,2.5,'#FB923C') + box(38.5,14,5,9,2.5,'#FB923C') + box(3,2,38,33,16,'#F1F5F9') + box(7,7.5,30,21,10,'#13203F') + line('M11 14 C12 11 14.5 9.8 17.5 9.8','#FFFFFF66',1.6),
  kucing: fill('M5 20 L6.5 2.5 C6.7 1 8 0.8 9 1.6 L20 11 Z M39 20 L37.5 2.5 C37.3 1 36 0.8 35 1.6 L24 11 Z','#F6A84C') + fill('M8.6 12 L9.4 6 L14.6 10.4 Z M35.4 12 L34.6 6 L29.4 10.4 Z','#FBC9C2') + box(3.5,8,37,27,13,'#F6A84C')
    + fill('M20.7 8 H23.3 L22.6 13 H21.4 Z M15.5 8.4 L17.6 8 L18.4 11.6 H17.2 Z M28.5 8.4 L26.4 8 L25.6 11.6 H26.8 Z','#D97B22') + fill('M13 30 C13 25.5 18 25 22 25 C26 25 31 25.5 31 30 C31 33.6 26 34 22 34 C18 34 13 33.6 13 30 Z','#FFF3E0') + fill('M20.2 26 H23.8 L22 28 Z','#E2607A')
    + line('M22 28 V29.4 M22 29.4 C21.4 31 19.4 31 18.8 29.8 M22 29.4 C22.6 31 24.6 31 25.2 29.8 M1 24 L9 25.4 M1.4 29.4 L9 28.4 M43 24 L35 25.4 M42.6 29.4 L35 28.4','#7C4A16',1),
  rubah: fill('M4 21 L4.6 1.8 C4.7 0.4 6 0 7 1 L20 11 Z M40 21 L39.4 1.8 C39.3 0.4 38 0 37 1 L24 11 Z','#EE6A2C') + fill('M7.4 11 L7.8 5.4 L13.4 10 Z M36.6 11 L36.2 5.4 L30.6 10 Z','#3B2430') + fill('M3 20 C3 11 11 8 22 8 C33 8 41 11 41 20 C41 25 30 35.5 22 35.5 C14 35.5 3 25 3 20 Z','#F4793A')
    + fill('M3.2 21.6 C8 23.6 14 25 19 24.6 C20.4 24.5 21 25.6 22 25.6 C23 25.6 23.6 24.5 25 24.6 C30 25 36 23.6 40.8 21.6 C39.6 26.6 29.4 35.5 22 35.5 C14.6 35.5 4.4 26.6 3.2 21.6 Z','#FFF7ED') + box(19,29.4,6,4.4,2.2,'#2A1A24'),
  panda: box(1.5,1.5,14,14,7,'#475066') + box(28.5,1.5,14,14,7,'#475066') + box(5,5,7,7,3.5,'#2B3244') + box(32,5,7,7,3.5,'#2B3244') + box(3,6,38,29,14,'#F8FAFC')
    + fill('M10 24 C8.6 18.6 12.4 14.6 16.4 15 C20.4 15.4 20.8 20 19.4 24 C18 28 11.4 28.6 10 24 Z M34 24 C35.4 18.6 31.6 14.6 27.6 15 C23.6 15.4 23.2 20 24.6 24 C26 28 32.6 28.6 34 24 Z','#2B3244') + box(19.6,26,4.8,3.2,1.6,'#2B3244') + line('M22 29 C21.4 31.6 18.8 31.6 18.2 30.2 M22 29 C22.6 31.6 25.2 31.6 25.8 30.2','#2B3244',1.1),
  kelinci: fill('M12 14 C7 4 8 -5 12 -5 C16 -5 18.6 4 18.4 14 Z M32 14 C37 4 36 -5 32 -5 C28 -5 25.4 4 25.6 14 Z','#F5F1FA') + fill('M13 11 C10.6 4 11 -1.6 12.6 -1.6 C14.4 -1.6 15.8 4 15.8 11 Z M31 11 C33.4 4 33 -1.6 31.4 -1.6 C29.6 -1.6 28.2 4 28.2 11 Z','#F9B4C8') + box(4,9,36,26,13,'#F5F1FA') + box(7,25,6.5,4,2,'#FBC7D6') + box(30.5,25,6.5,4,2,'#FBC7D6')
    + fill('M20 25.6 H24 L22 27.8 Z','#EC6A8C') + box(20.2,29,3.6,4,.8,'#FFFFFF') + line('M22 27.8 V29 M22 29 C21.2 30.4 19 30.2 18.4 29 M22 29 C22.8 30.4 25 30.2 25.6 29','#8B6F86',1),
  kodok: box(4.5,3.5,17,17,8.5,'#6CC95F') + box(22.5,3.5,17,17,8.5,'#6CC95F') + box(1.5,13,41,22,11,'#6CC95F') + box(7.5,6.5,11,11,5.5,'#FFFFFF') + box(25.5,6.5,11,11,5.5,'#FFFFFF') + line('M11 24.6 C15 31 29 31 33 24.6','#2F7A34',1.8) + box(4.6,23,5,3.4,1.7,'#F79BB0') + box(34.4,23,5,3.4,1.7,'#F79BB0'),
  hantu: fill('M6 33 V18 C6 8 12.5 2 22 2 C31.5 2 38 8 38 18 V33 C38 35.4 35.6 36 34 34.4 L31.4 32 L28 34.8 C27 35.7 25.8 35.7 24.8 34.8 L22 32.2 L19.2 34.8 C18.2 35.7 17 35.7 16 34.8 L12.6 32 L10 34.4 C8.4 36 6 35.4 6 33 Z','#EEF0FF') + box(9,21,5.4,3.4,1.7,'#F7B7D2') + box(29.6,21,5.4,3.4,1.7,'#F7B7D2') + box(20,22,4,5,2,'#4B4A6B'),
};
const by = (k, o, other) => o[k] ?? other;
function mascot(kind, acc = 'none', face = '') {
  const glow = ['mata', 'robot', 'astronot'].includes(kind), wide = kind === 'mata' || kind === 'kodok';
  const lx = wide ? 13 : 15.5, rx = 44 - lx, cy = by(kind, { mata: 19, kodok: 12, hantu: 16, astronot: 18 }, 21);
  const ew = by(kind, { mata: 9, robot: 6, astronot: 6, panda: 4.6 }, 5), eh = by(kind, { mata: 20, robot: 10, astronot: 10, panda: 5.6 }, 7);
  const top = by(kind, { mata: 7, hantu: 4, astronot: 4, kodok: 2 }, 10), lens = by(kind, { mata: 17, kodok: 15 }, 13.5);
  const happy = face === 'happy', eye = happy ? (glow ? '#22C55E' : kind === 'panda' ? '#86EFAC' : '#15803D') : glow ? '#60A5FA' : kind === 'panda' ? '#F8FAFC' : '#1E1B2E';
  let s = HEADS[kind].replaceAll('EYE', eye);
  s += '<g class="eyes">' + (happy
    ? `<g transform="translate(0 ${cy - 21})">${line(kind === 'mata' ? 'M8 25 C8 14 18 14 18 25 M26 25 C26 14 36 14 36 25' : wide ? 'M9.8 22.6 C9.8 17.6 16.2 17.6 16.2 22.6 M27.8 22.6 C27.8 17.6 34.2 17.6 34.2 22.6' : 'M12 23.4 C12 17.4 19 17.4 19 23.4 M25 23.4 C25 17.4 32 17.4 32 23.4', eye, kind === 'mata' ? 3.4 : 2.2)}</g>`
    : [lx, rx].map(x => box(x - ew / 2, cy - eh / 2, ew, eh, 9, eye) + (glow || kind === 'panda' ? '' : box(x, cy - eh * .36, 1.7, 1.7, 1, '#fff'))).join('')) + '</g>';
  if (acc === 'glasses' || acc === 'sunglasses') {
    const sun = acc === 'sunglasses', f = glow ? '#F8FAFC' : '#111827', h = (sun ? .84 : 1) * lens;
    for (const x of [lx, rx]) s += `<rect x="${x - lens / 2 + .85}" y="${cy - (sun ? .42 : .5) * lens + .85}" width="${lens - 1.7}" height="${h - 1.7}" rx="${sun ? .25 * lens : lens / 2 - .85}" fill="${sun ? '#0B0F1A' : '#FFFFFF2E'}" stroke="${f}" stroke-width="1.7"/>`;
    s += box(lx + lens / 2 - .6, cy - 1.4, rx - lx - lens + 1.2, 1.8, 0, f) + box(lx - lens / 2 - 3, cy - 1.6, 3.6, 1.8, .9, f) + box(rx + lens / 2 - .6, cy - 1.6, 3.6, 1.8, .9, f);
    if (sun) s += `<g transform="translate(0 ${cy - 21})">${line('M12.4 21.6 L15.6 17.6 M27 21.6 L30.2 17.6', '#FFFFFFA0', 1.7)}</g>`;
  }
  const hat = {
    cap: fill('M8 13 C8 4 14 0.6 22 0.6 C30 0.6 36 4 36 13 Z','#EF4444') + fill('M20.6 0.8 C20.6 -0.8 23.4 -0.8 23.4 0.8 Z M22 11 H40 C43.6 11 44.6 14.6 41 14.6 H22 Z','#B91C1C') + box(13,4.6,7,5,2.5,'#FEE2E2'),
    crown: fill('M11 12.6 L9 1.6 L16 6.4 L22 -1.6 L28 6.4 L35 1.6 L33 12.6 Z','#FBBF24') + box(11,9.6,22,3.2,.8,'#D97706') + box(20.4,4.6,3.2,3.2,1.6,'#EF4444'),
    bow: fill('M31 8 C27 1.6 20 0.4 20.4 4.6 L20.8 11.4 C21 15 27.4 13.6 31 8 Z M31 8 C35 1.6 42 0.4 41.6 4.6 L41.2 11.4 C41 15 34.6 13.6 31 8 Z','#F472B6') + box(28.4,5.2,5.2,5.6,2.4,'#DB2777'),
    santa: fill('M9 11 C11 1 19 -3 26 -2 C33 -1 38 4 40 11 L36 12 C35 8.6 33.4 7 31.6 6.4 C33 8 34 9.6 34 12 Z','#E11D2E') + box(6,8.6,30,5.6,2.8,'#FFFFFF') + box(35.4,9,6.6,6.6,3.3,'#FFFFFF'),
  }[acc];
  if (hat) s += `<g transform="translate(0 ${top - 10})">${hat}</g>`;
  if (acc === 'headphone') {
    const y = cy < 17 ? 13 : 15;
    s += line(['mata', 'hantu', 'astronot', 'kodok'].includes(kind) ? 'M2.6 19 C2.6 -5.4 41.4 -5.4 41.4 19' : 'M2.6 21 C2.6 0.6 41.4 0.6 41.4 21', '#CBD5E1', 2.8)
      + [-1.6, 37.6].map(x => box(x, y, 8, 13, 3.6, '#F43F5E')).join('') + [4.2, 37.6].map(x => box(x, y + 1.5, 2.2, 10, 1.1, '#1F2937')).join('');
  }
  return `<svg viewBox="-3 -9 50 50" aria-hidden="true">${s}</svg>`;
}
