//! The screens: how large, how fast, which way up, where they stand. What could leave somebody without a picture is
//! only tried: Windows is not told to remember it before `keep`, and `undo` brings back what was there.
use crate::power::{built_in, header, shows_hdr, ColorInfo, COLOR_INFO};
use crate::util::{monitors, text};
use smooth_core::screens::Spot;
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// `\\.\DISPLAY1`.
    pub name: String,
    /// What its maker calls it. Empty if nobody says.
    pub title: String,
    /// Of a laptop.
    pub own: bool,
    pub monitor: isize,
    pub at: Spot,
    pub main: bool,
    pub hz: u32,
    /// Quarter turns.
    pub turn: u32,
    /// Everything it can show the way it is turned: width, height, times a second.
    pub modes: Vec<(u32, u32, u32)>,
    /// What it was made for, turned like it is.
    pub best: Option<(u32, u32)>,
    pub scale: u32,
    pub scales: Vec<u32>,
    pub best_scale: u32,
    /// `None` if it cannot.
    pub hdr: Option<bool>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Together {
    #[default]
    Extend,
    Duplicate,
    /// Only one of them is on.
    One,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct All {
    pub screens: Vec<Shown>,
    /// How many are plugged in, whether they are on or not.
    pub plugged: usize,
    pub together: Together,
}

/// Everything Windows knows about what is on, to give it back later.
#[derive(Clone)]
struct Layout {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
    aware: SET_DISPLAY_CONFIG_FLAGS,
}
static BEFORE: Mutex<Option<Layout>> = Mutex::new(None);
fn before() -> MutexGuard<'static, Option<Layout>> {
    BEFORE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ask(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
    // Between the two questions a screen may have been plugged in.
    for _ in 0..4 {
        unsafe {
            let (mut n, mut k) = (0, 0);
            if GetDisplayConfigBufferSizes(flags, &mut n, &mut k) != ERROR_SUCCESS {
                return None;
            }
            let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); k as usize]);
            match QueryDisplayConfig(flags, &mut n, paths.as_mut_ptr(), &mut k, modes.as_mut_ptr(), None) {
                ERROR_SUCCESS => {
                    paths.truncate(n as usize);
                    modes.truncate(k as usize);
                    return Some((paths, modes));
                }
                ERROR_INSUFFICIENT_BUFFER => {}
                _ => return None,
            }
        }
    }
    None
}
impl Layout {
    fn now() -> Option<Layout> {
        // Windows 10 does not know the changing refresh rates.
        [(QDC_VIRTUAL_MODE_AWARE | QDC_VIRTUAL_REFRESH_RATE_AWARE, SDC_VIRTUAL_MODE_AWARE | SDC_VIRTUAL_REFRESH_RATE_AWARE), (QDC_VIRTUAL_MODE_AWARE, SDC_VIRTUAL_MODE_AWARE)]
            .into_iter()
            .find_map(|(q, aware)| ask(QDC_ONLY_ACTIVE_PATHS | q).map(|(paths, modes)| Layout { paths, modes, aware }))
    }
    fn set(&self, how: SET_DISPLAY_CONFIG_FLAGS) -> bool {
        unsafe { SetDisplayConfig(Some(&self.paths), Some(&self.modes), SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | self.aware | how) == 0 }
    }
    /// Move the pictures: `place` says where the one of a screen goes.
    fn place(&mut self, place: impl Fn(&str) -> Option<(i32, i32)>) {
        let named: Vec<(LUID, u32, String)> = self.paths.iter().map(|p| (p.sourceInfo.adapterId, p.sourceInfo.id, source_name(p))).collect();
        for m in self.modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
            let Some((x, y)) = named.iter().find(|n| (n.0, n.1) == (m.adapterId, m.id)).and_then(|n| place(&n.2)) else { continue };
            m.Anonymous.sourceMode.position = POINTL { x, y };
        }
    }
    /// The same with only one screen left on.
    fn only(mut self, name: &str) -> Option<Layout> {
        self.paths.retain(|p| source_name(p) == name);
        self.paths.truncate(1);
        self.place(|_| Some((0, 0)));
        (!self.paths.is_empty()).then_some(self)
    }
}
fn source_name(p: &DISPLAYCONFIG_PATH_INFO) -> String {
    let mut n = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header: of_source(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME.0, size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(), p), ..Default::default() };
    if unsafe { DisplayConfigGetDeviceInfo(&mut n.header) } == 0 {
        text(&n.viewGdiDeviceName)
    } else {
        String::new()
    }
}
fn of_source(kind: i32, size: usize, p: &DISPLAYCONFIG_PATH_INFO) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind), size: size as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id }
}

