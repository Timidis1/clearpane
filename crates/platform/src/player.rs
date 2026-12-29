//! What a player has in its own window and tells nobody: how loud it is there, and whether the song is among the
//! liked ones. Read the way a screen reader does, and only while somebody looks at the music.
use crate::util::{hwnd, process_path};
use crate::Post;
use smooth_core::players;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    /// The app this is about, as in `media::Track`.
    pub app: String,
    /// From 0 to 1, the way its own slider stands.
    pub volume: Option<f32>,
    /// The steps it moves in when somebody else moves it.
    pub step: f32,
    pub liked: Option<bool>,
}

/// How a player turns its slider into loudness, roughly: ears hear it that way.
const CURVE: f32 = 3.0;

impl Own {
    /// `v` for a player that only takes steps: its own slider goes to the step above, and the mixer of Windows takes away the rest.
    pub fn split(&self, v: f32) -> (f32, f32) {
        if self.step <= 0.0 || v <= 0.0 {
            return (v.max(0.0), 1.0);
        }
        // A hair above a step is the step.
        let to = (((v / self.step - 0.02).ceil() * self.step).max(self.step)).min(1.0);
        (to, (v / to).min(1.0).powf(CURVE))
    }
    /// What both of them make together.
    pub fn joined(volume: f32, mixer: f32) -> f32 {
        volume * mixer.max(0.0).powf(1.0 / CURVE)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// This app plays now.
    App(String),
    /// Somebody is looking.
    Watch(bool),
    Volume(f32),
    /// Like the song. If it is liked already, the player shows what can be done about it.
    Like,
}

/// How often to look, and how often in vain: a player only describes its window some seconds after the first question.
const EACH: Duration = Duration::from_millis(500);
const TRIES: u32 = 16;
/// For this long a player is held to the volume it was given.
const SURE: Duration = Duration::from_secs(3);

pub fn start(post: Post<Own>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("player", move || {
        let Ok(r) = Reader::new() else { return };
        let (mut app, mut watch, mut tries) = (String::new(), false, 0);
        let mut bar: Option<Bar> = None;
        let mut last = Own::default();
        // What it was told last. Behind other windows a player answers late, or misses one of several.
        let mut want: Option<(f32, Instant)> = None;
        let mut next: Option<Cmd> = None;
        loop {
            want = want.filter(|w| w.1.elapsed() < SURE);
            let busy = !app.is_empty() && (want.is_some() || watch && (bar.is_some() || tries < TRIES) || bar.is_none() && tries > 0 && tries < TRIES);
            let c = match next.take() {
                Some(c) => Some(c),
                None if busy => match rx.recv_timeout(EACH) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                },
            };
            match c {
                Some(Cmd::App(a)) if a == app => {}
                Some(Cmd::App(a)) => {
                    (app, bar, tries, want) = (a, None, 0, None);
                    last = Own { app: app.clone(), ..Default::default() };
                    post(last.clone());
                }
                Some(Cmd::Watch(on)) => {
                    if on && !watch {
                        tries = 0;
                    }
                    watch = on;
                }
                Some(Cmd::Volume(mut v)) => {
                    // Only the last of many, while it is being dragged.
                    while let Ok(c) = rx.try_recv() {
                        match c {
                            Cmd::Volume(n) => v = n,
                            c => {
                                next = Some(c);
                                break;
                            }
                        }
                    }
                    if bar.as_ref().is_some_and(|b| b.set(v).is_ok()) {
                        last.volume = Some(v);
                        want = Some((v, Instant::now()));
                    }
                    continue;
                }
                Some(Cmd::Like) => {
                    if let Some(b) = &bar {
                        let _ = r.like(b);
                    }
                }
                None => {}
            }
            if app.is_empty() || !watch && want.is_none() && tries >= 1 && bar.is_some() {
                continue;
            }
            if bar.is_none() {
                tries += 1;
                bar = windows(&app).into_iter().find_map(|h| r.bar(h).ok());
            }
            let Some(b) = &bar else { continue };
            let Ok(volume) = b.volume() else {
                // The window has changed. Look for it anew.
                (bar, tries) = (None, 1);
                continue;
            };
            if let Some((v, _)) = want.filter(|w| (w.0 - volume).abs() > 0.005) {
                let _ = b.set(v);
            }
            let now = Own { app: app.clone(), volume: Some(want.map_or(volume, |w| w.0)), step: b.step, liked: r.liked(b).map(|l| l.0) };
            if now != last {
                last = now.clone();
                post(now);
            }
        }
    });
    tx
}

