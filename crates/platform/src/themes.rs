//! Colours and themes of Windows.
use crate::util::{reg_delete, reg_set_u32, reg_u32};
use crate::wallpaper;
use smooth_core::color;
use smooth_core::theme::{self, Theme};
use std::ffi::c_void;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::SHLoadIndirectString;

const PERSONAL: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM: &str = r"Software\Microsoft\Windows\DWM";
const DESKTOP: &str = r"Control Panel\Desktop";
const HISTORY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\History";

/// What can be chosen about colours. They are all `0xrrggbb`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Colours {
    pub accent: u32,
    /// Windows takes it from the wallpaper.
    pub auto: bool,
    /// Used before, the last one first.
    pub recent: Vec<u32>,
    pub on_taskbar: bool,
    pub on_titles: bool,
    pub apps_dark: bool,
    pub windows_dark: bool,
    pub themes: Vec<Choice>,
    /// Those for more contrast.
    pub contrasts: Vec<Choice>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// Its place in the list of Windows.
    pub n: i32,
    pub name: String,
    pub on: bool,
    pub looks: Option<Theme>,
}

/// Windows keeps them as `0xaabbggrr`.
fn turned(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
fn recent() -> Vec<u32> {
    let mut v = vec![];
    for c in (0..6).filter_map(|i| reg_u32(HKEY_CURRENT_USER, &format!(r"{HISTORY}\Colors"), &format!("ColorHistory{i}"))).map(turned) {
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v
}
/// Slow: asks for every theme.
pub fn colours() -> Colours {
    let is = |path, name, v| reg_u32(HKEY_CURRENT_USER, path, name) == Some(v);
    let (themes, contrasts) = themes();
    Colours {
        accent: reg_u32(HKEY_CURRENT_USER, DWM, "AccentColor").map_or(0x0078D4, turned),
        auto: reg_u32(HKEY_CURRENT_USER, DESKTOP, "AutoColorization").is_some_and(|v| v != 0),
        recent: recent(),
        on_taskbar: is(PERSONAL, "ColorPrevalence", 1),
        on_titles: is(DWM, "ColorPrevalence", 1),
        apps_dark: is(PERSONAL, "AppsUseLightTheme", 0),
        windows_dark: is(PERSONAL, "SystemUsesLightTheme", 0),
        themes,
        contrasts,
    }
}

/// Which colour Start has, and the accent itself.
type Preference = [u32; 2];
fn uxtheme(n: usize) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe {
        let lib = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        GetProcAddress(lib, PCSTR(n as _))
    }
}
/// Windows makes all its shades of it and tells every program.
fn paint(c: u32) -> bool {
    let (Some(get), Some(set)) = (uxtheme(120), uxtheme(122)) else { return false };
    unsafe {
        let get: unsafe extern "system" fn(*mut Preference, BOOL) -> HRESULT = std::mem::transmute(get);
        let set: unsafe extern "system" fn(*const Preference, BOOL) -> HRESULT = std::mem::transmute(set);
        let mut p = Preference::default();
        if get(&mut p, BOOL(0)).is_err() {
            return false;
        }
        p[1] = 0xFF00_0000 | turned(c);
        set(&p, BOOL(1)).is_ok()
    }
}
fn by_itself(on: bool) -> bool {
    let done = reg_set_u32(HKEY_CURRENT_USER, HISTORY, "AutoColor", on as u32).is_ok();
    if on {
        return reg_set_u32(HKEY_CURRENT_USER, DESKTOP, "AutoColorization", 1).is_ok() && done;
    }
    reg_delete(HKEY_CURRENT_USER, DESKTOP, "AutoColorization");
    done
}
/// Windows adds it to the ones used before.
pub fn set_accent(c: u32) -> bool {
    by_itself(false) && paint(c)
}
/// A grey one gets the blue that Windows starts with.
fn of_wallpaper() -> u32 {
    let p = wallpaper::pixels(&wallpaper::current(0, 0), 320, 180);
    color::accent(&p.rgba()).and_then(|c| u32::from_str_radix(&c.hex()[1..], 16).ok()).unwrap_or(0x0078D4)
}
/// The colour of the wallpaper, now and whenever another one comes.
pub fn set_auto() -> bool {
    by_itself(true) && paint(of_wallpaper())
}
/// Whether Start and the taskbar have the accent colour, or else the title bars.
pub fn show_accent(on_titles: bool, on: bool) -> bool {
    let done = reg_set_u32(HKEY_CURRENT_USER, if on_titles { DWM } else { PERSONAL }, "ColorPrevalence", on as u32).is_ok();
    crate::prefs::announce();
    done
}

/// The theme switcher of Windows. Not documented, though it has been the same since Windows 7.
const MANAGER: GUID = GUID::from_u128(0x9324da94_50ec_4a14_a770_e90ca03e7c8f);
#[interface("c1e8c83e-845d-4d95-81db-e283fdffc000")]
unsafe trait IThemeManager2: IUnknown {
    unsafe fn init(&self, how: i32) -> HRESULT;
    unsafe fn init_async(&self, owner: isize, how: i32) -> HRESULT;
    unsafe fn refresh(&self) -> HRESULT;
    unsafe fn refresh_async(&self, owner: isize, how: i32) -> HRESULT;
    unsafe fn refresh_complete(&self) -> HRESULT;
    unsafe fn get_theme_count(&self, n: *mut i32) -> HRESULT;
    unsafe fn get_theme(&self, n: i32, theme: *mut Option<IUnknown>) -> HRESULT;
    unsafe fn is_theme_disabled(&self, n: i32, off: *mut i32) -> HRESULT;
    unsafe fn get_current_theme(&self, n: *mut i32) -> HRESULT;
    unsafe fn set_current_theme(&self, owner: isize, n: i32, now: BOOL, without: i32, pack: i32) -> HRESULT;
}
/// Its first question is for the name.
#[repr(C)]
struct Named {
    base: IUnknown_Vtbl,
    name: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
}
/// It only works on a thread of its own kind.
fn manager<T: Send + 'static>(f: impl FnOnce(&IThemeManager2) -> Option<T> + Send + 'static) -> Option<T> {
    let work = move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let r = CoCreateInstance::<_, IThemeManager2>(&MANAGER, None, CLSCTX_INPROC_SERVER).ok().filter(|m| m.init(0).is_ok()).and_then(|m| f(&m));
        CoUninitialize();
        r
    };
    std::thread::Builder::new().name("themes".into()).spawn(work).ok()?.join().ok()?
}
fn name(m: &IThemeManager2, n: i32) -> Option<String> {
    unsafe {
        let mut t: Option<IUnknown> = None;
        m.get_theme(n, &mut t).ok().ok()?;
        let t = t?;
        let vt = &**(t.as_raw() as *const *const Named);
        let mut s = std::ptr::null_mut();
        (vt.name)(t.as_raw(), &mut s).ok().ok()?;
        let s = BSTR::from_raw(s);
        Some(s.to_string()).filter(|s| !s.is_empty())
    }
}
fn expand(s: &str) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut b)) } as usize;
    b.get(..n.saturating_sub(1)).map_or(s.into(), String::from_utf16_lossy)
}
/// The files behind them: those for more contrast, or all others.
fn files(contrast: bool) -> Vec<Theme> {
    let dir = |var: &str, rest: &str| PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest);
    let own = dir("LOCALAPPDATA", r"Microsoft\Windows\Themes");
    // One from a pack has a folder of its own.
    let packs = std::fs::read_dir(&own).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let dirs: Vec<PathBuf> = [own.clone()].into_iter().chain(packs).chain([dir("SystemRoot", r"Resources\Themes")]).collect();
    let dirs = if contrast { vec![dir("SystemRoot", r"Resources\Ease of Access Themes")] } else { dirs };
    let mut out = vec![];
    for f in dirs.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).map(|e| e.path()) {
        if !f.extension().is_some_and(|e| e.eq_ignore_ascii_case("theme")) {
            continue;
        }
        let Some(mut t) = std::fs::read(&f).ok().and_then(|b| theme::read(&theme::text(&b))) else { continue };
        if t.name.starts_with('@') {
            let mut b = [0u16; 256];
            if unsafe { SHLoadIndirectString(&HSTRING::from(&t.name), &mut b, None) }.is_ok() {
                t.name = crate::util::text(&b);
            }
        }
        t.wallpaper = expand(&t.wallpaper);
        // A picture beside the theme is written without its folder.
        if !t.wallpaper.is_empty() && !t.wallpaper.contains(':') {
            t.wallpaper = f.with_file_name(&t.wallpaper).to_string_lossy().into_owned();
        }
        out.push(t);
    }
    out
}
fn themes() -> (Vec<Choice>, Vec<Choice>) {
    let (mut known, strong) = (files(false), files(true));
    let names = manager(|m| unsafe {
        let (mut n, mut now) = (0, -1);
        m.get_theme_count(&mut n).ok().ok()?;
        let _ = m.get_current_theme(&mut now);
        Some((0..n).filter_map(|i| Some((i, name(m, i)?, i == now))).collect::<Vec<_>>())
    });
    let (mut out, mut contrasts) = (vec![], vec![]);
    for (n, name, on) in names.unwrap_or_default() {
        if strong.iter().any(|t| t.name == name) {
            contrasts.push(Choice { n, name, on, looks: None });
            continue;
        }
        let looks = known.iter().position(|t| t.name == name).map(|i| known.remove(i));
        // Those for more contrast have a page of their own.
        if looks.is_some() || on {
            out.push(Choice { n, name, on, looks });
        }
    }
    (out, contrasts)
}
/// Wallpaper, colours, sounds and pointers at once.
pub fn choose(n: i32, called: String) -> bool {
    let done = manager(move |m| unsafe {
        // It may stand somewhere else by now.
        let mut all = 0;
        m.get_theme_count(&mut all).ok().ok()?;
        let n = std::iter::once(n).chain(0..all).find(|i| name(m, *i).as_ref() == Some(&called))?;
        m.set_current_theme(0, n, BOOL(1), 0, 0).ok().ok()
    });
    done.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn colours_are_turned_both_ways() {
        assert_eq!((turned(0xFFD4_7800), turned(0x0078D4)), (0x0078D4, 0xD47800));
        assert!(uxtheme(120).is_some() && uxtheme(122).is_some());
    }
    #[test]
    fn files_have_names() {
        assert!(files(false).iter().chain(&files(true)).all(|t| !t.name.is_empty() && !t.name.starts_with('@') && !t.wallpaper.contains('%')), "{:?}", files(true));
    }
    #[test]
    #[ignore = "asks what is not documented"]
    fn look() {
        println!("{:#?} {:06X}", colours(), of_wallpaper());
    }
    #[test]
    #[ignore = "chooses the theme that is on already"]
    fn chooses() {
        let now = colours().themes.into_iter().find(|t| t.on).unwrap();
        println!("{} {}", now.name, choose(now.n, now.name.clone()));
    }
}
