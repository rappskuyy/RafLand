//! Network: LRCLIB lyrics, Open-Meteo weather, Bing wallpapers, GitHub release check.
use serde_json::Value;
use std::time::Duration;

const UA: &str = "rafLand/2.4 (desktop app)";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent(UA).build()
}
fn get_json(url: &str) -> Option<Value> { agent().get(url).call().ok()?.into_json().ok() }
fn enc(s: &str) -> String {
    s.bytes().map(|b| match b { b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(), _ => format!("%{b:02X}") }).collect()
}

#[derive(Clone, Debug)]
pub struct Lyric { pub t: f64, pub text: String }

pub fn parse_lrc(s: &str) -> Vec<Lyric> {
    let mut out = vec![];
    for line in s.lines() {
        let mut rest = line; let mut stamps = vec![];
        while let Some(r) = rest.strip_prefix('[') {
            let Some(end) = r.find(']') else { break };
            let tag = &r[..end];
            if let Some((m, sec)) = tag.split_once(':') {
                if let (Ok(m), Ok(sec)) = (m.parse::<f64>(), sec.parse::<f64>()) { stamps.push(m * 60.0 + sec); }
            }
            rest = &r[end + 1..];
        }
        let text = rest.trim();
        for t in stamps { out.push(Lyric { t, text: if text.is_empty() { "♪".into() } else { text.into() } }); }
    }
    out.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
    out
}

/// (synced, lines). Unsynced lyrics come back with t = -1.
pub fn lyrics(title: &str, artist: &str, album: &str, dur: f64) -> Option<(bool, Vec<Lyric>)> {
    let mut url = format!("https://lrclib.net/api/get?track_name={}&artist_name={}", enc(title), enc(artist));
    if !album.is_empty() { url += &format!("&album_name={}", enc(album)); }
    if dur > 0.0 { url += &format!("&duration={}", dur.round()); }
    let mut j = get_json(&url);
    if j.as_ref().and_then(|v| v["syncedLyrics"].as_str()).is_none() {
        let s = get_json(&format!("https://lrclib.net/api/search?q={}", enc(&format!("{artist} {title}"))));
        if let Some(arr) = s.and_then(|v| v.as_array().cloned()) {
            if let Some(hit) = arr.into_iter().find(|x| x["syncedLyrics"].is_string()) { j = Some(hit); }
        }
    }
    let j = j?;
    if let Some(s) = j["syncedLyrics"].as_str() { return Some((true, parse_lrc(s))); }
    j["plainLyrics"].as_str().map(|p| (false, p.lines().filter(|l| !l.trim().is_empty()).map(|l| Lyric { t: -1.0, text: l.into() }).collect()))
}

pub fn weather(lat: f64, lon: f64, fahrenheit: bool) -> Option<String> {
    let url = format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code&timezone=auto{}",
        if fahrenheit { "&temperature_unit=fahrenheit" } else { "" });
    let j = get_json(&url)?;
    let t = j["current"]["temperature_2m"].as_f64()?;
    let code = j["current"]["weather_code"].as_i64().unwrap_or(2);
    let txt = match code {
        0 => "Cerah", 1 => "Cerah berawan", 2 => "Berawan", 3 => "Mendung", 45 | 48 => "Berkabut", 51 | 53 | 55 => "Gerimis",
        61 => "Hujan ringan", 63 => "Hujan", 65 => "Hujan lebat", 80 | 81 => "Hujan lokal", 82 => "Hujan deras", 95..=99 => "Badai petir", _ => "Berawan",
    };
    Some(format!("{}° · {}", t.round(), txt))
}

