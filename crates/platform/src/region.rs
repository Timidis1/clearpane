//! Languages, the country and how dates are written, as people set them for themselves in Windows.
use crate::util::{reg_bytes, reg_set_text};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

/// A short name for Windows, and one for people.
pub type Named = (String, String);
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Region {
    /// What apps should speak, the best first.
    pub languages: Vec<Named>,
    /// The language of Windows itself, and those it could have.
    pub display: String,
    pub displays: Vec<Named>,
    pub country: String,
    pub format: String,
    /// 0 = Monday … 6 = Sunday.
    pub first_day: usize,
    /// A pattern, and what a day looks like with it.
    pub date: String,
    pub dates: Vec<Named>,
    pub time: String,
    pub times: Vec<Named>,
}
const PROFILE: &str = r"Control Panel\International\User Profile";

fn about(locale: &str, what: u32) -> String {
    let mut b = [0u16; 256];
    let name = HSTRING::from(locale);
    // No name at all is the user's own, with the changes they made.
    let p = if locale.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) };
    unsafe { GetLocaleInfoEx(p, what, Some(&mut b)) };
    crate::util::text(&b)
}
fn named(tag: &str) -> Named {
    (tag.into(), Some(about(tag, LOCALE_SLOCALIZEDDISPLAYNAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| tag.into()))
}
/// What a list in the registry holds.
fn list(b: &[u8]) -> Vec<String> {
    let all: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    all.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}
unsafe fn add(s: PCWSTR, to: isize) -> BOOL {
    (*(to as *mut Vec<String>)).push(s.to_string().unwrap_or_default());
    BOOL(1)
}
unsafe extern "system" fn gather(s: PCWSTR, to: isize) -> BOOL {
    add(s, to)
}
unsafe extern "system" fn gather_plain(s: PCWSTR, to: LPARAM) -> BOOL {
    add(s, to.0)
}
unsafe extern "system" fn gather_flagged(s: PCWSTR, _: u32, to: LPARAM) -> BOOL {
    add(s, to.0)
}
/// Where those put what they find.
fn out(v: &mut Vec<String>) -> LPARAM {
    LPARAM(v as *mut Vec<String> as isize)
}
/// Every pattern is shown with the same day.
const DAY: SYSTEMTIME = SYSTEMTIME { wYear: 2026, wMonth: 4, wDayOfWeek: 0, wDay: 5, wHour: 15, wMinute: 7, wSecond: 0, wMilliseconds: 0 };
fn shown_date(pattern: &str) -> String {
    let mut b = [0u16; 128];
    unsafe { GetDateFormatEx(PCWSTR::null(), Default::default(), Some(&DAY), &HSTRING::from(pattern), Some(&mut b), PCWSTR::null()) };
    crate::util::text(&b)
}
fn shown_time(pattern: &str) -> String {
    let mut b = [0u16; 128];
    unsafe { GetTimeFormatEx(PCWSTR::null(), Default::default(), Some(&DAY), &HSTRING::from(pattern), Some(&mut b)) };
    crate::util::text(&b)
}
/// Those there are, the one in use as well, and no two that look alike.
fn patterns(all: Vec<String>, now: &str, shown: fn(&str) -> String) -> Vec<Named> {
    let mut out: Vec<Named> = vec![(now.into(), shown(now))];
    for p in all {
        let s = shown(&p);
        if !s.is_empty() && out.iter().all(|o| o.1 != s) {
            out.push((p, s));
        }
    }
    out
}

pub fn region() -> Region {
    unsafe {
        let mut b = [0u16; 85];
        GetUserDefaultLocaleName(&mut b);
        let format = crate::util::text(&b);
        let mut geo = [0u16; 16];
        GetUserDefaultGeoName(&mut geo);
        let (mut displays, mut dates, mut times): (Vec<String>, Vec<String>, Vec<String>) = Default::default();
        let _ = EnumUILanguagesW(Some(gather), MUI_LANGUAGE_NAME, out(&mut displays).0);
        let name = HSTRING::from(&format);
        let _ = EnumDateFormatsExEx(Some(gather_flagged), &name, DATE_SHORTDATE, out(&mut dates));
        let _ = EnumTimeFormatsEx(Some(gather_plain), &name, TIME_NOSECONDS.0, out(&mut times));
        let (date, time) = (about("", LOCALE_SSHORTDATE), about("", LOCALE_SSHORTTIME));
        let languages = reg_bytes(HKEY_CURRENT_USER, PROFILE, "Languages").map_or(vec![], |b| list(&b));
        let mut ui = [0u16; 85];
        LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut ui), 0);
        Region {
            languages: languages.iter().map(|l| named(l)).collect(),
            display: crate::util::text(&ui),
            displays: displays.iter().map(|l| named(l)).collect(),
            country: crate::util::text(&geo),
            format,
            first_day: crate::util::first_day(),
            dates: patterns(dates, &date, shown_date),
            date,
            times: patterns(times, &time, shown_time),
            time,
        }
    }
}
/// Every country by its name.
pub fn countries() -> Vec<Named> {
    let mut all: Vec<String> = vec![];
    let _ = unsafe { EnumSystemGeoNames(GEOCLASS_NATION.0 as u32, Some(gather_plain), out(&mut all)) };
    let name = |code: &str| {
        let mut b = [0u16; 128];
        unsafe { GetGeoInfoEx(&HSTRING::from(code), GEO_FRIENDLYNAME, Some(&mut b)) };
        crate::util::text(&b)
    };
    sorted(all.into_iter().map(|c| (c.clone(), name(&c))).collect())
}
/// Every way to write dates and numbers that belongs to a language in a country.
pub fn formats() -> Vec<Named> {
    let mut all: Vec<String> = vec![];
    let _ = unsafe { EnumSystemLocalesEx(Some(gather_flagged), LOCALE_SPECIFICDATA, out(&mut all), None) };
    // One with an underscore only sorts in another way.
    sorted(all.iter().filter(|t| good(t)).map(|t| named(t)).collect())
}
fn sorted(mut v: Vec<Named>) -> Vec<Named> {
    v.retain(|n| !n.1.is_empty());
    v.sort_by_cached_key(|n| n.1.to_lowercase());
    v
}

