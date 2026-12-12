//! Network: LRCLIB lyrics, Open-Meteo weather, Bing wallpapers, GitHub release check.
use serde_json::Value;
use std::time::Duration;

const UA: &str = "rafLand/2.1 (desktop app)";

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

/// Some(latest tag) when a newer release exists, None when up to date or unreachable.
pub fn latest_release(repo: &str) -> Result<String, String> {
    let r = agent().get(&format!("https://api.github.com/repos/{repo}/releases/latest")).set("Accept", "application/vnd.github+json").call();
    match r {
        Ok(r) => { let j: Value = r.into_json().map_err(|e| e.to_string())?; Ok(j["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string()) }
        Err(ureq::Error::Status(404, _)) => Err(format!("Rilis belum ditemukan di GitHub ({repo}).")),
        Err(_) => Err("Tidak bisa terhubung ke GitHub.".into()),
    }
}
