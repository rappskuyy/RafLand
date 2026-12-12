//! AI coding bridge.
//! * Claude Code (terminal CLI and the VS Code extension share ~/.claude/settings.json) runs
//!   `rafland.exe --hook <Event>` as a command hook. That small client forwards the hook JSON to
//!   the running island over 127.0.0.1 and prints the island's decision.
//! * The island never approves on its own: on timeout, when the island isn't running, or when the
//!   hook process is killed, nothing is printed and Claude Code shows its normal prompt.
//! * Every request is written to history.jsonl.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const PORT: u16 = 47321;

pub fn token() -> String {
    let f = crate::settings::dir().join("hook-token");
    if let Ok(t) = std::fs::read_to_string(&f) { if t.trim().len() >= 32 { return t.trim().to_string(); } }
    let mut b = [0u8; 24];
    unsafe {
        use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
        let _ = BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    let t: String = b.iter().map(|v| format!("{v:02x}")).collect();
    let _ = std::fs::write(&f, &t);
    t
}

// ------------------------------------------------------------------ requests
#[derive(Clone)]
pub struct Request {
    pub id: u64,
    pub agent: String,
    pub source: String,     // "VS Code" | "Terminal" | ...
    pub project: String,
    pub tool: String,
    pub question: String,
    pub detail: String,     // one-line summary for history
    pub body: String,       // what we show in the code box
    pub expires: std::time::Instant,
    pub timeout: Duration,
    pub pid: u32,
}

pub enum Event {
    Request(Request),
    Cancel(u64, &'static str),   // id, reason (Waktu habis / Dibatalkan)
    Done { agent: String, source: String, message: String },
    Command(String),
}

pub struct Bridge {
    pending: Arc<Mutex<HashMap<u64, Sender<Option<bool>>>>>,
}

fn describe(tool: &str, input: &Value) -> (String, String) {
    let s = |k: &str| input[k].as_str().unwrap_or("").to_string();
    match tool {
        "Bash" | "PowerShell" => ("Izinkan menjalankan perintah ini?".into(), format!("$ {}", s("command"))),
        "Edit" | "MultiEdit" | "NotebookEdit" => ("Izinkan mengubah file ini?".into(), { let f = s("file_path"); if f.is_empty() { s("notebook_path") } else { f } }),
        "Write" => ("Izinkan menulis file ini?".into(), s("file_path")),
        "WebFetch" => ("Izinkan membuka halaman web?".into(), s("url")),
        "WebSearch" => ("Izinkan mencari di web?".into(), s("query")),
        t if t.starts_with("mcp__") => ("Izinkan memakai alat MCP?".into(), format!("{}\n{}", t.trim_start_matches("mcp__").replace("__", " › "), trunc(&input.to_string(), 300))),
        t => (format!("Izinkan memakai {t}?"), trunc(&input.to_string(), 400)),
    }
}
fn trunc(s: &str, n: usize) -> String { if s.chars().count() > n { s.chars().take(n).collect::<String>() + "…" } else { s.to_string() } }

fn pid_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::*;
    if pid == 0 { return true; }
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => { let r = WaitForSingleObject(h, 0); let _ = CloseHandle(h); r == WAIT_TIMEOUT }
            Err(_) => false,
        }
    }
}