pub struct BingImage { pub id: String, pub title: String, pub thumb: String, pub full: String }
pub fn bing() -> Vec<BingImage> {
    let Some(j) = get_json("https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt=id-ID") else { return vec![] };
    j["images"].as_array().map(|a| a.iter().filter_map(|im| {
        let url = im["url"].as_str()?;
        Some(BingImage {
            id: im["hsh"].as_str().unwrap_or("x").to_string(),
            title: im["title"].as_str().or(im["copyright"].as_str()).unwrap_or("Bing").to_string(),
            thumb: format!("https://www.bing.com{}", url.replace("_1920x1080", "_400x240")),
            full: format!("https://www.bing.com{url}"),
        })
    }).collect()).unwrap_or_default()
}
pub fn download(url: &str) -> Option<Vec<u8>> {
    let r = agent().get(url).call().ok()?;
    let mut v = vec![];
    std::io::Read::read_to_end(&mut r.into_reader().take(25_000_000), &mut v).ok()?;
    Some(v)
}
use std::io::Read as _;

pub struct Release { pub version: String, pub page: String, pub installer: Option<String> }

/// Latest GitHub release of `repo` (owner/name): version without the leading "v", its web page, and the
/// installer URL. Reads where github.com/<repo>/releases/latest redirects to, which has no hourly limit
/// (the API allows 60 requests an hour per internet connection); the API is only a fallback.
pub fn latest_release(repo: &str) -> Result<Release, String> {
    let repo = repo.trim().trim_start_matches("https://github.com/").trim_end_matches(".git").trim_matches('/').to_string();
    if repo.split('/').filter(|x| !x.is_empty()).count() != 2 { return Err("Isi repo pembaruan dengan format pemilik/nama.".into()); }
    let web = ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent(UA).redirects(0).build();
    match web.get(&format!("https://github.com/{repo}/releases/latest")).call() {
        Ok(r) if (300..400).contains(&r.status()) => {
            let to = r.header("location").unwrap_or("").to_string();
            let Some(tag) = to.split("/releases/tag/").nth(1).map(|t| t.trim_matches('/').to_string()) else {
                // no release published yet: nothing newer exists
                return Ok(Release { version: String::new(), page: format!("https://github.com/{repo}/releases"), installer: None });
            };
            let version = tag.trim_start_matches(['v', 'V']).to_string();
            let installer = Some(format!("https://github.com/{repo}/releases/download/{tag}/rafLand-Setup-{version}.exe"));
            return Ok(Release { version, page: to, installer });
        }
        Err(ureq::Error::Status(404, _)) => return Err("Repo pembaruan tidak ditemukan. Periksa namanya di Pengaturan › Tentang.".into()),
        Ok(_) | Err(ureq::Error::Status(..)) => {}
        Err(_) => return Err("Tidak bisa terhubung ke GitHub. Periksa koneksi internet.".into()),
    }
    let r = agent().get(&format!("https://api.github.com/repos/{repo}/releases/latest")).set("Accept", "application/vnd.github+json").call();
    match r {
        Ok(r) => {
            let j: Value = r.into_json().map_err(|e| e.to_string())?;
            // the .exe installer; prefer x64 builds over arm64 ones
            let exes: Vec<&Value> = j["assets"].as_array().map(|a| a.iter().filter(|x| x["name"].as_str().map(|n| n.to_lowercase().ends_with(".exe")).unwrap_or(false)).collect()).unwrap_or_default();
            let installer = exes.iter().find(|x| !x["name"].as_str().unwrap_or("").to_lowercase().contains("arm64")).or(exes.first())
                .and_then(|x| x["browser_download_url"].as_str()).map(str::to_string);
            Ok(Release { version: j["tag_name"].as_str().unwrap_or("").trim_start_matches(['v', 'V']).to_string(),
                page: j["html_url"].as_str().unwrap_or("").to_string(), installer })
        }
        Err(ureq::Error::Status(404, _)) => Err("Repo pembaruan tidak ditemukan. Periksa namanya di Pengaturan › Tentang.".into()),
        Err(ureq::Error::Status(403 | 429, _)) => Err("GitHub membatasi permintaan sementara. Coba lagi beberapa menit lagi.".into()),
        Err(_) => Err("Tidak bisa terhubung ke GitHub. Periksa koneksi internet.".into()),
    }
}