// ---- Scale

/// The steps of Windows, in percent. It counts them from the one it recommends.
const STEPS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
/// Not documented; Windows' own settings use these two, and so do many tools.
const GET_SCALE: i32 = -3;
const SET_SCALE: i32 = -4;
#[repr(C)]
struct GetScale {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    least: i32,
    now: i32,
    most: i32,
}
#[repr(C)]
struct SetTo {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    to: i32,
}
/// What is on, what there is, and what is recommended.
fn steps(least: i32, now: i32, most: i32) -> Option<(u32, Vec<u32>, u32)> {
    let best = usize::try_from(least.checked_neg()?).ok()?;
    let last = best.checked_add_signed(most as isize)?.min(STEPS.len() - 1);
    let now = best.checked_add_signed(now as isize)?.min(last);
    Some((STEPS[now], STEPS.get(..=last)?.to_vec(), *STEPS.get(best)?))
}
fn scales(p: &DISPLAYCONFIG_PATH_INFO) -> Option<(u32, Vec<u32>, u32)> {
    let mut g = GetScale { header: of_source(GET_SCALE, size_of::<GetScale>(), p), least: 0, now: 0, most: 0 };
    (unsafe { DisplayConfigGetDeviceInfo(&mut g.header) } == 0).then(|| steps(g.least, g.now, g.most)).flatten()
}
pub fn set_scale(name: &str, percent: u32) -> bool {
    let Some(l) = Layout::now() else { return false };
    let Some(p) = l.paths.iter().find(|p| source_name(p) == name) else { return false };
    let Some((_, all, best)) = scales(p) else { return false };
    let at = |v| all.iter().position(|s| *s == v);
    let (Some(to), Some(best)) = (at(percent), at(best)) else { return false };
    let s = SetTo { header: of_source(SET_SCALE, size_of::<SetTo>(), p), to: to as i32 - best as i32 };
    unsafe { DisplayConfigSetDeviceInfo(&s.header) == 0 }
}

// ---- HDR

const SET_HDR: i32 = 16;
fn hdr(t: &DISPLAYCONFIG_PATH_TARGET_INFO) -> Option<bool> {
    let mut c = ColorInfo { header: header::<ColorInfo>(COLOR_INFO, t), flags: 0, encoding: 0, bits: 0, mode: 0 };
    let can = unsafe {
        if DisplayConfigGetDeviceInfo(&mut c.header) == 0 {
            // It can, and nobody forbids it.
            c.flags & 0x18 == 0x10
        } else {
            let kind = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO.0;
            let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO { header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(kind, t), ..Default::default() };
            DisplayConfigGetDeviceInfo(&mut c.header) == 0 && c.Anonymous.value & 9 == 1
        }
    };
    can.then(|| shows_hdr(t))
}
pub fn set_hdr(name: &str, on: bool) -> bool {
    let Some(l) = Layout::now() else { return false };
    let v: Vec<_> = l.paths.iter().filter(|p| source_name(p) == name).map(|p| p.targetInfo).filter(|t| hdr(t).is_some()).collect();
    // The second is the way before Windows 11 24H2.
    let set = |t: &DISPLAYCONFIG_PATH_TARGET_INFO| {
        [SET_HDR, DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE.0].into_iter().any(|k| {
            let s = SetTo { header: header::<SetTo>(k, t), to: on as i32 };
            unsafe { DisplayConfigSetDeviceInfo(&s.header) == 0 }
        })
    };
    !v.is_empty() && v.iter().all(set)
}

// ---- What there is

