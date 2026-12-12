//! Prayer times (PrayTimes.org formulas). Methods: Kemenag (20°/18°), MWL (18°/17°), ISNA (15°/15°), Umm al-Qura (18.5° / 90 min).

fn rad(d: f64) -> f64 { d.to_radians() }
fn deg(r: f64) -> f64 { r.to_degrees() }
fn fix(a: f64, b: f64) -> f64 { let a = a - b * (a / b).floor(); if a < 0.0 { a + b } else { a } }

fn julian(mut y: i32, mut m: i32, d: i32) -> f64 {
    if m <= 2 { y -= 1; m += 12; }
    let a = (y as f64 / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y as f64 + 4716.0)).floor() + (30.6001 * (m as f64 + 1.0)).floor() + d as f64 + b - 1524.5
}
fn sun(jd: f64) -> (f64, f64) {
    let d = jd - 2451545.0;
    let g = fix(357.529 + 0.98560028 * d, 360.0);
    let q = fix(280.459 + 0.98564736 * d, 360.0);
    let l = fix(q + 1.915 * rad(g).sin() + 0.020 * rad(2.0 * g).sin(), 360.0);
    let e = 23.439 - 0.00000036 * d;
    let ra = fix(deg((rad(e).cos() * rad(l).sin()).atan2(rad(l).cos())) / 15.0, 24.0);
    (deg((rad(e).sin() * rad(l).sin()).asin()), q / 15.0 - ra)
}

/// Returns minutes after local midnight for [Subuh, Terbit, Dzuhur, Ashar, Maghrib, Isya].
pub fn compute(y: i32, m: i32, d: i32, lat: f64, lon: f64, tz: f64, method: &str, hanafi: bool, ihtiyat: f64) -> [i32; 6] {
    let jd = julian(y, m, d) - lon / (15.0 * 24.0);
    let mid = |t: f64| fix(12.0 - sun(jd + t).1, 24.0);
    let angle_time = |angle: f64, t: f64, ccw: bool| {
        let decl = sun(jd + t).0;
        let noon = mid(t);
        let v = ((-rad(angle).sin() - rad(decl).sin() * rad(lat).sin()) / (rad(decl).cos() * rad(lat).cos())).clamp(-1.0, 1.0);
        let tt = deg(v.acos()) / 15.0;
        noon + if ccw { -tt } else { tt }
    };
    let asr = |factor: f64, t: f64| {
        let decl = sun(jd + t).0;
        let a = -deg((1.0 / (factor + rad((lat - decl).abs()).tan())).atan());
        angle_time(a, t, false)
    };
    let (fajr, isha) = match method { "mwl" => (18.0, 17.0), "isna" => (15.0, 15.0), "umm" => (18.5, 0.0), _ => (20.0, 18.0) };
    let maghrib = angle_time(0.833, 18.0 / 24.0, false);
    let h = [
        angle_time(fajr, 5.0 / 24.0, true),
        angle_time(0.833, 6.0 / 24.0, true),
        mid(12.0 / 24.0),
        asr(if hanafi { 2.0 } else { 1.0 }, 13.0 / 24.0),
        maghrib,
        if method == "umm" { maghrib + 1.5 } else { angle_time(isha, 18.0 / 24.0, false) },
    ];
    let mut out = [0; 6];
    for (i, v) in h.iter().enumerate() {
        let adj = if i == 1 { -ihtiyat } else { ihtiyat };
        out[i] = fix((v + tz - lon / 15.0) * 60.0 + adj, 1440.0).round() as i32 % 1440;
    }
    out
}
