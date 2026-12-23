//! The list of things kept in the dock: apps, files and folders of apps. Pure list handling, no Windows calls.
use serde::{Deserialize, Serialize};

/// A pinned app. `key` is "aumid:<id>" for packaged apps, "folder:<n>" for a folder, otherwise the lower-case path.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Pin {
    pub key: String, pub name: String, pub path: String, pub args: String,
    /// App id Windows knows it by; finds its windows when they belong to another exe.
    #[serde(skip_serializing_if = "String::is_empty")] pub id: String,
    /// Contents of a folder.
    #[serde(skip_serializing_if = "Vec::is_empty")] pub items: Vec<Pin>,
}
impl Pin {
    pub fn is_folder(&self) -> bool { self.key.starts_with("folder:") }
    /// Does a window of another exe still belong to this app? Same app id, started by its updater, or the same
    /// program in a versioned folder below the launcher.
    pub fn owns(&self, path: &str, id: &str) -> bool {
        if !id.is_empty() && self.id == id { return true; }
        let (Some((dir, exe)), path) = (self.key.rsplit_once('\\'), path.to_lowercase()) else { return false };
        exe.ends_with(".exe") && path.starts_with(&format!("{dir}\\")) && (exe == "update.exe" || path.ends_with(&format!("\\{exe}")))
    }
}

/// Every app, also those inside folders.
pub fn all(pins: &[Pin]) -> impl Iterator<Item = &Pin> { pins.iter().flat_map(|p| std::iter::once(p).chain(&p.items)) }
pub fn contains(pins: &[Pin], key: &str) -> bool { all(pins).any(|p| p.key == key) }
/// Removes an app wherever it is; a folder that becomes empty goes too.
pub fn take(pins: &mut Vec<Pin>, key: &str) -> Option<Pin> {
    if let Some(i) = pins.iter().position(|p| p.key == key) { return Some(pins.remove(i)); }
    for f in 0..pins.len() {
        if let Some(i) = pins[f].items.iter().position(|p| p.key == key) {
            let p = pins[f].items.remove(i);
            if pins[f].items.is_empty() { pins.remove(f); }
            return Some(p);
        }
    }
    None
}
fn new_folder(pins: &[Pin], items: Vec<Pin>) -> Pin {
    let n = (1..).find(|n| !contains(pins, &format!("folder:{n}"))).unwrap_or(1);
    Pin { key: format!("folder:{n}"), name: "Folder".into(), items, ..Default::default() }
}
/// Puts `app` into the folder `target`, or makes a folder out of it and the app `target`.
pub fn group(pins: &mut Vec<Pin>, app: Pin, target: &str) {
    if app.is_folder() || app.key == target || !pins.iter().any(|p| p.key == target) { return; }
    take(pins, &app.key);
    let Some(i) = pins.iter().position(|p| p.key == target) else { return };
    if pins[i].is_folder() { pins[i].items.push(app); return; }
    let first = pins[i].clone();
    pins[i] = new_folder(pins, vec![first, app]);
}
/// A new folder holding just this app, where the app was (or at the end).
pub fn folder_with(pins: &mut Vec<Pin>, app: Pin) {
    let at = pins.iter().position(|p| p.key == app.key).unwrap_or(pins.len());
    take(pins, &app.key);
    let f = new_folder(pins, vec![app]);
    pins.insert(at.min(pins.len()), f);
}
/// Replaces a folder by its contents.
pub fn ungroup(pins: &mut Vec<Pin>, key: &str) {
    if let Some(i) = pins.iter().position(|p| p.key == key && p.is_folder()) { let f = pins.remove(i); pins.splice(i..i, f.items); }
}