impl Bridge {
    /// `emit` is called from server threads; the caller moves the event to the UI thread.
    /// `settings` returns (enabled, allow vscode, allow terminal, timeout seconds).
    pub fn start(emit: Arc<dyn Fn(Event) + Send + Sync>, settings: Arc<dyn Fn() -> (bool, bool, bool, f32) + Send + Sync>) -> Option<Bridge> {
        let server = tiny_http::Server::http(("127.0.0.1", PORT)).ok()?;
        let pending: Arc<Mutex<HashMap<u64, Sender<Option<bool>>>>> = Arc::new(Mutex::new(HashMap::new()));
        let tok = format!("Bearer {}", token());
        let p2 = pending.clone();
        let next_id = Arc::new(Mutex::new(1u64));
        std::thread::spawn(move || {
            for mut req in server.incoming_requests() {
                let auth_ok = req.headers().iter().any(|h| h.field.equiv("Authorization") && h.value.as_str() == tok);
                if !auth_ok { let _ = req.respond(tiny_http::Response::empty(403)); continue; }
                let url = req.url().to_string();
                let q: HashMap<String, String> = url.split_once('?').map(|(_, q)| q.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.replace("%20", " "))).collect()).unwrap_or_default();
                let path = url.split('?').next().unwrap_or("").to_string();
                let mut body = String::new();
                let _ = req.as_reader().take(4_000_000).read_to_string(&mut body);

                if path == "/cmd" {
                    emit(Event::Command(q.get("c").cloned().unwrap_or_default()));
                    let _ = req.respond(tiny_http::Response::from_string("ok"));
                    continue;
                }
                let data: Value = serde_json::from_str(body.trim_start_matches('\u{feff}')).unwrap_or(json!({}));
                let event = data["hook_event_name"].as_str().map(str::to_string).unwrap_or_else(|| path.rsplit('/').next().unwrap_or("").to_string());
                let source = q.get("src").cloned().unwrap_or_else(|| "Terminal".into());
                let agent = "Claude Code".to_string();
                let (enabled, allow_vs, allow_term, timeout) = settings();
                let source_ok = if source.starts_with("VS Code") { allow_vs } else { allow_term };
                if !enabled || !source_ok { let _ = req.respond(tiny_http::Response::empty(204)); continue; }
                let project = data["cwd"].as_str().unwrap_or("").replace('\\', "/").rsplit('/').find(|s| !s.is_empty()).unwrap_or("").to_string();

                match event.as_str() {
                    "PermissionRequest" => {
                        let id = { let mut n = next_id.lock().unwrap(); *n += 1; *n };
                        let tool = data["tool_name"].as_str().unwrap_or("").to_string();
                        let (question, body_txt) = describe(&tool, &data["tool_input"]);
                        let timeout = Duration::from_secs_f32(timeout.clamp(10.0, 110.0));
                        let (tx, rx) = channel();
                        p2.lock().unwrap().insert(id, tx);
                        let pid: u32 = q.get("pid").and_then(|p| p.parse().ok()).unwrap_or(0);
                        emit(Event::Request(Request {
                            id, agent: agent.clone(), source: source.clone(), project: project.clone(), tool: tool.clone(), question,
                            detail: trunc(body_txt.lines().next().unwrap_or(""), 160), body: trunc(&body_txt, 1200),
                            expires: std::time::Instant::now() + timeout, timeout, pid,
                        }));
                        let pend = p2.clone();
                        let emit2 = emit.clone();
                        std::thread::spawn(move || {
                            // wait for the island, but notice if Claude Code gave up (hook process gone)
                            let start = std::time::Instant::now();
                            let decision = loop {
                                match rx.recv_timeout(Duration::from_millis(500)) {
                                    Ok(d) => break d,
                                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                                        if start.elapsed() >= timeout { emit2(Event::Cancel(id, "Waktu habis")); break None; }
                                        if !pid_alive(pid) { emit2(Event::Cancel(id, "Dibatalkan")); break None; }
                                    }
                                    Err(_) => break None,
                                }
                            };
                            pend.lock().unwrap().remove(&id);
                            let resp = match decision {
                                Some(true) => json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}}).to_string(),
                                Some(false) => json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "deny", "message": "Ditolak pengguna lewat rafLand."}}}).to_string(),
                                None => String::new(),
                            };
                            let _ = req.respond(tiny_http::Response::from_string(resp));
                        });
                    }
                    "Stop" => {
                        emit(Event::Done { agent, source, message: if project.is_empty() { "Selesai, menunggu giliranmu".into() } else { format!("Selesai di {project}") } });
                        let _ = req.respond(tiny_http::Response::empty(204));
                    }
                    "Notification" => {
                        let t = data["notification_type"].as_str().unwrap_or("");
                        if t == "idle_prompt" || t == "agent_needs_input" {
                            emit(Event::Done { agent, source, message: data["message"].as_str().unwrap_or("Menunggu input").to_string() });
                        }
                        let _ = req.respond(tiny_http::Response::empty(204));
                    }
                    _ => { let _ = req.respond(tiny_http::Response::empty(204)); }
                }
            }
        });
        Some(Bridge { pending })
    }
    pub fn decide(&self, id: u64, allow: bool) {
        if let Some(tx) = self.pending.lock().unwrap().remove(&id) { let _ = tx.send(Some(allow)); }
    }
    pub fn cancel_all(&self) { for (_, tx) in self.pending.lock().unwrap().drain() { let _ = tx.send(None); } }
}

