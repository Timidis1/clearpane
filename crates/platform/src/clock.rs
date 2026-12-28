//! The time zone and where the time comes from.
use crate::util::{reg_keys, reg_text, reg_u32};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Time::*;

const ZONES: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    /// The time comes from the internet.
    pub auto: bool,
    /// So does the zone.
    pub auto_zone: bool,
    pub zone: String,
}
pub fn clock() -> Clock {
    let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
    unsafe { GetDynamicTimeZoneInformation(&mut z) };
    Clock {
        auto: reg_text(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\W32Time\Parameters", "Type").is_none_or(|t| t != "NoSync"),
        auto_zone: reg_u32(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\tzautoupdate", "Start") == Some(3),
        zone: name(&z.TimeZoneKeyName),
    }
}
fn name(w: &[u16]) -> String {
    String::from_utf16_lossy(w.split(|c| *c == 0).next().unwrap_or_default())
}
/// All zones, from west to east: the name Windows has for it, and the one for people.
pub fn zones() -> Vec<(String, String)> {
    let mut v: Vec<(i32, String, String)> = reg_keys(HKEY_LOCAL_MACHINE, ZONES)
        .into_iter()
        .filter_map(|k| {
            let path = format!(r"{ZONES}\{k}");
            // The first number in there is how far it is behind, in minutes.
            let tzi = crate::util::reg_bytes(HKEY_LOCAL_MACHINE, &path, "TZI")?;
            let bias = i32::from_le_bytes(tzi.get(..4)?.try_into().ok()?);
            Some((-bias, k, local(&path)?))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, k, d)| (k, d)).collect()
}
/// In the language of Windows where there is one.
fn local(path: &str) -> Option<String> {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            let mut b = [0u16; 256];
            let ok = RegLoadMUIStringW(k, w!("MUI_Display"), Some(PWSTR(b.as_mut_ptr())), size_of_val(&b) as u32, None, 0, None).is_ok();
            let _ = RegCloseKey(k);
            if ok {
                return Some(name(&b)).filter(|s| !s.is_empty());
            }
        }
    }
    reg_text(HKEY_LOCAL_MACHINE, path, "Display").filter(|s| !s.is_empty())
}
/// Everybody may do this, but has to say first that they are about to.
pub fn set_zone(key: &str) -> bool {
    unsafe {
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        let found = (0..).map_while(|i| (EnumDynamicTimeZoneInformation(i, &mut z) == ERROR_SUCCESS.0).then(|| name(&z.TimeZoneKeyName) == key)).any(|x| x);
        found && may(SE_TIME_ZONE_NAME) && SetDynamicTimeZoneInformation(&z).is_ok()
    }
}
pub(crate) fn may(what: PCWSTR) -> bool {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let done = LookupPrivilegeValueW(None, what, &mut p.Privileges[0].Luid).is_ok() && AdjustTokenPrivileges(t, false, Some(&p), 0, None, None).is_ok() && GetLastError() == ERROR_SUCCESS;
        let _ = CloseHandle(t);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn the_zone_of_this_computer_is_one_of_them() {
        let (c, all) = (clock(), zones());
        assert!(all.len() > 100 && all.iter().any(|z| z.0 == c.zone), "{c:?}");
        assert!(all.iter().all(|z| !z.1.is_empty()));
    }
}
