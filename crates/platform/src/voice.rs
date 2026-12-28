//! Reads the voice channel from the window of Discord, the way a screen reader does. The only thing pressed there
//! is the button that shares the screen, when somebody presses ours.
use crate::util::{hwnd, process_path};
use smooth_core::voice::{self as say, Part, Seen};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The windows of Discord that have a title, the visible ones first.
pub fn windows() -> Vec<isize> {
    unsafe extern "system" fn add(h: HWND, all: LPARAM) -> BOOL {
        unsafe {
            if GetWindowTextLengthW(h) > 0 {
                (*(all.0 as *mut Vec<isize>)).push(h.0 as isize);
            }
        }
        true.into()
    }
    let mut all: Vec<isize> = vec![];
    // An app that is new in the list may not be asked again and again: one process has many windows.
    let mut known: Vec<(u32, bool)> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
        all.retain(|h| {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd(*h), Some(&mut pid));
            known.iter().find(|k| k.0 == pid).map(|k| k.1).unwrap_or_else(|| {
                let is = process_path(pid).is_some_and(|p| {
                    let p = p.to_lowercase();
                    ["\\discord.exe", "\\discordptb.exe", "\\discordcanary.exe"].iter().any(|n| p.ends_with(n))
                });
                known.push((pid, is));
                is
            })
        });
        all.sort_by_key(|h| !IsWindowVisible(hwnd(*h)).as_bool());
    }
    all
}

/// The button that shares the screen, in every language.
const STREAM: &str = "rtc-stream";
/// What it was called before it had that mark, and the same one while it shares.
const SHARE: [&str; 2] = ["Share Your Screen", "Stop Streaming"];
/// Brings the channel up in Discord and presses its button there. Other programs cannot ask for it over the pipe. Discord then asks
/// what to share. Without the button the channel is at least in front. Takes seconds, so not for the thread of the interface.
pub fn share(link: &str) -> bool {
    let Ok(r) = Reader::new() else {
        crate::util::open(link);
        return false;
    };
    // To stop there is nothing to choose, so Discord can stay where it is.
    if windows().into_iter().any(|h| r.shares(h).is_ok_and(|on| on) && r.press(h).is_ok()) {
        return true;
    }
    crate::util::open(link);
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        // The channel has to open first, and Discord only describes its window from the first question on.
        std::thread::sleep(Duration::from_millis(250));
        if let Some(h) = windows().into_iter().find(|h| r.press(*h).is_ok()) {
            crate::wins::activate(h);
            return true;
        }
    }
    if let Some(h) = windows().first() {
        crate::wins::activate(*h);
    }
    false
}

/// Is the screen being shared right now? Only that button in Discord's window says so: other programs are not told. `None` if it
/// is nowhere to be seen.
pub fn streaming() -> Option<bool> {
    let r = Reader::new().ok()?;
    windows().into_iter().find_map(|h| r.shares(h).ok())
}