/// What the Windows taskbar had pinned the last time we looked.
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Seen { pub count: usize, pub keys: Vec<String> }
/// Follows changes made in Windows ("Pin to taskbar"/"Unpin"). Only what changed there is touched, so apps
/// that were removed from the dock by hand stay away. `count` includes entries that could not be read.
pub fn follow(pins: &mut Vec<Pin>, seen: &mut Seen, now: Vec<Pin>, count: usize, everything: bool) -> bool {
    let before = pins.clone();
    let keys: Vec<String> = now.iter().map(|p| p.key.clone()).collect();
    for p in now { if (everything || !seen.keys.contains(&p.key)) && !contains(pins, &p.key) { pins.push(p); } }
    if count < seen.count { for k in seen.keys.iter().filter(|k| !keys.contains(k)) { take(pins, k); } }
    *seen = Seen { count, keys };
    *pins != before
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(k: &str) -> Pin { Pin { key: k.into(), name: k.into(), ..Default::default() } }
    fn show(v: &[Pin]) -> String { v.iter().map(|p| if p.is_folder() { format!("[{}]", show(&p.items)) } else { p.key.clone() }).collect::<Vec<_>>().join(" ") }

    #[test]
    fn folders() {
        let mut v = vec![p("a"), p("b"), p("c")];
        group(&mut v, p("a"), "c"); assert_eq!(show(&v), "b [c a]");
        let f = v[1].key.clone();
        group(&mut v, p("x"), &f); assert_eq!(show(&v), "b [c a x]"); // an app that was not pinned yet
        group(&mut v, p("a"), "b"); assert_eq!(show(&v), "[b a] [c x]");
        assert_ne!(v[0].key, v[1].key);
        let g = v[0].clone(); group(&mut v, g, &f); assert_eq!(show(&v), "[b a] [c x]"); // no folders in folders
        assert_eq!(take(&mut v, "c").unwrap().key, "c"); assert_eq!(show(&v), "[b a] [x]");
        take(&mut v, "x"); assert_eq!(show(&v), "[b a]");
        let k = v[0].key.clone(); ungroup(&mut v, &k); assert_eq!(show(&v), "b a");
        folder_with(&mut v, p("b")); assert_eq!(show(&v), "[b] a");
        group(&mut v, p("a"), "nope"); assert_eq!(show(&v), "[b] a"); // nothing gets lost
    }
    #[test]
    fn follows_windows() {
        let (mut v, mut s) = (vec![p("e")], Seen::default());
        assert!(follow(&mut v, &mut s, vec![p("e"), p("a"), p("b")], 3, false)); assert_eq!(show(&v), "e a b");
        take(&mut v, "a");
        assert!(!follow(&mut v, &mut s, vec![p("e"), p("a"), p("b")], 3, false)); assert_eq!(show(&v), "e b"); // removed by hand stays away
        follow(&mut v, &mut s, vec![p("e"), p("a"), p("b"), p("n")], 4, false); assert_eq!(show(&v), "e b n");
        follow(&mut v, &mut s, vec![p("e"), p("a"), p("n")], 4, false); assert_eq!(show(&v), "e b n"); // unreadable, not unpinned
        follow(&mut v, &mut s, vec![p("e"), p("a")], 2, false); assert_eq!(show(&v), "e b");
        follow(&mut v, &mut s, vec![p("e"), p("a")], 2, true); assert_eq!(show(&v), "e b a");
        group(&mut v, p("a"), "b");
        assert!(!follow(&mut v, &mut s, vec![p("e"), p("a")], 2, true)); // already inside a folder
    }
    #[test]
    fn windows_of_other_exes() {
        let d = Pin { key: r"c:\x\discord\update.exe".into(), id: "com.discord".into(), ..Default::default() };
        assert!(d.owns(r"C:\X\Discord\app-1.0\Discord.exe", "")); assert!(d.owns("", "com.discord")); assert!(!d.owns(r"c:\x\other.exe", ""));
        assert!(!p(r"c:\x\a.exe").owns(r"c:\x\b.exe", "")); assert!(p(r"c:\x\a.exe").owns(r"C:\X\9.3\A.exe", ""));
    }
}
