//! More settings of Windows, each a number: about the mouse, about drawing games, and about updates. The last ones belong to
//! everybody on this computer, so only an administrator changes them.
use crate::machine;
use crate::prefs::{as_pointer, get, put};
use crate::updates::UX;
use crate::util::{reg_delete, reg_names, reg_set_text, reg_set_u32, reg_text, reg_u32};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::UpdateAgent::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dial {
    /// The wheel turns what is under the pointer, wherever the keyboard is.
    Hover,
    /// The most milliseconds between the two clicks of a double click.
    Double,
    /// How long a trail the pointer has; 0 for none.
    Trail,
    /// The pointer jumps to the button a window suggests.
    Snap,
    /// The pointer goes away while somebody types.
    Vanish,
    /// Ctrl shows where the pointer is.
    Sonar,
    /// Seconds without anybody there until the screen saver comes.
    Saver,
    /// The password is asked for after it.
    SaverLock,
    /// Dragging without holding the button.
    ClickLock,
    /// Games in a window are drawn like those on the whole screen.
    Windowed,
    /// The screen waits for the picture, not the other way round.
    Variable,
    /// The graphics card keeps its own list of what to do.
    Scheduler,
    /// Updates that are not for everybody yet.
    Newest,
    /// Those for Office and other programs of Microsoft.
    Others,
    /// Restart soon, even while the computer is used.
    Hurry,
    /// Also where the internet costs by the amount.
    Metered,
    /// Say when a restart is needed.
    Remind,
}
const DIRECTX: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const GLOBAL: &str = "DirectXUserGlobalSettings";
const DRIVERS: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
/// What Microsoft Update is called among the places updates come from.
const EVERYTHING: &str = "7971f918-a847-4430-9279-4a52d1efe18d";
pub const TRAILS: u32 = 7;
pub const DOUBLE: std::ops::RangeInclusive<u32> = 200..=900;

impl Dial {
    pub const ALL: [Dial; 17] = [
        Dial::Hover,
        Dial::Double,
        Dial::Trail,
        Dial::Snap,
        Dial::Vanish,
        Dial::Sonar,
        Dial::Saver,
        Dial::SaverLock,
        Dial::ClickLock,
        Dial::Windowed,
        Dial::Variable,
        Dial::Scheduler,
        Dial::Newest,
        Dial::Others,
        Dial::Hurry,
        Dial::Metered,
        Dial::Remind,
    ];
    /// Only an administrator may.
    pub fn shared(self) -> bool {
        matches!(self, Dial::Scheduler) || self.update().is_some()
    }
    fn update(self) -> Option<&'static str> {
        Some(match self {
            Dial::Newest => "IsContinuousInnovationOptedIn",
            Dial::Others => "AllowMUUpdateService",
            Dial::Hurry => "IsExpedited",
            Dial::Metered => "AllowAutoWindowsUpdateDownloadOverMeteredNetwork",
            Dial::Remind => "RestartNotificationsAllowed2",
            _ => return None,
        })
    }
    pub fn fits(self, v: u32) -> bool {
        match self {
            Dial::Double => DOUBLE.contains(&v),
            Dial::Trail => v <= TRAILS,
            Dial::Saver => (60..=9999 * 60).contains(&v),
            _ => v <= 1,
        }
    }
    /// Nothing if this computer does not have it.
    pub fn now(self) -> Option<u32> {
        let flag = |what| {
            let mut on = BOOL(0);
            get(what, 0, &mut on).then_some(on.as_bool() as u32)
        };
        match self {
            Dial::Hover => {
                let mut v = 0u32;
                get(SPI_GETMOUSEWHEELROUTING, 0, &mut v).then_some((v == UNDER) as u32)
            }
            Dial::Double => Some(unsafe { GetDoubleClickTime() }),
            Dial::Trail => {
                let mut v = 0u32;
                // One is none as well.
                get(SPI_GETMOUSETRAILS, 0, &mut v).then_some(if v < 2 { 0 } else { v })
            }
            Dial::Saver => {
                let mut v = 0u32;
                get(SPI_GETSCREENSAVETIMEOUT, 0, &mut v).then_some(v)
            }
            Dial::SaverLock => flag(SPI_GETSCREENSAVESECURE),
            Dial::Snap => flag(SPI_GETSNAPTODEFBUTTON),
            Dial::Vanish => flag(SPI_GETMOUSEVANISH),
            Dial::Sonar => flag(SPI_GETMOUSESONAR),
            Dial::ClickLock => flag(SPI_GETMOUSECLICKLOCK),
            Dial::Windowed => Some((global("SwapEffectUpgradeEnable").as_deref() == Some("1")) as u32),
            Dial::Variable => Some((global("VRROptimizeEnable").as_deref() == Some("1")) as u32),
            Dial::Scheduler => {
                let usual = machine::scheduling()?;
                Some(match reg_u32(HKEY_LOCAL_MACHINE, DRIVERS, "HwSchMode") {
                    Some(2) => 1,
                    Some(1) => 0,
                    _ => usual as u32,
                })
            }
            d => Some((reg_u32(HKEY_LOCAL_MACHINE, UX, d.update()?).unwrap_or(0) != 0) as u32),
        }
    }
    pub fn set(self, v: u32) -> bool {
        if !self.fits(v) {
            return false;
        }
        match self {
            Dial::Hover => put(SPI_SETMOUSEWHEELROUTING, 0, as_pointer(if v == 1 { UNDER } else { 0 } as usize)),
            Dial::Double => put(SPI_SETDOUBLECLICKTIME, v, None),
            Dial::Trail => put(SPI_SETMOUSETRAILS, v, None),
            Dial::Saver => put(SPI_SETSCREENSAVETIMEOUT, v, None),
            Dial::SaverLock => put(SPI_SETSCREENSAVESECURE, v, None),
            Dial::Snap => put(SPI_SETSNAPTODEFBUTTON, v, None),
            Dial::Vanish => put(SPI_SETMOUSEVANISH, 0, as_pointer(v as usize)),
            Dial::Sonar => put(SPI_SETMOUSESONAR, 0, as_pointer(v as usize)),
            Dial::ClickLock => put(SPI_SETMOUSECLICKLOCK, 0, as_pointer(v as usize)),
            Dial::Windowed => set_global("SwapEffectUpgradeEnable", v),
            Dial::Variable => set_global("VRROptimizeEnable", v),
            Dial::Scheduler => reg_set_u32(HKEY_LOCAL_MACHINE, DRIVERS, "HwSchMode", v + 1).is_ok(),
            Dial::Others => everything(v == 1).is_ok() && self.write(v),
            _ => self.write(v),
        }
    }
    fn write(self, v: u32) -> bool {
        self.update().is_some_and(|n| reg_set_u32(HKEY_LOCAL_MACHINE, UX, n, v).is_ok())
    }
    pub fn word(self) -> String {
        format!("{self:?}").to_lowercase()
    }
    pub fn from_word(s: &str) -> Option<Dial> {
        Dial::ALL.into_iter().find(|d| d.word() == s)
    }
}
/// Of the ways the wheel can go, the one to what is under the pointer.
const UNDER: u32 = 2;