/// The name of a language or format and nothing else: it goes into a command.
fn good(tag: &str) -> bool {
    !tag.is_empty() && tag.len() < 40 && tag.split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}
pub fn set_country(code: &str) -> bool {
    let done = good(code) && unsafe { SetUserGeoName(&HSTRING::from(code)) }.is_ok();
    tell();
    done
}
fn tell() {
    crate::knobs::tell("intl");
}
/// Microsoft's own commands for it, which keep everything in step that depends on it.
fn shell(command: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = crate::util::system(r"WindowsPowerShell\v1.0\powershell.exe");
    let done = std::process::Command::new(exe)
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("$ErrorActionPreference='Stop'; {command}")])
        .creation_flags(NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success());
    tell();
    done
}
pub fn set_format(tag: &str) -> bool {
    good(tag) && shell(&format!("Set-Culture {tag}"))
}
/// From the next time the user signs in.
pub fn set_display(tag: &str) -> bool {
    good(tag) && shell(&format!("Set-WinUILanguageOverride {tag}"))
}
fn order(tag: &str, how: &str) -> bool {
    good(tag) && shell(&format!("$l = Get-WinUserLanguageList; $x = $l | Where-Object {{ $_.LanguageTag -eq '{tag}' }} | Select-Object -First 1; if (-not $x) {{ exit 1 }}; [void]$l.Remove($x); {how}Set-WinUserLanguageList $l -Force"))
}
/// Apps speak this one if they can.
pub fn prefer(tag: &str) -> bool {
    order(tag, "$l.Insert(0, $x); ")
}
/// Its keyboards go too. The last one stays.
pub fn forget(tag: &str) -> bool {
    order(tag, "if ($l.Count -eq 0) { exit 1 }; ")
}
fn write(what: u32, v: &str) -> bool {
    let done = unsafe { SetLocaleInfoW(LOCALE_USER_DEFAULT, what, &HSTRING::from(v)) }.is_ok();
    tell();
    done
}
pub fn set_first_day(day: usize) -> bool {
    day < 7 && write(LOCALE_IFIRSTDAYOFWEEK, &day.to_string())
}
pub fn set_date(pattern: &str) -> bool {
    write(LOCALE_SSHORTDATE, pattern)
}
/// The longer time with seconds goes along, or one of them would have 24 hours and the other 12.
pub fn set_time(pattern: &str) -> bool {
    let long = about("", LOCALE_STIMEFORMAT);
    if long.contains('H') != pattern.contains('H') {
        let sep = if pattern.contains('.') { "mm.ss" } else { "mm:ss" };
        write(LOCALE_STIMEFORMAT, &pattern.replace("mm", sep));
    }
    write(LOCALE_SSHORTTIME, pattern)
}