fn mode(name: &str, n: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsExW(&HSTRING::from(name), n, &mut d, Default::default()) }.as_bool().then_some(d)
}
fn turned(d: &DEVMODEW) -> u32 {
    unsafe { d.Anonymous1.Anonymous2.dmDisplayOrientation.0 }
}
/// The largest first, each once.
fn tidy(mut v: Vec<(u32, u32, u32)>) -> Vec<(u32, u32, u32)> {
    v.retain(|m| m.0.max(m.1) >= 800 && m.0.min(m.1) >= 600);
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}
/// What a screen really does of all it lists. Asking for each takes a while, so it is asked once.
fn possible(name: &str, title: &str, turn: u32) -> Vec<(u32, u32, u32)> {
    type Known = Vec<((String, u32), Vec<(u32, u32, u32)>)>;
    static KNOWN: Mutex<Known> = Mutex::new(vec![]);
    let key = (format!("{name} {title}"), turn);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = known.iter().find(|k| k.0 == key) {
        return k.1.clone();
    }
    let listed = (0..).map_while(|n| mode(name, ENUM_DISPLAY_SETTINGS_MODE(n))).filter(|d| d.dmBitsPerPel == 32);
    let mut v = tidy(listed.map(|d| (d.dmPelsWidth, d.dmPelsHeight, d.dmDisplayFrequency)).collect());
    v.retain(|m| wanted(name, m.0, m.1, m.2, turn).is_some_and(|d| change(name, &d, CDS_TEST)));
    known.push((key, v.clone()));
    v
}
fn title(t: &DISPLAYCONFIG_PATH_TARGET_INFO) -> String {
    let mut n = DISPLAYCONFIG_TARGET_DEVICE_NAME { header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME.0, t), ..Default::default() };
    if unsafe { DisplayConfigGetDeviceInfo(&mut n.header) } == 0 {
        text(&n.monitorFriendlyDeviceName).trim().to_string()
    } else {
        String::new()
    }
}
fn best(t: &DISPLAYCONFIG_PATH_TARGET_INFO) -> Option<(u32, u32)> {
    let mut n = DISPLAYCONFIG_TARGET_PREFERRED_MODE { header: header::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE.0, t), ..Default::default() };
    (unsafe { DisplayConfigGetDeviceInfo(&mut n.header) } == 0 && n.width > 0).then_some((n.width, n.height))
}

pub fn all() -> All {
    let Some(l) = Layout::now() else { return All::default() };
    let mut out = All::default();
    for m in monitors() {
        let here: Vec<&DISPLAYCONFIG_PATH_INFO> = l.paths.iter().filter(|p| source_name(p) == m.name).collect();
        let (Some(first), Some(now)) = (here.first(), mode(&m.name, ENUM_CURRENT_SETTINGS)) else { continue };
        if here.len() > 1 {
            out.together = Together::Duplicate;
        }
        let turn = turned(&now);
        let (scale, scales, best_scale) = scales(first).unwrap_or(((m.scale * 100.0).round() as u32, vec![], 0));
        let mut names: Vec<String> = here.iter().map(|p| title(&p.targetInfo)).filter(|s| !s.is_empty()).collect();
        names.dedup();
        let title = names.join(" + ");
        out.screens.push(Shown {
            own: here.len() == 1 && built_in(first.targetInfo.outputTechnology),
            monitor: m.id,
            at: Spot { x: m.x, y: m.y, w: m.w, h: m.h },
            main: m.primary,
            hz: now.dmDisplayFrequency,
            turn,
            modes: possible(&m.name, &title, turn),
            title,
            best: best(&first.targetInfo).map(|(w, h)| if turn % 2 == 1 { (h, w) } else { (w, h) }),
            scale,
            scales,
            best_scale,
            hdr: here.iter().filter_map(|p| hdr(&p.targetInfo)).reduce(|a, b| a && b),
            name: m.name,
        });
    }
    let mut plugged: Vec<(u32, i32, u32)> =
        ask(QDC_ALL_PATHS).map(|v| v.0).unwrap_or_default().iter().map(|p| p.targetInfo).filter(|t| t.targetAvailable.as_bool()).map(|t| (t.adapterId.LowPart, t.adapterId.HighPart, t.id)).collect();
    plugged.sort_unstable();
    plugged.dedup();
    out.plugged = plugged.len().max(l.paths.len());
    if out.plugged > 1 && l.paths.len() == 1 {
        out.together = Together::One;
    }
    out
}

// ---- Changes

/// Do something that can be undone. Whatever was there before the first of several changes comes back.
fn attempt(f: impl FnOnce(&Layout) -> bool) -> bool {
    let mut b = before();
    let Some(now) = Layout::now() else { return false };
    let ok = f(&now);
    if ok && b.is_none() {
        *b = Some(now);
    }
    ok
}
/// What has been tried is meant to stay.
pub fn keep() -> bool {
    let mut b = before();
    b.take().is_none() || Layout::now().is_some_and(|l| l.set(SDC_APPLY | SDC_SAVE_TO_DATABASE))
}
/// Back to what was there. Nothing happens if nothing was tried.
pub fn undo() -> bool {
    let mut b = before();
    b.take().is_none_or(|l| l.set(SDC_APPLY | SDC_SAVE_TO_DATABASE))
}