/// Sends a command to the running island (used by the settings window).
pub fn send_command(c: &str) -> bool {
    ureq::post(&format!("http://127.0.0.1:{PORT}/cmd?c={c}")).set("Authorization", &format!("Bearer {}", token()))
        .timeout(Duration::from_secs(2)).call().is_ok()
}

// ------------------------------------------------------------------ hook client
/// `rafland.exe --hook <Event>`: run by Claude Code. Prints the decision JSON or nothing.
pub fn hook_client(event: &str) {
    let mut raw = vec![];
    let _ = std::io::stdin().read_to_end(&mut raw);
    // Claude Code sends UTF-8; tolerate UTF-16 and BOMs from other callers
    let input = if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        String::from_utf16_lossy(&raw[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else { String::from_utf8_lossy(&raw).into_owned() };
    let input = input.trim_start_matches('\u{feff}').to_string();
    let entry = std::env::var("CLAUDE_CODE_ENTRYPOINT").unwrap_or_default().to_lowercase();
    let term = std::env::var("TERM_PROGRAM").unwrap_or_default().to_lowercase();
    let source = if entry.contains("vscode") { "VS Code" }
        else if term == "vscode" || std::env::var_os("VSCODE_PID").is_some() || std::env::var_os("VSCODE_IPC_HOOK_CLI").is_some() { "VS Code (terminal)" }
        else { "Terminal" };
    if std::env::var_os("RAF_HOOK_DEBUG").is_some() {
        let _ = std::fs::write(std::env::temp_dir().join("rafland-hook-env.txt"),
            format!("entry={entry}\nterm={term}\nsource={source}\nevent={event}\ninput={}\n", trunc(&input, 400)));
    }
    let src = source.replace(' ', "%20");
    let url = format!("http://127.0.0.1:{PORT}/hook/{event}?src={src}&pid={}", std::process::id());
    let r = ureq::post(&url).set("Authorization", &format!("Bearer {}", token())).set("Content-Type", "application/json")
        .timeout(Duration::from_secs(118)).send_string(&input);
    if let Ok(r) = r {
        if let Ok(body) = r.into_string() { if !body.is_empty() { print!("{body}"); } }
    }
}

// ------------------------------------------------------------------ install into Claude Code
fn claude_settings() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".claude").join("settings.json")
}
pub fn claude_settings_path() -> String { claude_settings().to_string_lossy().into_owned() }
fn is_ours(group: &Value) -> bool {
    group["hooks"].as_array().map(|hs| hs.iter().any(|h| {
        h["args"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()) == Some("--hook")
            && h["command"].as_str().map(|c| c.to_lowercase().ends_with("rafland.exe")).unwrap_or(false)
            || h["url"].as_str().map(|u| u.contains("rafland-hook")).unwrap_or(false)
    })).unwrap_or(false)
}
fn read_cfg(p: &PathBuf) -> Result<Value, String> {
    match std::fs::read(p) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{} tidak bisa dibaca: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}
