// Prayer time calculation (Kemenag RI parameters: Fajr 20°, Isha 18°, Asr Syafi'i, ihtiyat +2 min).
// Based on the standard PrayTimes.org astronomical formulas.
(function (root) {
  const rad = d => d * Math.PI / 180, deg = r => r * 180 / Math.PI;
  const sin = d => Math.sin(rad(d)), cos = d => Math.cos(rad(d)), tan = d => Math.tan(rad(d));
  const asin = x => deg(Math.asin(x)), acos = x => deg(Math.acos(x)), atan2 = (y, x) => deg(Math.atan2(y, x)), acot = x => deg(Math.atan(1 / x));
  const fix = (a, b) => { a = a - b * Math.floor(a / b); return a < 0 ? a + b : a; };

  function julian(y, m, d) {
    if (m <= 2) { y -= 1; m += 12; }
    const A = Math.floor(y / 100), B = 2 - A + Math.floor(A / 4);
    return Math.floor(365.25 * (y + 4716)) + Math.floor(30.6001 * (m + 1)) + d + B - 1524.5;
  }
  function sunPos(jd) {
    const D = jd - 2451545.0;
    const g = fix(357.529 + 0.98560028 * D, 360), q = fix(280.459 + 0.98564736 * D, 360);
    const L = fix(q + 1.915 * sin(g) + 0.020 * sin(2 * g), 360), e = 23.439 - 0.00000036 * D;
    const RA = fix(atan2(cos(e) * sin(L), cos(L)) / 15, 24);
    return { decl: asin(sin(e) * sin(L)), eqt: q / 15 - RA };
  }

  function compute(date, lat, lon, tz) {
    if (tz == null) tz = -date.getTimezoneOffset() / 60;
    const jd = julian(date.getFullYear(), date.getMonth() + 1, date.getDate()) - lon / (15 * 24);
    const midDay = t => fix(12 - sunPos(jd + t).eqt, 24);
    const angleTime = (angle, t, ccw) => {
      const decl = sunPos(jd + t).decl, noon = midDay(t);
      const T = acos((-sin(angle) - sin(decl) * sin(lat)) / (cos(decl) * cos(lat))) / 15;
      return noon + (ccw ? -T : T);
    };
    const asr = (factor, t) => { const decl = sunPos(jd + t).decl; return angleTime(-acot(factor + tan(Math.abs(lat - decl))), t); };

    const h = {
      Subuh: angleTime(20, 5 / 24, true),
      Terbit: angleTime(0.833, 6 / 24, true),
      Dzuhur: midDay(12 / 24),
      Ashar: asr(1, 13 / 24),
      Maghrib: angleTime(0.833, 18 / 24),
      Isya: angleTime(18, 18 / 24)
    };
    const out = {};
    for (const [k, v] of Object.entries(h)) {
      let m = (v + tz - lon / 15) * 60 + (k === 'Terbit' ? -2 : 2);
      out[k] = Math.round(fix(m, 1440));
    }
    return out; // minutes after local midnight
  }
  const api = { compute };
  if (typeof module !== 'undefined') module.exports = api; else root.RafPrayer = api;
})(this);
