//! The many small switches of Windows that are one value in the registry of the user.
use crate::util::{reg_bytes, reg_keys, reg_set_bytes, reg_set_text, reg_set_u32, reg_text, reg_u32};
use smooth_core::night::{self, Night};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Knob {
    Advertising,
    SiteLanguages,
    Launches,
    Tailored,
    OnlineSpeech,
    GameMode,
    GameBar,
    Captures,
    StorageSense,
    CleanTemp,
    TouchTap,
    TouchScroll,
    TouchZoom,
    Clipboard,
    Spelling,
    Autocorrect,
    Predictions,
    Mono,
    Proxy,
    /// Tips and more on the lock screen.
    Facts,
    /// What notifications may do, and those of Windows itself.
    Sounds,
    Locked,
    LockedCalls,
    Welcome,
    Suggestions,
    Tips,
}
struct Place {
    path: &'static str,
    names: &'static [&'static str],
    on: u32,
    off: u32,
    /// What Windows does when nothing is written there.
    usual: bool,
}
impl Knob {
    pub const ALL: [Knob; 26] = [
        Knob::Advertising,
        Knob::SiteLanguages,
        Knob::Launches,
        Knob::Tailored,
        Knob::OnlineSpeech,
        Knob::GameMode,
        Knob::GameBar,
        Knob::Captures,
        Knob::StorageSense,
        Knob::CleanTemp,
        Knob::TouchTap,
        Knob::TouchScroll,
        Knob::TouchZoom,
        Knob::Clipboard,
        Knob::Spelling,
        Knob::Autocorrect,
        Knob::Predictions,
        Knob::Mono,
        Knob::Proxy,
        Knob::Facts,
        Knob::Sounds,
        Knob::Locked,
        Knob::LockedCalls,
        Knob::Welcome,
        Knob::Suggestions,
        Knob::Tips,
    ];
    fn place(self) -> Place {
        let p = |path, names, usual| Place { path, names, on: 1, off: 0, usual };
        match self {
            Knob::Advertising => p(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", &["Enabled"], true),
            // Written as an opt-out.
            Knob::SiteLanguages => Place { on: 0, off: 1, ..p(r"Control Panel\International\User Profile", &["HttpAcceptLanguageOptOut"], true) },
            Knob::Launches => p(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", &["Start_TrackProgs"], true),
            Knob::Tailored => p(r"Software\Microsoft\Windows\CurrentVersion\Privacy", &["TailoredExperiencesWithDiagnosticDataEnabled"], false),
            Knob::OnlineSpeech => p(r"Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy", &["HasAccepted"], false),
            Knob::GameMode => p(r"Software\Microsoft\GameBar", &["AutoGameModeEnabled", "AllowAutoGameMode"], true),
            Knob::GameBar => p(r"Software\Microsoft\GameBar", &["UseNexusForGameBarEnabled"], true),
            Knob::Captures => p(r"Software\Microsoft\Windows\CurrentVersion\GameDVR", &["HistoricalCaptureEnabled"], false),
            Knob::StorageSense => p(SENSE, &["01"], false),
            Knob::CleanTemp => p(SENSE, &["04"], true),
            Knob::TouchTap => p(PAD, &["TapsEnabled"], true),
            Knob::TouchScroll => p(PAD, &["PanEnabled"], true),
            Knob::TouchZoom => p(PAD, &["ZoomEnabled"], true),
            Knob::Clipboard => p(r"Software\Microsoft\Clipboard", &["EnableClipboardHistory"], false),
            Knob::Spelling => p(r"Software\Microsoft\TabletTip\1.7", &["EnableSpellchecking"], true),
            Knob::Autocorrect => p(r"Software\Microsoft\TabletTip\1.7", &["EnableAutocorrection"], true),
            Knob::Predictions => p(r"Software\Microsoft\Input\Settings", &["EnableHwkbTextPrediction"], false),
            Knob::Mono => p(r"Software\Microsoft\Multimedia\Audio", &["AccessibilityMonoMixState"], false),
            Knob::Sounds => p(NOTIFY, &["NOC_GLOBAL_SETTING_ALLOW_NOTIFICATION_SOUND"], true),
            Knob::Locked => p(NOTIFY, &["NOC_GLOBAL_SETTING_ALLOW_TOASTS_ABOVE_LOCK"], true),
            Knob::LockedCalls => p(NOTIFY, &["NOC_GLOBAL_SETTING_ALLOW_CRITICAL_TOASTS_ABOVE_LOCK"], true),
            Knob::Welcome => p(CONTENT, &["SubscribedContent-310093Enabled"], true),
            Knob::Suggestions => p(r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", &["ScoobeSystemSettingEnabled"], true),
            Knob::Tips => p(CONTENT, &["SubscribedContent-338389Enabled"], true),
            Knob::Facts => p(CONTENT, &["RotatingLockScreenOverlayEnabled", "SubscribedContent-338387Enabled"], true),
            Knob::Proxy => p(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings", &["ProxyEnable"], false),
        }
    }
    pub fn is_on(self) -> bool {
        let p = self.place();
        reg_u32(HKEY_CURRENT_USER, p.path, p.names[0]).map_or(p.usual, |v| v != p.off)
    }
    pub fn set(self, on: bool) -> bool {
        let p = self.place();
        let done = p.names.iter().all(|n| reg_set_u32(HKEY_CURRENT_USER, p.path, n, if on { p.on } else { p.off }).is_ok());
        match self {
            Knob::Proxy => refresh_proxy(),
            _ => tell(p.path),
        }
        done
    }
}
const NOTIFY: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const CONTENT: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const SENSE: &str = r"Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy";
const PAD: &str = r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad";

/// Whoever keeps these in mind reads them again.
pub(crate) fn tell(what: &str) {
    let what = HSTRING::from(what);
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}
#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(session: *const core::ffi::c_void, option: u32, buffer: *const core::ffi::c_void, len: u32) -> BOOL;
}
fn refresh_proxy() {
    // Something has changed, and: read it again.
    for option in [39, 37] {
        let _ = unsafe { InternetSetOptionW(std::ptr::null(), option, std::ptr::null(), 0) };
    }
}
/// The address of the proxy, if one was ever written down.
pub fn proxy() -> String {
    reg_text(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Internet Settings", "ProxyServer").unwrap_or_default()
}
/// Everything goes through this address once the proxy is on. An empty one switches it off, too.
pub fn set_proxy(address: &str) -> bool {
    let a = address.trim();
    if a.contains(char::is_whitespace) || a.len() > 1000 {
        return false;
    }
    let done = reg_set_text(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Internet Settings", "ProxyServer", a).is_ok();
    done && if a.is_empty() {
        Knob::Proxy.set(false)
    } else {
        refresh_proxy();
        true
    }
}
/// Whether there is a touchpad of the kind that Windows has settings for. The registry says so on computers without one, too.
pub fn touchpad() -> bool {
    use windows::Win32::UI::Input::*;
    unsafe {
        let one = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0;
        GetRawInputDeviceList(None, &mut n, one);
        let mut all = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let n = GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut n, one);
        // All bits are set if it did not work.
        all.iter().take(if n == u32::MAX { 0 } else { n as usize }).any(|d| {
            let mut i = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
            let mut size = i.cbSize;
            let known = GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some(&mut i as *mut _ as _), &mut size);
            // A digitizer, and among those a touchpad.
            known != u32::MAX && known > 0 && i.dwType == RIM_TYPEHID && (i.Anonymous.hid.usUsagePage, i.Anonymous.hid.usUsage) == (0x0D, 0x05)
        })
    }
}

/// How often Windows cleans up by itself, in days; 0 when space runs low.
pub fn sense_every() -> u32 {
    reg_u32(HKEY_CURRENT_USER, SENSE, "2048").unwrap_or(0)
}
/// Days until what is in the recycle bin goes; 0 for never.
pub fn sense_bin() -> u32 {
    if reg_u32(HKEY_CURRENT_USER, SENSE, "08") == Some(0) {
        return 0;
    }
    reg_u32(HKEY_CURRENT_USER, SENSE, "256").unwrap_or(30)
}
pub fn set_sense_every(days: u32) -> bool {
    reg_set_u32(HKEY_CURRENT_USER, SENSE, "2048", days).is_ok()
}
pub fn set_sense_bin(days: u32) -> bool {
    reg_set_u32(HKEY_CURRENT_USER, SENSE, "08", (days > 0) as u32).is_ok() && reg_set_u32(HKEY_CURRENT_USER, SENSE, "256", days).is_ok()
}

const STATE: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.settings\windows.data.bluelightreduction.settings";

/// Whether the night light is on, and how it is set. Nothing if Windows keeps it in a way we do not know.
pub fn night() -> Option<(bool, Night)> {
    let get = |p| reg_bytes(HKEY_CURRENT_USER, p, "Data");
    Some((night::is_on(&get(STATE)?)?, night::read(&get(SETTINGS)?)?))
}
pub fn turn_night(on: bool) -> bool {
    let now = crate::util::now();
    let ticks = (now + 11_644_473_600) * 10_000_000;
    reg_bytes(HKEY_CURRENT_USER, STATE, "Data").and_then(|b| night::turned(&b, on, now as u64, ticks as u64)).is_some_and(|b| reg_set_bytes(HKEY_CURRENT_USER, STATE, "Data", &b).is_ok())
}
pub fn set_night(n: &Night) -> bool {
    reg_bytes(HKEY_CURRENT_USER, SETTINGS, "Data").and_then(|b| night::write(&b, n, crate::util::now() as u64)).is_some_and(|b| reg_set_bytes(HKEY_CURRENT_USER, SETTINGS, "Data", &b).is_ok())
}

/// What apps have to be allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Right {
    Place,
    Camera,
    Microphone,
    Notifications,
    Account,
    Contacts,
    Calendar,
    Calls,
    Email,
    Messages,
    Documents,
    Pictures,
    Videos,
    Music,
    Files,
    PhoneCalls,
    Tasks,
    Radios,
    Devices,
    Diagnostics,
    Downloads,
    Capture,
    Borderless,
    Models,
    Passkeys,
}
impl Right {
    pub const ALL: [Right; 25] = [
        Right::Place,
        Right::Camera,
        Right::Microphone,
        Right::Notifications,
        Right::Account,
        Right::Contacts,
        Right::Calendar,
        Right::Calls,
        Right::Email,
        Right::Messages,
        Right::Documents,
        Right::Pictures,
        Right::Videos,
        Right::Music,
        Right::Files,
        Right::PhoneCalls,
        Right::Tasks,
        Right::Radios,
        Right::Devices,
        Right::Diagnostics,
        Right::Downloads,
        Right::Capture,
        Right::Borderless,
        Right::Models,
        Right::Passkeys,
    ];
    fn word(self) -> &'static str {
        match self {
            Right::Place => "location",
            Right::Camera => "webcam",
            Right::Microphone => "microphone",
            Right::Notifications => "userNotificationListener",
            Right::Account => "userAccountInformation",
            Right::Contacts => "contacts",
            Right::Calendar => "appointments",
            Right::Calls => "phoneCallHistory",
            Right::Email => "email",
            Right::Messages => "chat",
            Right::Documents => "documentsLibrary",
            Right::Pictures => "picturesLibrary",
            Right::Videos => "videosLibrary",
            Right::Music => "musicLibrary",
            Right::Files => "broadFileSystemAccess",
            Right::PhoneCalls => "phoneCall",
            Right::Tasks => "userDataTasks",
            Right::Radios => "radios",
            Right::Devices => "bluetoothSync",
            Right::Diagnostics => "appDiagnostics",
            Right::Downloads => "downloadsFolder",
            Right::Capture => "graphicsCaptureProgrammatic",
            Right::Borderless => "graphicsCaptureWithoutBorder",
            Right::Models => "systemAIModels",
            Right::Passkeys => "passkeys",
        }
    }
    /// Older versions of Windows do not ask for all of them.
    pub fn there(self) -> bool {
        reg_text(HKEY_LOCAL_MACHINE, &self.path().replacen("Software", "SOFTWARE", 1), "Value").is_some()
    }
    fn path(self) -> String {
        format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{}", self.word())
    }
}
/// All programs that did not come from the store, which Windows only allows together.
pub const DESKTOP: &str = "NonPackaged";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Consent {
    pub on: bool,
    /// Switched off for everybody on this computer.
    pub locked: bool,
    /// The family of each app that has asked, and whether it may.
    pub apps: Vec<(String, bool)>,
}
pub fn consent(r: Right) -> Consent {
    let path = r.path();
    let allowed = |root, path: &str| reg_text(root, path, "Value").is_none_or(|v| !v.eq_ignore_ascii_case("Deny"));
    // One that has never been asked is not worth a row.
    let apps = reg_keys(HKEY_CURRENT_USER, &path).into_iter().filter_map(|k| {
        let v = reg_text(HKEY_CURRENT_USER, &format!(r"{path}\{k}"), "Value")?;
        matches!(v.as_str(), "Allow" | "Deny").then(|| (k, v == "Allow"))
    });
    Consent { on: allowed(HKEY_CURRENT_USER, &path), locked: !allowed(HKEY_LOCAL_MACHINE, &path.replacen("Software", "SOFTWARE", 1)), apps: apps.collect() }
}
/// `app`: only that one of them.
pub fn set_consent(r: Right, app: Option<&str>, on: bool) -> bool {
    let mut path = r.path();
    if let Some(a) = app {
        if a.is_empty() || a.contains(['\\', '/']) {
            return false;
        }
        path = format!(r"{path}\{a}");
    }
    reg_set_text(HKEY_CURRENT_USER, &path, "Value", if on { "Allow" } else { "Deny" }).is_ok()
}

const SHARES: &str = r"Software\Microsoft\Windows\CurrentVersion\CDP";
/// Whether devices nearby may send something. Windows keeps 0 for nobody, 1 for one's own devices and 2 for everyone.
pub fn sharing() -> bool {
    crate::util::reg_u32(HKEY_CURRENT_USER, SHARES, "NearShareChannelUserAuthzPolicy").is_some_and(|v| v > 0)
}
/// Switched on it is only for one's own devices. Whoever wants everyone says so in the settings of Windows.
pub fn share(on: bool) -> bool {
    let put = |name, v| crate::util::reg_set_u32(HKEY_CURRENT_USER, SHARES, name, v).is_ok();
    put("NearShareChannelUserAuthzPolicy", on as u32) && (!on || put("CdpSessionUserAuthzPolicy", 1))
}
fn captions_window() -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    unsafe { FindWindowW(windows::core::w!("LiveCaptionsDesktopWindow"), None) }.ok().map(|h| h.0 as isize)
}
/// Whether the live captions are on the screen, where Windows has them.
pub fn captions() -> Option<bool> {
    std::path::Path::new(&crate::util::system("LiveCaptions.exe")).is_file().then(|| captions_window().is_some())
}
pub fn caption(on: bool) {
    match captions_window() {
        None if on => drop(crate::util::run(&crate::util::system("LiveCaptions.exe"), "", false)),
        Some(h) if !on => crate::wins::close(h),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn every_switch_has_a_place_of_its_own() {
        let mut seen = std::collections::HashSet::new();
        for k in Knob::ALL {
            let p = k.place();
            assert!(!p.names.is_empty() && p.on != p.off && !p.path.starts_with('\\'));
            assert!(p.names.iter().all(|n| seen.insert((p.path, *n))), "{k:?}");
            k.is_on();
        }
    }
    #[test]
    fn rights_can_be_read() {
        for r in Right::ALL {
            for (app, _) in consent(r).apps {
                assert!(!app.is_empty(), "{r:?}");
            }
        }
        assert!(!set_consent(Right::Camera, Some(r"..\location"), false) && !set_consent(Right::Camera, Some(""), false));
    }
    #[test]
    fn the_night_light_can_be_read() {
        if let Some((_, n)) = night() {
            assert!((0.0..=1.0).contains(&n.warmth) && n.from < 1440 && n.to < 1440, "{n:?}");
        }
    }
}