pub fn install_claude() -> Result<(), String> {
    let p = claude_settings();
    let backup = p.with_extension("json.rafland-backup");
    if p.exists() && !backup.exists() { std::fs::copy(&p, &backup).map_err(|e| e.to_string())?; }
    let mut cfg = read_cfg(&p)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    let hook = |ev: &str, timeout: u32| json!({"type": "command", "command": exe, "args": ["--hook", ev], "timeout": timeout});
    let entries = [
        ("PermissionRequest", json!({"matcher": "*", "hooks": [hook("PermissionRequest", 120)]})),
        ("Stop", json!({"hooks": [hook("Stop", 10)]})),
        ("Notification", json!({"matcher": "idle_prompt|agent_needs_input", "hooks": [hook("Notification", 10)]})),
    ];
    if !cfg.is_object() { cfg = json!({}); }
    if !cfg["hooks"].is_object() { cfg["hooks"] = json!({}); }
    for (ev, group) in entries {
        let mut list: Vec<Value> = cfg["hooks"][ev].as_array().cloned().unwrap_or_default().into_iter().filter(|g| !is_ours(g)).collect();
        list.push(group);
        cfg["hooks"][ev] = Value::Array(list);
    }
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    crate::settings::write_atomic(&p, serde_json::to_string_pretty(&cfg).unwrap().as_bytes()).map_err(|e| e.to_string())
}
pub fn uninstall_claude() -> Result<(), String> {
    let p = claude_settings();
    if !p.exists() { return Ok(()); }
    let mut cfg = read_cfg(&p)?;
    let Some(hooks) = cfg["hooks"].as_object_mut() else { return Ok(()) };
    for v in hooks.values_mut() {
        if let Some(a) = v.as_array() { *v = Value::Array(a.iter().filter(|g| !is_ours(g)).cloned().collect()); }
    }
    hooks.retain(|_, v| v.as_array().map(|a| !a.is_empty()).unwrap_or(true));
    if hooks.is_empty() { cfg.as_object_mut().unwrap().remove("hooks"); }
    crate::settings::write_atomic(&p, serde_json::to_string_pretty(&cfg).unwrap().as_bytes()).map_err(|e| e.to_string())
}
pub fn claude_installed() -> bool {
    read_cfg(&claude_settings()).ok().and_then(|c| c["hooks"].as_object().cloned())
        .map(|h| h.values().any(|l| l.as_array().map(|a| a.iter().any(is_ours)).unwrap_or(false))).unwrap_or(false)
}

// ------------------------------------------------------------------ history
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HistEntry { pub ts: u64, pub agent: String, pub source: String, pub project: String, pub tool: String, pub detail: String, pub decision: String }

fn hist_path() -> PathBuf { crate::settings::dir().join("ai-history.jsonl") }
pub fn now_secs() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() }
pub fn hist_append(e: &HistEntry) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(hist_path()) {
        let _ = writeln!(f, "{}", serde_json::to_string(e).unwrap());
    }
}
pub fn hist_read() -> Vec<HistEntry> {
    let mut v: Vec<HistEntry> = std::fs::read_to_string(hist_path()).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.reverse();
    v
}
pub fn hist_clear() { let _ = std::fs::write(hist_path(), ""); }
pub fn hist_prune(days: f32) {
    let cutoff = now_secs().saturating_sub((days.max(1.0) * 86400.0) as u64);
    let all = hist_read();
    if all.iter().all(|e| e.ts >= cutoff) { return; }
    let keep: Vec<String> = all.into_iter().rev().filter(|e| e.ts >= cutoff).map(|e| serde_json::to_string(&e).unwrap()).collect();
    let _ = std::fs::write(hist_path(), keep.join("\n") + if keep.is_empty() { "" } else { "\n" });
}
/// "26 Nov 14.05" in local time.
pub fn fmt_ts(ts: u64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ft_val = ts * 10_000_000 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: ft_val as u32, dwHighDateTime: (ft_val >> 32) as u32 };
    let mut st = SYSTEMTIME::default(); let mut lt = SYSTEMTIME::default();
    unsafe { let _ = FileTimeToSystemTime(&ft, &mut st); let _ = SystemTimeToTzSpecificLocalTime(None, &st, &mut lt); }
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
    format!("{} {} {:02}.{:02}", lt.wDay, M[(lt.wMonth.max(1) - 1) as usize], lt.wHour, lt.wMinute)
}