pub struct Reader {
    ui: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    any: IUIAutomationCondition,
    title: IUIAutomationCondition,
    row: IUIAutomationCondition,
    stream: IUIAutomationCondition,
    /// What to fetch along with each part, so that not every name is a question of its own.
    names: IUIAutomationCacheRequest,
}
impl Reader {
    pub fn new() -> Result<Reader> {
        unsafe {
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(ui) = ui.cast::<IUIAutomation2>() {
                // If Discord hangs, we do not hang with it for long.
                let _ = ui.SetConnectionTimeout(2000);
                let _ = ui.SetTransactionTimeout(2000);
            }
            let id = |s: &str| ui.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from(s)));
            let names = ui.CreateCacheRequest()?;
            names.AddProperty(UIA_NamePropertyId)?;
            names.AddProperty(UIA_ControlTypePropertyId)?;
            Ok(Reader { walker: ui.RawViewWalker()?, any: ui.CreateTrueCondition()?, title: id(say::TITLE)?, row: id(say::ROW)?, stream: id(STREAM)?, names, ui })
        }
    }
    fn press(&self, window: isize) -> Result<()> {
        let b = self.button(window)?;
        unsafe {
            match b.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
                Ok(t) => t.Toggle(),
                Err(_) => b.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke(),
            }
        }
    }
    fn shares(&self, window: isize) -> Result<bool> {
        let b = self.button(window)?;
        unsafe {
            match b.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
                Ok(t) => Ok(t.CurrentToggleState()? == ToggleState_On),
                Err(_) => Ok(b.CurrentName()? == SHARE[1]),
            }
        }
    }
    /// The one that shares the screen.
    fn button(&self, window: isize) -> Result<IUIAutomationElement> {
        unsafe {
            let root = self.ui.ElementFromHandle(hwnd(window))?;
            if let Ok(b) = root.FindFirst(TreeScope_Descendants, &self.stream) {
                return Ok(b);
            }
            let button = self.ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?;
            let all = root.FindAllBuildCache(TreeScope_Descendants, &button, &self.names)?;
            for i in 0..all.Length()? {
                let b = all.GetElement(i)?;
                if SHARE.contains(&b.CachedName()?.to_string().as_str()) {
                    return Ok(b);
                }
            }
        }
        Err(ERROR_NOT_FOUND.into())
    }
    /// Nothing if nobody is in a voice channel there.
    pub fn look(&self, window: isize) -> Option<Seen> {
        unsafe {
            let root = self.ui.ElementFromHandle(hwnd(window)).ok()?;
            let title = root.FindFirst(TreeScope_Descendants, &self.title).ok()?.CurrentName().ok()?.to_string();
            let people = self.people(&root, &title).unwrap_or_default();
            Some(Seen { title, people, window })
        }
    }
    fn people(&self, root: &IUIAutomationElement, title: &str) -> Result<Vec<String>> {
        let (channel, server) = say::split(title);
        unsafe {
            let rows = root.FindAllBuildCache(TreeScope_Descendants, &self.row, &self.names)?;
            for i in 0..rows.Length()? {
                let row = rows.GetElement(i)?;
                if !say::is_row(&row.CachedName()?.to_string(), channel) {
                    continue;
                }
                let item = self.walker.GetParentElement(&row)?;
                let list = self.walker.GetParentElement(&item)?;
                // Another server can have a channel of the same name.
                if !self.walker.GetParentElement(&list)?.CurrentName()?.to_string().starts_with(server) {
                    return Ok(vec![]);
                }
                let all = list.FindAllBuildCache(TreeScope_Children, &self.any, &self.names)?;
                let (mut below, mut found) = (vec![], false);
                for k in 0..all.Length()? {
                    let e = all.GetElement(k)?;
                    if !found {
                        found = self.ui.CompareElements(&e, &item)?.as_bool();
                        continue;
                    }
                    let kind = e.CachedControlType()?;
                    let name = || e.CachedName().map(|n| n.to_string());
                    below.push(match kind {
                        k if k == UIA_ListItemControlTypeId => Part::Channel,
                        k if k == UIA_ButtonControlTypeId => Part::Button(name()?),
                        k if k == UIA_TextControlTypeId => Part::Text(name()?),
                        _ => Part::Other,
                    });
                    if below.last() == Some(&Part::Channel) {
                        break;
                    }
                }
                let people = say::people(&below);
                // A text channel may have the same name, but nobody below it.
                if !people.is_empty() {
                    return Ok(people);
                }
            }
        }
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "presses the real button in Discord, run while in a voice channel"]
    fn discord_asks_what_to_share() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let r = Reader::new().unwrap();
        assert!(windows().into_iter().any(|h| r.press(h).is_ok()));
    }
    #[test]
    #[ignore = "reads the real window of Discord, run while in a voice channel"]
    fn tells_whether_the_screen_is_shared() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        for _ in 0..3 {
            let t = std::time::Instant::now();
            println!("sharing: {:?}, {:?}", streaming(), t.elapsed());
        }
    }
    #[test]
    #[ignore = "reads the real window of Discord, run while in a voice channel"]
    fn the_channel_is_read_from_the_window() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let r = Reader::new().unwrap();
        let t = std::time::Instant::now();
        let seen = windows().into_iter().find_map(|w| r.look(w)).expect("nobody is in a voice channel");
        // How many, not who.
        println!("{} people, server known: {}, {:?}", seen.people.len(), !say::split(&seen.title).1.is_empty(), t.elapsed());
        assert!(!seen.title.is_empty());
    }
}