fn wanted(name: &str, w: u32, h: u32, hz: u32, turn: u32) -> Option<DEVMODEW> {
    let mut d = mode(name, ENUM_CURRENT_SETTINGS)?;
    (d.dmPelsWidth, d.dmPelsHeight, d.dmDisplayFrequency) = (w, h, hz);
    d.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(turn);
    d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION;
    Some(d)
}
fn change(name: &str, d: &DEVMODEW, how: CDS_TYPE) -> bool {
    unsafe { ChangeDisplaySettingsExW(&HSTRING::from(name), Some(d), None, how, None) == DISP_CHANGE_SUCCESSFUL }
}
/// Another size, speed or direction. Sizes are the way it is turned then.
pub fn try_mode(name: &str, w: u32, h: u32, hz: u32, turn: u32) -> bool {
    let Some(d) = wanted(name, w, h, hz, turn) else { return false };
    change(name, &d, CDS_TEST) && attempt(|_| change(name, &d, CDS_TYPE(0)))
}
/// `name`: the one that stays on.
pub fn try_together(how: Together, name: &str) -> bool {
    let set = |f| unsafe { SetDisplayConfig(None, None, SDC_APPLY | f) == 0 };
    attempt(|now| match how {
        Together::Extend => set(SDC_TOPOLOGY_EXTEND),
        Together::Duplicate => set(SDC_TOPOLOGY_CLONE),
        Together::One => now.clone().only(name).is_some_and(|l| l.set(SDC_APPLY)),
    })
}
/// Where each of them stands from now on. The one at 0, 0 is the main one.
pub fn arrange(v: &[(String, i32, i32)]) -> bool {
    let b = before();
    let Some(mut l) = Layout::now() else { return false };
    l.place(|n| v.iter().find(|x| x.0 == n).map(|x| (x.1, x.2)));
    // While something is being tried, this is a part of it.
    l.set(if b.is_some() { SDC_APPLY } else { SDC_APPLY | SDC_SAVE_TO_DATABASE })
}

// ---- Which is which