fn everything(on: bool) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let m: IUpdateServiceManager2 = CoCreateInstance(&UpdateServiceManager, None, CLSCTX_INPROC_SERVER)?;
        let id = BSTR::from(EVERYTHING);
        if on {
            // Now, later if there is no internet, and for the updates that come by themselves.
            m.AddService2(&id, 7, &BSTR::new()).map(drop)
        } else {
            let all = m.Services()?;
            let there = (0..all.Count()?).any(|i| all.get_Item(i).and_then(|s| s.ServiceID()).is_ok_and(|s| s.to_string().eq_ignore_ascii_case(EVERYTHING)));
            if there {
                m.RemoveService(&id)?;
            }
            Ok(())
        }
    }
}

/// Windows keeps several of them in one text: `A=1;B=0;`
fn part<'a>(all: &'a str, name: &str) -> Option<&'a str> {
    all.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0.trim() == name).map(|p| p.1.trim())
}
/// The same text with one of them changed, or without it. The others stay as they are.
fn with(all: &str, name: &str, v: Option<u32>) -> String {
    let mut out: String = all.split(';').filter(|p| !p.trim().is_empty() && p.split('=').next().unwrap_or_default().trim() != name).map(|p| format!("{p};")).collect();
    if let Some(v) = v {
        out += &format!("{name}={v};");
    }
    out
}
fn global(name: &str) -> Option<String> {
    part(&reg_text(HKEY_CURRENT_USER, DIRECTX, GLOBAL)?, name).map(str::to_string)
}
fn set_global(name: &str, v: u32) -> bool {
    let all = reg_text(HKEY_CURRENT_USER, DIRECTX, GLOBAL).unwrap_or_default();
    reg_set_text(HKEY_CURRENT_USER, DIRECTX, GLOBAL, &with(&all, name, Some(v))).is_ok()
}

const CARD: &str = "GpuPreference";
/// Which graphics card an app gets: 0 as Windows decides, 1 the one that saves power, 2 the fastest.
pub fn cards() -> Vec<(String, u32)> {
    let one = |app: String| {
        let v = part(&reg_text(HKEY_CURRENT_USER, DIRECTX, &app)?, CARD)?.parse().ok().filter(|v| *v <= 2)?;
        Some((app, v))
    };
    let mut all: Vec<_> = reg_names(HKEY_CURRENT_USER, DIRECTX).into_iter().filter(|n| n != GLOBAL).filter_map(one).collect();
    all.sort_by_key(|a| crate::util::file_stem(&a.0).to_lowercase());
    all
}
/// Nothing takes the app off the list.
pub fn set_card(app: &str, v: Option<u32>) -> bool {
    if app.is_empty() || app == GLOBAL || v.is_some_and(|v| v > 2) {
        return false;
    }
    let new = with(&reg_text(HKEY_CURRENT_USER, DIRECTX, app).unwrap_or_default(), CARD, v);
    if new.is_empty() {
        reg_delete(HKEY_CURRENT_USER, DIRECTX, app);
        return true;
    }
    reg_set_text(HKEY_CURRENT_USER, DIRECTX, app, &new).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn every_dial_can_be_read() {
        for d in Dial::ALL {
            assert_eq!(Dial::from_word(&d.word()), Some(d));
            if let Some(v) = d.now().filter(|_| !matches!(d, Dial::Double | Dial::Trail | Dial::Saver)) {
                assert!(d.fits(v), "{d:?} {v}");
            }
            assert!(!d.set(5_000_000));
        }
        assert!(cards().iter().all(|c| !c.0.is_empty() && c.1 <= 2));
        assert!(!set_card("", Some(1)) && !set_card(GLOBAL, None) && !set_card("a.exe", Some(3)));
    }
    #[test]
    fn the_others_in_the_text_stay() {
        assert_eq!((part("A=1; B=0;", "B"), part("A=1;", "B"), part("", "A")), (Some("0"), None, None));
        assert_eq!(with("AppStatus=4;", CARD, Some(2)), "AppStatus=4;GpuPreference=2;");
        assert_eq!(with("GpuPreference=1", CARD, Some(2)), "GpuPreference=2;");
        assert_eq!(with("GpuPreference=1;AppStatus=0;", CARD, None), "AppStatus=0;");
        assert_eq!(with("GpuPreference=1;", CARD, None), "");
    }
}