/// The windows with a title of the program that calls itself `app` as a player.
fn windows(app: &str) -> Vec<isize> {
    unsafe extern "system" fn add(h: HWND, all: LPARAM) -> BOOL {
        unsafe {
            if GetWindowTextLengthW(h) > 0 {
                (*(all.0 as *mut Vec<isize>)).push(h.0 as isize);
            }
        }
        true.into()
    }
    let mut all: Vec<isize> = vec![];
    let mut known: Vec<(u32, bool)> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
        all.retain(|h| {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd(*h), Some(&mut pid));
            known.iter().find(|k| k.0 == pid).map(|k| k.1).unwrap_or_else(|| {
                let is = process_path(pid).is_some_and(|p| players::is_of(app, &p));
                known.push((pid, is));
                is
            })
        });
        all.sort_by_key(|h| !IsWindowVisible(hwnd(*h)).as_bool());
    }
    all
}

/// Where a player has its controls.
struct Bar {
    window: isize,
    all: IUIAutomationElement,
    slider: IUIAutomationRangeValuePattern,
    most: f64,
    step: f32,
}
impl Bar {
    fn volume(&self) -> Result<f32> {
        Ok((unsafe { self.slider.CurrentValue()? } / self.most).clamp(0.0, 1.0) as f32)
    }
    fn set(&self, v: f32) -> Result<()> {
        unsafe { self.slider.SetValue(v.clamp(0.0, 1.0) as f64 * self.most) }
    }
}