const NUMBERS: PCWSTR = w!("ClearpaneNumber");
unsafe extern "system" fn number(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let back = CreateSolidBrush(COLORREF(0x26_2220));
                FillRect(dc, &r, back);
                let font = CreateFontW(-(r.bottom * 6 / 10), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI Variable Display"));
                let old = SelectObject(dc, font.into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0xFF_FFFF));
                let mut s: Vec<u16> = GetWindowLongPtrW(h, GWLP_USERDATA).to_string().encode_utf16().collect();
                DrawTextW(dc, &mut s, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(dc, old);
                let _ = (DeleteObject(font.into()), DeleteObject(back.into()));
                let _ = EndPaint(h, &p);
                LRESULT(0)
            }
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
/// Show on every screen for a moment which number it has.
pub fn identify(names: Vec<String>) {
    crate::util::thread("numbers", move || unsafe {
        let me: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(number), hInstance: me, lpszClassName: NUMBERS, ..Default::default() });
        let mut made = vec![];
        for m in monitors() {
            let Some(n) = names.iter().position(|x| *x == m.name) else { continue };
            let (size, gap) = ((170.0 * m.scale) as i32, (36.0 * m.scale) as i32);
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let Ok(h) = CreateWindowExW(style, NUMBERS, None, WS_POPUP, m.x + gap, m.y + m.h - gap - size, size, size, None, None, Some(me), None) else { continue };
            SetWindowLongPtrW(h, GWLP_USERDATA, n as isize + 1);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, size_of_val(&round) as u32);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            made.push(h);
        }
        let timer = SetTimer(None, 0, 2500, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() && !(m.message == WM_TIMER && m.hwnd.is_invalid()) {
            DispatchMessageW(&m);
        }
        let _ = KillTimer(None, timer);
        for h in made {
            let _ = DestroyWindow(h);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_is_counted_from_the_recommended_step() {
        // Recommended 100, up to 175, and it is on 125.
        assert_eq!(steps(0, 1, 3), Some((125, vec![100, 125, 150, 175], 100)));
        assert_eq!(steps(-2, 0, 1), Some((150, vec![100, 125, 150, 175], 150)));
        assert_eq!(steps(-2, -2, 1).map(|s| s.0), Some(100));
        // Nonsense is no answer, or a careful one.
        assert_eq!((steps(1, 0, 0), steps(-40, 0, 2), steps(-1, -5, 2)), (None, None, None));
        assert_eq!(steps(-2, 90, 90).map(|s| (s.0, s.1.len())), Some((500, 12)));
    }
    #[test]
    fn modes_are_listed_once_and_the_largest_first() {
        let v = tidy(vec![(640, 480, 60), (1280, 720, 60), (1920, 1080, 60), (1920, 1080, 144), (1920, 1080, 60), (1080, 1920, 60)]);
        assert_eq!(v, [(1920, 1080, 144), (1920, 1080, 60), (1280, 720, 60), (1080, 1920, 60)]);
    }
    #[test]
    fn structures_have_the_size_windows_expects() {
        assert_eq!((size_of::<GetScale>(), size_of::<SetTo>()), (32, 24));
    }
    #[test]
    fn without_a_change_there_is_nothing_to_undo() {
        assert!(undo() && keep());
    }
    /// Everything is set to what it already is, so nothing may look different afterwards.
    #[test]
    #[ignore = "needs real screens"]
    fn what_is_there_can_be_set_again() {
        let a = all();
        let same = |what: &str| {
            let b = all();
            let plain = |a: &All| a.screens.iter().map(|s| (s.name.clone(), s.at, s.main, s.hz, s.turn, s.scale, s.hdr)).collect::<Vec<_>>();
            assert_eq!((plain(&a), a.together), (plain(&b), b.together), "{what}");
        };
        assert!(attempt(|l| l.set(SDC_APPLY)) && before().is_some() && undo() && before().is_none());
        same("undo");
        assert!(attempt(|l| l.set(SDC_APPLY)) && keep() && before().is_none());
        same("keep");
        assert!(arrange(&a.screens.iter().map(|s| (s.name.clone(), s.at.x, s.at.y)).collect::<Vec<_>>()));
        same("arrange");
        for s in &a.screens {
            assert!(try_mode(&s.name, s.at.w as u32, s.at.h as u32, s.hz, s.turn) && keep() && set_scale(&s.name, s.scale));
            assert!(s.hdr.is_none_or(|on| set_hdr(&s.name, on)));
        }
        same("modes, scale and HDR");
        assert!(!try_mode(&a.screens[0].name, 12345, 7, 1, 0) && !set_scale(&a.screens[0].name, 133) && !set_scale("nobody", 100));
    }
    /// Asks Windows whether it would do these, and lets it do none of them.
    #[test]
    #[ignore = "needs real screens"]
    fn windows_would_do_it() {
        let a = all();
        let t = std::time::Instant::now();
        let again = all();
        println!("{:?} once it is known: {:?}", t.elapsed(), again == a);
        let now = Layout::now().unwrap();
        assert!(now.set(SDC_VALIDATE), "as it is");
        for s in &a.screens {
            println!("{}: only this {}", s.name, now.clone().only(&s.name).unwrap().set(SDC_VALIDATE));
            for turn in 0..4 {
                let (w, h) = if turn % 2 == s.turn % 2 { (s.at.w, s.at.h) } else { (s.at.h, s.at.w) };
                println!("turned {turn}: {}", change(&s.name, &wanted(&s.name, w as u32, h as u32, s.hz, turn).unwrap(), CDS_TEST));
            }
            let bad = s.modes.iter().filter(|m| !change(&s.name, &wanted(&s.name, m.0, m.1, m.2, s.turn).unwrap(), CDS_TEST)).count();
            println!("{} modes, {bad} refused", s.modes.len());
            let mut moved = now.clone();
            let all: Vec<Spot> = a.screens.iter().map(|x| x.at).collect();
            let to = smooth_core::screens::from(&all, a.screens.iter().position(|x| x == s).unwrap());
            moved.place(|n| a.screens.iter().position(|x| x.name == n).map(|i| (to[i].x, to[i].y)));
            println!("as the main one: {}", moved.set(SDC_VALIDATE));
        }
        for t in [SDC_TOPOLOGY_EXTEND, SDC_TOPOLOGY_CLONE] {
            println!("{t:?}: {}", unsafe { SetDisplayConfig(None, None, SDC_VALIDATE | t) });
        }
    }
}
