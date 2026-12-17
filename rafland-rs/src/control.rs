//! Control panel backend: screen brightness (WMI), Wi-Fi and Bluetooth radios, mobile hotspot and microphone.
//! Every call can block for a while, so everything runs on one worker thread.

use std::sync::mpsc::{channel, Receiver, Sender};

use windows::core::{w, Result, BSTR, VARIANT};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager as Tether, TetheringOperationStatus, TetheringOperationalState};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eCapture, eCommunications, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Wmi::*;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct State {
    /// 0..1, None when the display can't be controlled.
    pub brightness: Option<f32>,
    /// None = no such adapter.
    pub wifi: Option<bool>,
    pub network: String,
    pub bluetooth: Option<bool>,
    pub hotspot: Option<bool>,
    pub hotspot_name: String,
    pub hotspot_clients: u32,
    /// None = no microphone; Some(true) = muted.
    pub mic_muted: Option<bool>,
}

pub enum Cmd { Refresh, Brightness(f32), Wifi(bool), Bluetooth(bool), Hotspot(bool), MicMute(bool), CopyHotspotKey }
pub enum Reply { State(State), Error(String), HotspotKey(String) }

pub fn start(emit: impl Fn(Reply) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || run(rx, emit));
    tx
}

fn run(rx: Receiver<Cmd>, emit: impl Fn(Reply)) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mut wmi: Option<Wmi> = None;
    while let Ok(first) = rx.recv() {
        // take everything queued: dragging a slider only needs the last value
        let (mut bright, mut refresh, mut rest) = (None, false, vec![]);
        for c in std::iter::once(first).chain(rx.try_iter()) {
            match c { Cmd::Brightness(v) => bright = Some(v), Cmd::Refresh => refresh = true, c => rest.push(c) }
        }
        if wmi.is_none() { wmi = Wmi::connect().ok(); }
        if let (Some(v), Some(w)) = (bright, &wmi) {
            if w.set_brightness(v).is_err() { wmi = None; emit(Reply::Error("Kecerahan layar ini tidak bisa diatur".into())); }
        }
        for c in rest {
            refresh = true;
            let err = match c {
                Cmd::Wifi(on) => set_radio(RadioKind::WiFi, on).err().map(|e| format!("Wi-Fi: {e}")),
                Cmd::Bluetooth(on) => set_radio(RadioKind::Bluetooth, on).err().map(|e| format!("Bluetooth: {e}")),
                Cmd::Hotspot(on) => set_hotspot(on).err().map(|e| format!("Hotspot: {e}")),
                Cmd::MicMute(m) => mic().and_then(|v| unsafe { v.SetMute(m, std::ptr::null()) }).err().map(|_| "Mikrofon tidak ditemukan".into()),
                Cmd::CopyHotspotKey => match tether().and_then(|t| t.GetCurrentAccessPointConfiguration()).and_then(|c| c.Passphrase()) {
                    Ok(k) => { emit(Reply::HotspotKey(k.to_string())); None }
                    Err(_) => Some("Sandi hotspot tidak bisa dibaca".into()),
                },
                _ => None,
            };
            if let Some(e) = err { emit(Reply::Error(e)); }
        }
        if refresh { emit(Reply::State(read(wmi.as_ref()))); }
    }
}

fn read(wmi: Option<&Wmi>) -> State {
    let mut s = State { brightness: wmi.and_then(|w| w.brightness().ok().flatten()), ..Default::default() };
    for r in radios() {
        let on = r.State().is_ok_and(|x| x == RadioState::On);
        match r.Kind() {
            Ok(RadioKind::WiFi) => s.wifi = Some(s.wifi.unwrap_or(false) || on),
            Ok(RadioKind::Bluetooth) => s.bluetooth = Some(s.bluetooth.unwrap_or(false) || on),
            _ => {}
        }
    }
    if let Ok(p) = NetworkInformation::GetInternetConnectionProfile() {
        if p.IsWlanConnectionProfile().unwrap_or(false) { s.network = p.ProfileName().map(|n| n.to_string()).unwrap_or_default(); }
    }
    if let Ok(t) = tether() {
        s.hotspot = Some(t.TetheringOperationalState().is_ok_and(|x| x == TetheringOperationalState::On));
        s.hotspot_name = t.GetCurrentAccessPointConfiguration().and_then(|c| c.Ssid()).map(|n| n.to_string()).unwrap_or_default();
        s.hotspot_clients = t.ClientCount().unwrap_or(0);
    }
    s.mic_muted = mic().and_then(|v| unsafe { v.GetMute() }).ok().map(|b| b.as_bool());
    s
}