struct Reader {
    ui: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    slider: IUIAutomationCondition,
    button: IUIAutomationCondition,
    names: IUIAutomationCacheRequest,
}
impl Reader {
    fn new() -> Result<Reader> {
        unsafe {
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(ui) = ui.cast::<IUIAutomation2>() {
                // Otherwise whatever is moved gets the keyboard first, and the player comes to the front.
                let _ = ui.SetAutoSetFocus(false);
                // If the player hangs, we do not hang with it for long.
                let _ = ui.SetConnectionTimeout(2000);
                let _ = ui.SetTransactionTimeout(2000);
            }
            let kind = |k: UIA_CONTROLTYPE_ID| ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k.0));
            let names = ui.CreateCacheRequest()?;
            names.AddProperty(UIA_NamePropertyId)?;
            let button = ui.CreateOrCondition(&kind(UIA_ButtonControlTypeId)?, &kind(UIA_CheckBoxControlTypeId)?)?;
            Ok(Reader { walker: ui.ControlViewWalker()?, slider: kind(UIA_SliderControlTypeId)?, button, names, ui })
        }
    }
    /// The volume is a slider beside another one, for the place in the song. What is around both of them is the bar.
    fn bar(&self, window: isize) -> Result<Bar> {
        unsafe {
            let root = self.ui.ElementFromHandle(hwnd(window))?;
            let all = root.FindAll(TreeScope_Descendants, &self.slider)?;
            for i in 0..all.Length()? {
                let e = all.GetElement(i)?;
                let Ok(slider) = e.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId) else { continue };
                let most = slider.CurrentMaximum()?;
                if slider.CurrentIsReadOnly()?.as_bool() || slider.CurrentMinimum()? != 0.0 || !players::is_volume(&e.CurrentName()?.to_string(), most) {
                    continue;
                }
                let mut up = e;
                for _ in 0..8 {
                    up = self.walker.GetParentElement(&up)?;
                    if self.ui.CompareElements(&up, &root)?.as_bool() {
                        break;
                    }
                    if up.FindAll(TreeScope_Descendants, &self.slider)?.Length()? > 1 {
                        let step = (slider.CurrentSmallChange().unwrap_or(0.0) / most).clamp(0.0, 0.25) as f32;
                        return Ok(Bar { window, all: up, slider, most, step });
                    }
                }
            }
        }
        Err(ERROR_NOT_FOUND.into())
    }
    /// Is the song liked, and the button for it. Only the one in the bar is about this song.
    fn liked(&self, b: &Bar) -> Option<(bool, IUIAutomationElement)> {
        unsafe {
            let all = b.all.FindAllBuildCache(TreeScope_Descendants, &self.button, &self.names).ok()?;
            (0..all.Length().ok()?).find_map(|i| {
                let e = all.GetElement(i).ok()?;
                let liked = players::liked(&e.CachedName().ok()?.to_string())?;
                // The name may stay the same while the button is pressed in.
                let on = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).and_then(|t| t.CurrentToggleState()).is_ok_and(|s| s == ToggleState_On);
                Some((liked || on, e))
            })
        }
    }
    fn like(&self, b: &Bar) -> Result<()> {
        let (liked, e) = self.liked(b).ok_or(Error::from(ERROR_NOT_FOUND))?;
        if liked {
            crate::wins::activate(b.window);
        }
        unsafe {
            match e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                Ok(i) => i.Invoke(),
                Err(_) => e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?.Toggle(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps_are_not_heard() {
        let spotify = Own { step: 0.1, ..Default::default() };
        assert_eq!(spotify.split(0.0), (0.0, 1.0));
        for n in 1..=100 {
            let v = n as f32 / 100.0;
            let (to, rest) = spotify.split(v);
            assert!((to * 10.0 - (to * 10.0).round()).abs() < 0.001 && to > v - 0.003 && to < v + 0.1, "{v}: {to}");
            assert!((Own::joined(to, rest) - v).abs() < 0.003, "{v}: {to} and {rest}");
        }
        assert_eq!(spotify.split(0.2).1, 1.0);
        assert_eq!(Own::default().split(0.37), (0.37, 1.0));
    }
    #[test]
    #[ignore = "reads the real player, and makes it a little quieter for a moment"]
    fn the_volume_is_the_one_of_the_player() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let app = std::env::var("SMOOTH_PLAYER").unwrap_or("Spotify".into());
        let r = Reader::new().unwrap();
        let t = Instant::now();
        let b = (0..TRIES).find_map(|_| {
            windows(&app).into_iter().find_map(|h| r.bar(h).ok()).or_else(|| {
                std::thread::sleep(EACH);
                None
            })
        });
        let b = b.expect("no player");
        let was = b.volume().unwrap();
        println!("found in {:?}, volume {was}, liked {:?}", t.elapsed(), r.liked(&b).map(|l| l.0));
        let step = b.step;
        // Quieter is less of a surprise.
        let other = if was >= step { was - step } else { was + step };
        let front = unsafe { GetForegroundWindow() };
        // How long until the player says so itself.
        let go = |to: f32| {
            let t = Instant::now();
            b.set(to).unwrap();
            while (b.volume().unwrap() - to).abs() > 0.005 && t.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(20));
            }
            (b.volume().unwrap(), t.elapsed())
        };
        let (there, back) = (go(other), go(was));
        println!("step {step}, to {other}: {there:?}, back to {was}: {back:?}");
        assert!(front == unsafe { GetForegroundWindow() }, "the player came to the front");
        assert!((there.0 - other).abs() < 0.005 && (back.0 - was).abs() < 0.005);
    }
}
