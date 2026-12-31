//! Settings of Windows that a program may read and change for the current user, without asking for more rights.
use crate::util::{reg_bytes, reg_keys, reg_names, reg_set_bytes, reg_set_u32, reg_text, reg_u32};
use smooth_core::removal;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const THEMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Tell every program that the colours are different now.
pub(crate) fn announce() {
    unsafe {
        let what: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}
/// Whether programs are dark.
pub fn dark() -> bool {
    reg_u32(HKEY_CURRENT_USER, THEMES, "AppsUseLightTheme") == Some(0)
}
/// Make Windows and its programs dark or light. Waits for slow windows, so not for the thread of an interface.
pub fn set_dark(on: bool) -> bool {
    let light = !on as u32;
    let is = |k| reg_u32(HKEY_CURRENT_USER, THEMES, k) == Some(light);
    if is("AppsUseLightTheme") && is("SystemUsesLightTheme") {
        return true;
    }
    let done = ["AppsUseLightTheme", "SystemUsesLightTheme"].iter().all(|k| reg_set_u32(HKEY_CURRENT_USER, THEMES, k, light).is_ok());
    announce();
    done
}
/// Only one of the two: programs, or Windows itself with Start and the taskbar.
pub fn set_dark_for(apps: bool, on: bool) -> bool {
    let done = reg_set_u32(HKEY_CURRENT_USER, THEMES, if apps { "AppsUseLightTheme" } else { "SystemUsesLightTheme" }, !on as u32).is_ok();
    announce();
    done
}
pub fn set_transparency(on: bool) -> bool {
    let done = reg_set_u32(HKEY_CURRENT_USER, THEMES, "EnableTransparency", on as u32).is_ok();
    announce();
    done
}

pub(crate) fn get<T>(what: SYSTEM_PARAMETERS_INFO_ACTION, n: u32, v: &mut T) -> bool {
    unsafe { SystemParametersInfoW(what, n, Some(v as *mut T as *mut c_void), Default::default()) }.is_ok()
}
pub(crate) fn put(what: SYSTEM_PARAMETERS_INFO_ACTION, n: u32, v: Option<*mut c_void>) -> bool {
    unsafe { SystemParametersInfoW(what, n, v, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.is_ok()
}
/// For some of them the value itself stands where a pointer is expected.
pub(crate) fn as_pointer(v: usize) -> Option<*mut c_void> {
    Some(v as *mut c_void)
}
pub fn set_animations(on: bool) -> bool {
    put(SPI_SETCLIENTAREAANIMATION, 0, as_pointer(on as usize))
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Mouse {
    /// 1–20.
    pub speed: u32,
    /// Lines for one notch of the wheel.
    pub lines: u32,
    pub swapped: bool,
}
pub const SPEEDS: u32 = 20;
pub fn mouse() -> Mouse {
    let mut m = Mouse { speed: 10, lines: 3, swapped: unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 };
    get(SPI_GETMOUSESPEED, 0, &mut m.speed);
    get(SPI_GETWHEELSCROLLLINES, 0, &mut m.lines);
    m
}
pub fn set_mouse_speed(v: u32) -> bool {
    put(SPI_SETMOUSESPEED, 0, as_pointer(v.clamp(1, SPEEDS) as usize))
}
pub fn set_wheel(lines: u32) -> bool {
    put(SPI_SETWHEELSCROLLLINES, lines, None)
}
pub fn swap_buttons(on: bool) -> bool {
    put(SPI_SETMOUSEBUTTONSWAP, on as u32, None)
}

/// Slow movements go a shorter way than fast ones.
pub fn precise() -> bool {
    let mut v = [0i32; 3];
    get(SPI_GETMOUSE, 0, &mut v) && v[2] != 0
}
pub fn set_precise(on: bool) -> bool {
    let mut v = if on { [6, 10, 1] } else { [0i32; 3] };
    put(SPI_SETMOUSE, 0, Some(v.as_mut_ptr() as _))
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Keyboard {
    /// 0 for the shortest wait until a held key repeats, 3 for the longest.
    pub delay: u32,
    /// 0–31.
    pub speed: u32,
}
pub const REPEATS: u32 = 31;
pub fn keyboard() -> Keyboard {
    let mut k = Keyboard { delay: 1, speed: REPEATS };
    get(SPI_GETKEYBOARDDELAY, 0, &mut k.delay);
    get(SPI_GETKEYBOARDSPEED, 0, &mut k.speed);
    k
}
pub fn set_keyboard(k: Keyboard) -> bool {
    put(SPI_SETKEYBOARDDELAY, k.delay.min(3), None) && put(SPI_SETKEYBOARDSPEED, k.speed.min(REPEATS), None)
}

/// How large the pointer is: 1 is as usual, 15 the largest that Windows has.
pub const POINTERS: u32 = 15;
pub fn pointer() -> u32 {
    reg_u32(HKEY_CURRENT_USER, r"Control Panel\Cursors", "CursorBaseSize").map_or(1, |v| (v / 16).saturating_sub(1).clamp(1, POINTERS))
}
pub fn set_pointer(size: u32) -> bool {
    // There is no name for this one; it is what Windows' own settings use.
    const SET_CURSOR_SIZE: SYSTEM_PARAMETERS_INFO_ACTION = SYSTEM_PARAMETERS_INFO_ACTION(0x2029);
    put(SET_CURSOR_SIZE, 0, as_pointer((size.clamp(1, POINTERS) as usize + 1) * 16))
}

/// Few colours that stand out from one another.
pub fn contrast() -> bool {
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    get(SPI_GETHIGHCONTRAST, h.cbSize, &mut h) && h.dwFlags.contains(HCF_HIGHCONTRASTON)
}
pub fn set_contrast(on: bool) -> bool {
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    if !get(SPI_GETHIGHCONTRAST, h.cbSize, &mut h) {
        return false;
    }
    h.dwFlags = if on { h.dwFlags | HCF_HIGHCONTRASTON } else { HIGHCONTRASTW_FLAGS(h.dwFlags.0 & !HCF_HIGHCONTRASTON.0) };
    put(SPI_SETHIGHCONTRAST, h.cbSize, Some(&mut h as *mut _ as _))
}

/// Help with the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aid {
    Sticky,
    Toggle,
    Filter,
}
const ON: u32 = 1;
pub fn aid(a: Aid) -> bool {
    let mut on = false;
    each(a, |flags| on = *flags & ON != 0, false);
    on
}
pub fn set_aid(a: Aid, on: bool) -> bool {
    each(a, |flags| *flags = if on { *flags | ON } else { *flags & !ON }, true)
}
/// Everything else about them stays as it is.
fn each(a: Aid, f: impl FnOnce(&mut u32), save: bool) -> bool {
    match a {
        Aid::Sticky => {
            let mut k = STICKYKEYS { cbSize: size_of::<STICKYKEYS>() as u32, ..Default::default() };
            if !get(SPI_GETSTICKYKEYS, k.cbSize, &mut k) {
                return false;
            }
            f(&mut k.dwFlags.0);
            !save || put(SPI_SETSTICKYKEYS, k.cbSize, Some(&mut k as *mut _ as _))
        }
        Aid::Toggle => {
            let mut k = TOGGLEKEYS { cbSize: size_of::<TOGGLEKEYS>() as u32, ..Default::default() };
            if !get(SPI_GETTOGGLEKEYS, k.cbSize, &mut k) {
                return false;
            }
            f(&mut k.dwFlags);
            !save || put(SPI_SETTOGGLEKEYS, k.cbSize, Some(&mut k as *mut _ as _))
        }
        Aid::Filter => {
            let mut k = FILTERKEYS { cbSize: size_of::<FILTERKEYS>() as u32, ..Default::default() };
            if !get(SPI_GETFILTERKEYS, k.cbSize, &mut k) {
                return false;
            }
            f(&mut k.dwFlags);
            !save || put(SPI_SETFILTERKEYS, k.cbSize, Some(&mut k as *mut _ as _))
        }
    }
}

const VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const VIDEO_OFF: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);
const SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const SLEEP_AFTER: GUID = GUID::from_u128(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da);

/// Seconds without anybody there; 0 for never.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Waits {
    pub screen: u32,
    pub sleep: u32,
}
fn scheme() -> Option<GUID> {
    unsafe {
        let mut p = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p).is_err() || p.is_null() {
            return None;
        }
        let g = *p;
        let _ = LocalFree(Some(HLOCAL(p as _)));
        Some(g)
    }
}
/// `battery`: while the computer runs on it.
pub fn waits(battery: bool) -> Option<Waits> {
    let plan = scheme()?;
    let read = |sub: &GUID, what: &GUID| unsafe {
        let mut v = 0;
        let ok = if battery { PowerReadDCValueIndex(None, Some(&plan), Some(sub), Some(what), &mut v) == 0 } else { PowerReadACValueIndex(None, Some(&plan), Some(sub), Some(what), &mut v).is_ok() };
        ok.then_some(v)
    };
    Some(Waits { screen: read(&VIDEO, &VIDEO_OFF)?, sleep: read(&SLEEP, &SLEEP_AFTER)? })
}
pub fn set_waits(battery: bool, w: Waits) -> bool {
    let Some(plan) = scheme() else { return false };
    let write = |sub: &GUID, what: &GUID, v: u32| unsafe {
        if battery {
            PowerWriteDCValueIndex(None, &plan, Some(sub), Some(what), v) == 0
        } else {
            PowerWriteACValueIndex(None, &plan, Some(sub), Some(what), v).is_ok()
        }
    };
    let done = write(&VIDEO, &VIDEO_OFF, w.screen) && write(&SLEEP, &SLEEP_AFTER, w.sleep);
    // It counts from when the plan is chosen again.
    done && unsafe { PowerSetActiveScheme(None, Some(&plan)) }.is_ok()
}

/// Something that starts when somebody signs in.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Starter {
    pub name: String,
    /// The program, if it could be found.
    pub exe: String,
    pub on: bool,
    /// Set up for everybody on this computer: only an administrator can change it.
    pub shared: bool,
    list: &'static str,
    value: String,
}
const STARTS: &str = r"Software\Microsoft\Windows\CurrentVersion";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Windows notes there whether somebody has switched a program off.
fn allowed(root: HKEY, list: &str, value: &str) -> bool {
    reg_bytes(root, &format!(r"{APPROVED}\{list}"), value).is_none_or(|b| b.first().is_none_or(|b| b & 1 == 0))
}
fn program(command: &str) -> String {
    let (exe, _) = removal::split(command, |p| Path::new(p).is_file());
    if Path::new(&exe).is_file() {
        exe
    } else {
        String::new()
    }
}
pub fn starters() -> Vec<Starter> {
    let mut out: Vec<Starter> = vec![];
    for (root, key, list, shared) in [
        (HKEY_CURRENT_USER, format!(r"{STARTS}\Run"), "Run", false),
        (HKEY_LOCAL_MACHINE, format!(r"{STARTS}\Run"), "Run", true),
        (HKEY_LOCAL_MACHINE, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run".into(), "Run32", true),
    ] {
        for value in reg_names(root, &key) {
            let command = reg_text(root, &key, &value).unwrap_or_default();
            if value.is_empty() || command.is_empty() {
                continue;
            }
            out.push(Starter { name: value.clone(), exe: program(&command), on: allowed(root, list, &value), shared, list, value });
        }
    }
    for (var, root, shared) in [("APPDATA", HKEY_CURRENT_USER, false), ("ProgramData", HKEY_LOCAL_MACHINE, true)] {
        let dir = PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let value = f.file_name().to_string_lossy().into_owned();
            if value.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let path = f.path();
            let name = path.file_stem().map_or(value.clone(), |s| s.to_string_lossy().into_owned());
            out.push(Starter { name, exe: path.to_string_lossy().into_owned(), on: allowed(root, "StartupFolder", &value), shared, list: "StartupFolder", value });
        }
    }
    // Apps from the Store keep it in a place of their own.
    for app in reg_keys(HKEY_CURRENT_USER, PACKAGED) {
        for task in reg_keys(HKEY_CURRENT_USER, &format!(r"{PACKAGED}\{app}")) {
            let value = format!(r"{app}\{task}");
            if let Some(state) = reg_u32(HKEY_CURRENT_USER, &format!(r"{PACKAGED}\{value}"), "State") {
                out.push(Starter { name: app.split('_').next().unwrap_or(&app).into(), exe: String::new(), on: matches!(state, 2 | 4), shared: false, list: STORE, value });
            }
        }
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}
/// Those for everybody only an administrator can change.
pub fn let_start(s: &Starter, on: bool) -> bool {
    if s.list == STORE {
        // Off because somebody said so.
        return reg_set_u32(HKEY_CURRENT_USER, &format!(r"{PACKAGED}\{}", s.value), "State", if on { 2 } else { 1 }).is_ok();
    }
    let mut b = [0u8; 12];
    b[0] = if on { 2 } else { 3 };
    if !on {
        // Since when.
        b[4..].copy_from_slice(&(((crate::util::now() + 11_644_473_600) * 10_000_000) as u64).to_le_bytes());
    }
    reg_set_bytes(if s.shared { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }, &format!(r"{APPROVED}\{}", s.list), &s.value, &b).is_ok()
}
const PACKAGED: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
const STORE: &str = "Store";
impl Starter {
    /// The family of an app from the Store, and what it calls the part that starts.
    pub fn package(&self) -> Option<(&str, &str)> {
        self.value.split_once('\\').filter(|_| self.list == STORE)
    }
    /// Names it in letters and digits only, so that it can be passed on.
    pub fn key(&self) -> String {
        format!("{}/{}", self.list, self.value).bytes().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct About {
    pub name: String,
    pub windows: String,
    pub processor: String,
}
pub fn processor() -> String {
    reg_text(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
}
pub fn about() -> About {
    const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |k| reg_text(HKEY_LOCAL_MACHINE, NT, k).unwrap_or_default();
    let build = text("CurrentBuildNumber");
    let mut product = text("ProductName");
    // The name in there has never been changed for Windows 11.
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        product = product.replace("Windows 10", "Windows 11");
    }
    let small = reg_u32(HKEY_LOCAL_MACHINE, NT, "UBR").map_or(String::new(), |u| format!(".{u}"));
    About { name: std::env::var("COMPUTERNAME").unwrap_or_default(), windows: format!("{product} {} ({build}{small})", text("DisplayVersion")), processor: processor() }
}

/// The picture of the user, as a file.
pub fn face() -> Option<String> {
    let sid = unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        let mut buf = [0u64; 32];
        let mut n = 0;
        let ok = GetTokenInformation(t, TokenUser, Some(buf.as_mut_ptr() as _), size_of_val(&buf) as u32, &mut n);
        let _ = CloseHandle(t);
        ok.ok()?;
        let sid = (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid;
        let part = |i| *GetSidSubAuthority(sid, i);
        let head = GetSidIdentifierAuthority(sid).as_ref()?.Value;
        let head = head.iter().fold(0u64, |a, b| a << 8 | *b as u64);
        let rest: String = (0..*GetSidSubAuthorityCount(sid) as u32).map(|i| format!("-{}", part(i))).collect();
        format!("S-1-{head}{rest}")
    };
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}");
    ["Image240", "Image192", "Image448", "Image96"].iter().filter_map(|k| reg_text(HKEY_LOCAL_MACHINE, &key, k)).find(|p| Path::new(p).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn what_windows_says_makes_sense() {
        let m = mouse();
        assert!((1..=SPEEDS).contains(&m.speed), "{m:?}");
        let a = about();
        assert!(a.windows.starts_with("Windows ") && a.windows.contains('(') && !a.processor.is_empty(), "{a:?}");
        assert!(waits(false).is_some());
        for s in starters() {
            assert!(!s.name.is_empty() && !s.value.is_empty(), "{s:?}");
        }
        for a in [Aid::Sticky, Aid::Toggle, Aid::Filter] {
            assert!(each(a, |_| {}, false));
        }
    }
    #[test]
    fn what_everybody_shares_is_left_alone() {
        // An administrator may, so there is nothing to see.
        if crate::wins::elevated(std::process::id()) {
            return;
        }
        assert!(!let_start(&Starter { shared: true, ..Default::default() }, false));
    }
}