/// true when `a` is a newer version than `b` ("2.10.0" > "2.9.3").
pub fn newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| v.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (x, y) = (parse(a), parse(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q { return p > q; }
    }
    false
}

/// Downloads a file however long that takes: only a connection that stands still for 30 s counts as broken,
/// and then it continues where it stopped. `progress` gets the bytes so far and in all (0: unknown), once per percent.
fn download_all(url: &str, progress: &dyn Fn(usize, usize)) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(30)).user_agent(UA).build();
    let (mut v, mut total, mut failed, mut shown): (Vec<u8>, usize, u32, u32) = (vec![], 0, 0, 0);
    while failed < 5 {
        if failed > 0 { std::thread::sleep(Duration::from_secs(failed as u64)); }
        let before = v.len();
        let mut q = agent.get(url);
        if before > 0 { q = q.set("Range", &format!("bytes={before}-")); }
        match q.call() {
            Ok(r) => {
                if r.status() != 206 { v.clear(); } // the server starts over
                if let Some(n) = r.header("content-length").and_then(|n| n.parse::<usize>().ok()) { total = v.len() + n; }
                if total > 60_000_000 { return Err("File pembaruan terlalu besar.".into()); }
                let (mut body, mut buf) = (r.into_reader(), [0u8; 16384]);
                let clean = loop {
                    match body.read(&mut buf) {
                        Ok(0) => break true,
                        Ok(n) => {
                            v.extend_from_slice(&buf[..n]);
                            if v.len() > 60_000_000 { return Err("File pembaruan terlalu besar.".into()); }
                            let pct = if total > 0 { (v.len() * 100 / total) as u32 } else { 0 };
                            if pct != shown { shown = pct; progress(v.len(), total); }
                        }
                        Err(_) => break false,
                    }
                };
                if clean && v.len() >= total { return Ok(v); }
            }
            Err(ureq::Error::Status(404, _)) => return Err("Installer tidak ada di halaman rilis GitHub.".into()),
            Err(ureq::Error::Status(416, _)) => v.clear(),
            Err(_) => {}
        }
        failed = if v.len() > before { 1 } else { failed + 1 }; // as long as it gets further, keep going
    }
    Err("Koneksi ke GitHub terputus terus. Coba lagi, atau unduh dari halaman rilis.".into())
}
/// Downloads the installer to %TEMP% and returns its path.
pub fn download_installer(url: &str, version: &str, progress: &dyn Fn(usize, usize)) -> Result<String, String> {
    let bytes = download_all(url, progress)?;
    if bytes.len() < 100_000 || &bytes[..2] != b"MZ" { return Err("File yang diunduh bukan installer Windows.".into()); }
    let p = std::env::temp_dir().join(format!("rafLand-Setup-{version}.exe"));
    std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    /// A server that hangs up in the middle twice; the download has to continue instead of failing.
    #[test]
    fn download_survives_dropped_connections() {
        let data: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x.exe", l.local_addr().unwrap());
        let d = data.clone();
        std::thread::spawn(move || for n in 0..3 {
            let (mut c, _) = l.accept().unwrap();
            let (mut req, mut b) = (String::new(), [0u8; 1024]);
            while !req.contains("\r\n\r\n") { let n = c.read(&mut b).unwrap(); req += &String::from_utf8_lossy(&b[..n]); }
            let from = req.to_lowercase().split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse::<usize>().ok()).unwrap_or(0);
            let rest = &d[from..];
            let _ = write!(c, "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if from > 0 { "206 Partial Content" } else { "200 OK" }, rest.len());
            let _ = c.write_all(if n < 2 { &rest[..rest.len() / 2] } else { rest });
        });
        let last = std::cell::Cell::new(0);
        let got = download_all(&url, &|n, all| last.set(n * 100 / all)).unwrap();
        assert!(got == data);
        assert_eq!(last.get(), 100);
    }
}
