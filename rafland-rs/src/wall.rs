//! Wallpapers: blurred desktop copy for the glass, built-in rafLand wallpapers, folder and Bing sources.
use image::RgbaImage;
use std::path::PathBuf;

pub fn dir() -> PathBuf { let d = crate::settings::dir().join("wallpapers"); let _ = std::fs::create_dir_all(&d); d }

/// Small, blurred copy of the current desktop wallpaper; stretched back up it reads as frosted glass.
pub fn blurred_desktop() -> Option<RgbaImage> {
    let p = crate::sys::wallpaper_path();
    if p.is_empty() { return None; }
    let bytes = std::fs::read(&p).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    drop(bytes);
    let small = img.thumbnail(640, 640 * img.height() / img.width().max(1));
    drop(img);
    Some(image::imageops::fast_blur(&small.to_rgba8(), 7.0))
}

const SETS: [[u32; 4]; 6] = [
    [0x1a1033, 0x7C3AED, 0x06B6D4, 0xF97316], [0x0f172a, 0x1e3a5f, 0x0e7490, 0x5CE1E6], [0x3b0764, 0x9d174d, 0xf59e0b, 0xfb7185],
    [0x052e16, 0x166534, 0xa3e635, 0x0d9488], [0x111827, 0x374151, 0x60A5FA, 0x94a3b8], [0x2a0a18, 0xbe185d, 0xf9a8d4, 0x7c3aed],
];
fn rgb(c: u32) -> [f32; 3] { [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32] }

fn render(set: &[u32; 4], w: u32, h: u32) -> image::RgbImage {
    let bg = rgb(set[0]);
    let blobs = [(rgb(set[1]), 0.20, 0.20, 0.42), (rgb(set[2]), 0.81, 0.33, 0.40), (rgb(set[3]), 0.47, 0.97, 0.40)];
    image::RgbImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = bg;
        for (col, bx, by, r) in blobs.iter() {
            let dx = fx - bx; let dy = (fy - by) * (h as f32 / w as f32);
            let d2 = (dx * dx + dy * dy) / (r * r);
            let a = (-d2 * 2.2).exp() * 0.9;
            for i in 0..3 { c[i] = c[i] * (1.0 - a) + col[i] * a; }
        }
        image::Rgb(c.map(|v| v.clamp(0.0, 255.0) as u8))
    })
}

/// Something to look through when there is no wallpaper.
pub fn fallback() -> RgbaImage { image::DynamicImage::ImageRgb8(render(&SETS[0], 480, 270)).to_rgba8() }

/// Creates the six built-in wallpapers once.
pub fn ensure_builtin() -> Vec<PathBuf> {
    SETS.iter().enumerate().map(|(i, set)| {
        let p = dir().join(format!("rafland-{}.jpg", i + 1));
        if !p.exists() { let _ = render(set, 1920, 1080).save(&p); }
        p
    }).collect()
}

pub fn thumb_of(bytes: &[u8]) -> Option<RgbaImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let t = img.thumbnail(176, 176);
    let (w, h) = (t.width(), t.height());
    let th = (w * 10 / 16).min(h);
    Some(t.crop_imm(0, (h - th) / 2, w, th).to_rgba8())
}

pub struct WallEntry { pub title: String, pub path: String, pub url: String, pub thumb: RgbaImage }

pub fn list(source: &str, folder: &str) -> Vec<WallEntry> {
    match source {
        "bing" => crate::net::bing().into_iter().filter_map(|b| {
            let bytes = crate::net::download(&b.thumb)?;
            Some(WallEntry { title: b.title, path: dir().join(format!("bing-{}.jpg", b.id.chars().filter(|c| c.is_alphanumeric()).collect::<String>())).to_string_lossy().into_owned(), url: b.full, thumb: thumb_of(&bytes)? })
        }).collect(),
        "folder" => {
            let Ok(rd) = std::fs::read_dir(folder) else { return vec![] };
            rd.flatten().filter(|e| e.path().extension().map(|x| matches!(x.to_string_lossy().to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp")).unwrap_or(false))
                .take(30).filter_map(|e| {
                    let p = e.path();
                    let bytes = std::fs::read(&p).ok()?;
                    Some(WallEntry { title: p.file_name()?.to_string_lossy().into_owned(), path: p.to_string_lossy().into_owned(), url: String::new(), thumb: thumb_of(&bytes)? })
                }).collect()
        }
        _ => ensure_builtin().into_iter().filter_map(|p| {
            let bytes = std::fs::read(&p).ok()?;
            Some(WallEntry { title: p.file_name()?.to_string_lossy().into_owned(), path: p.to_string_lossy().into_owned(), url: String::new(), thumb: thumb_of(&bytes)? })
        }).collect(),
    }
}

/// Makes sure the file exists locally (downloads Bing images) and returns its path.
pub fn materialize(path: &str, url: &str) -> Option<String> {
    if !url.is_empty() && !std::path::Path::new(path).exists() {
        let bytes = crate::net::download(url)?;
        std::fs::write(path, bytes).ok()?;
    }
    Some(path.to_string())
}