const DESKTOP: &str = r"Control Panel\Desktop";
const SAVER: &str = "SCRNSAVE.EXE";
/// The screen savers of Windows: their files, and what they call themselves.
pub fn savers() -> Vec<Named> {
    let dir = crate::util::system("");
    let all = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path());
    let all = all.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("scr"))).map(|p| p.to_string_lossy().into_owned());
    sorted(all.map(|p| (p.clone(), called(&p).unwrap_or_else(|| crate::util::file_stem(&p)))).collect())
}
/// The first text in the file is its name.
fn called(path: &str) -> Option<String> {
    use windows::Win32::System::LibraryLoader::*;
    use windows::Win32::UI::WindowsAndMessaging::LoadStringW;
    unsafe {
        let m = LoadLibraryExW(&HSTRING::from(path), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE).ok()?;
        let mut b = [0u16; 128];
        LoadStringW(Some(HINSTANCE(m.0)), 1, PWSTR(b.as_mut_ptr()), b.len() as i32);
        let _ = FreeLibrary(m);
        Some(crate::util::text(&b)).filter(|s| !s.is_empty())
    }
}
pub fn saver() -> Option<String> {
    crate::util::reg_text(HKEY_CURRENT_USER, DESKTOP, SAVER).filter(|s| !s.is_empty())
}
/// Nothing for none.
pub fn set_saver(path: Option<&str>) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::SPI_SETSCREENSAVEACTIVE;
    match path {
        Some(p) => reg_set_text(HKEY_CURRENT_USER, DESKTOP, SAVER, p).is_ok() && crate::prefs::put(SPI_SETSCREENSAVEACTIVE, 1, None),
        None => {
            crate::util::reg_delete(HKEY_CURRENT_USER, DESKTOP, SAVER);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn everything_has_a_name() {
        let r = region();
        assert!(!r.format.is_empty() && !r.country.is_empty() && r.first_day < 7, "{r:?}");
        assert!(r.dates.iter().chain(&r.times).all(|n| !n.0.is_empty() && !n.1.is_empty()), "{r:?}");
        assert!(r.dates.len() > 1 && r.times.len() > 1 && !r.displays.is_empty() && !r.languages.is_empty(), "{r:?}");
        let c = countries();
        assert!(c.len() > 150 && c.iter().any(|c| c.0 == r.country), "{}", c.len());
        let f = formats();
        assert!(f.len() > 100 && f.iter().any(|f| f.0 == r.format), "{}", f.len());
        assert!(savers().iter().all(|s| !s.1.is_empty()));
    }
    #[test]
    fn nothing_else_gets_into_a_command() {
        assert!(good("en-US") && good("zh-Hant-TW") && good("de"));
        assert!(["", "en US", "en-US;calc", "a'b", "-", "en-", "de-DE_phoneb"].iter().all(|t| !good(t)));
        assert_eq!(list(&[b'd', 0, b'e', 0, 0, 0, b'f', 0, 0, 0, 0, 0]), ["de", "f"]);
    }
}