// ---------------------------------------------------------------- radios
fn radios() -> Vec<Radio> {
    Radio::GetRadiosAsync().and_then(|o| o.get()).map(|v| v.into_iter().collect()).unwrap_or_default()
}
fn set_radio(kind: RadioKind, on: bool) -> std::result::Result<(), &'static str> {
    let denied = "Windows menolak perubahan ini";
    if Radio::RequestAccessAsync().and_then(|o| o.get()).map_err(|_| denied)? != RadioAccessStatus::Allowed { return Err(denied); }
    let mut found = false;
    for r in radios().into_iter().filter(|r| r.Kind().is_ok_and(|k| k == kind)) {
        found = true;
        let st = if on { RadioState::On } else { RadioState::Off };
        if r.SetStateAsync(st).and_then(|o| o.get()).map_err(|_| denied)? != RadioAccessStatus::Allowed { return Err(denied); }
    }
    if found { Ok(()) } else { Err("adapter tidak ditemukan") }
}

// ---------------------------------------------------------------- hotspot
fn tether() -> Result<Tether> {
    Tether::CreateFromConnectionProfile(&NetworkInformation::GetInternetConnectionProfile()?)
}
fn set_hotspot(on: bool) -> std::result::Result<(), &'static str> {
    let t = tether().map_err(|_| "sambungkan internet dulu")?;
    let r = if on { t.StartTetheringAsync() } else { t.StopTetheringAsync() }.and_then(|o| o.get()).and_then(|r| r.Status()).map_err(|_| "gagal diubah")?;
    match r {
        TetheringOperationStatus::Success => Ok(()),
        TetheringOperationStatus::WiFiDeviceOff => Err("nyalakan Wi-Fi dulu"),
        TetheringOperationStatus::MobileBroadbandDeviceOff => Err("data seluler mati"),
        TetheringOperationStatus::OperationInProgress => Err("masih diproses, coba lagi"),
        _ => Err("ditolak oleh Windows atau driver"),
    }
}

// ---------------------------------------------------------------- microphone
fn mic() -> Result<IAudioEndpointVolume> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        en.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None)
    }
}

// ---------------------------------------------------------------- brightness
struct Wmi(IWbemServices);
impl Wmi {
    fn connect() -> Result<Wmi> {
        unsafe {
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let e = BSTR::new();
            let svc = loc.ConnectServer(&BSTR::from("ROOT\\WMI"), &e, &e, &e, 0, &e, None)?;
            CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            Ok(Wmi(svc))
        }
    }
    fn first(&self, class: &str) -> Result<Option<IWbemClassObject>> {
        unsafe {
            let q = BSTR::from(format!("SELECT * FROM {class} WHERE Active=TRUE"));
            let en = self.0.ExecQuery(&BSTR::from("WQL"), &q, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
            let (mut row, mut n) = ([None], 0);
            en.Next(3000, &mut row, &mut n).ok()?;
            Ok(row[0].take())
        }
    }
    fn brightness(&self) -> Result<Option<f32>> {
        let Some(o) = self.first("WmiMonitorBrightness")? else { return Ok(None) };
        let mut v = VARIANT::default();
        unsafe { o.Get(w!("CurrentBrightness"), 0, &mut v, None, None)?; }
        Ok(Some(i32::try_from(&v)? as f32 / 100.0))
    }
    fn set_brightness(&self, v: f32) -> Result<()> {
        let o = self.first("WmiMonitorBrightnessMethods")?.ok_or_else(windows::core::Error::empty)?;
        unsafe {
            let mut path = VARIANT::default();
            o.Get(w!("__PATH"), 0, &mut path, None, None)?;
            let (mut class, mut sig) = (None, None);
            self.0.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut class), None)?;
            class.ok_or_else(windows::core::Error::empty)?.GetMethod(w!("WmiSetBrightness"), 0, &mut sig, std::ptr::null_mut())?;
            let args = sig.ok_or_else(windows::core::Error::empty)?.SpawnInstance(0)?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            args.Put(w!("Brightness"), 0, &VARIANT::from((v.clamp(0.0, 1.0) * 100.0).round() as u8), 0)?;
            self.0.ExecMethod(&BSTR::try_from(&path)?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &args, None, None)
        }
    }
}

/// 0 = offline, 1 = Wi-Fi, 2 = cable or other.
pub fn network_kind() -> u8 {
    match NetworkInformation::GetInternetConnectionProfile() { Ok(p) => if p.IsWlanConnectionProfile().unwrap_or(false) { 1 } else { 2 }, Err(_) => 0 }
}
