//! The buttons programs put under the preview of their window (`ITaskbarList3::ThumbBarAddButtons`), such as those of a music player.
//! They go to the window that `Shell_TrayWnd` names as its list of tasks. Ours stands in for Explorer's, keeps a copy, and passes every
//! message on. Nothing of this is documented; it was found by looking at what arrives.
use crate::image::{self, Pixels};
use crate::tray::{explorer, sh_shared};
use crate::util::{hwnd, id};
use crate::Post;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where `Shell_TrayWnd` says which window keeps the list of tasks.
pub(crate) const TASKS: PCWSTR = w!("TaskbandHWND");

const ADD: u32 = WM_USER + 76;
const UPDATE: u32 = WM_USER + 77;
const IMAGES: u32 = WM_USER + 78;
const TIP: u32 = WM_USER + 80;
const CLIP: u32 = WM_USER + 81;
const OVERLAY_TEXT: u32 = WM_USER + 85;

/// One button as it is sent: mask, id, position in the list of pictures, icon, 260 characters of text, flags.
const ONE: usize = 540;
/// Windows allows no more.
const MOST: usize = 7;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub id: u32,
    pub tip: String,
    pub image: Option<Arc<Pixels>>,
    flags: i32,
}
impl Button {
    fn has(&self, f: THUMBBUTTONFLAGS) -> bool {
        self.flags & f.0 != 0
    }
    pub fn hidden(&self) -> bool {
        self.has(THBF_HIDDEN)
    }
    pub fn disabled(&self) -> bool {
        self.has(THBF_DISABLED)
    }
    /// Only something to look at.
    pub fn still(&self) -> bool {
        self.has(THBF_NONINTERACTIVE)
    }
    /// Without a surface of its own.
    pub fn bare(&self) -> bool {
        self.has(THBF_NOBACKGROUND)
    }
    /// The previews go once it is pressed.
    pub fn dismisses(&self) -> bool {
        self.has(THBF_DISMISSONCLICK)
    }
}

/// What a message says about one button. Whatever is `None` stays as it was.
#[derive(Debug, Default, PartialEq)]
struct Sent {
    id: u32,
    place: Option<u32>,
    icon: Option<isize>,
    tip: Option<String>,
    flags: Option<i32>,
}

fn parse(b: &[u8]) -> Vec<Sent> {
    let num = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let Some((n, rest)) = b.split_at_checked(4) else { return vec![] };
    let one = |q: &[u8]| {
        let mask = num(q, 0) as i32;
        let has = |m: THUMBBUTTONMASK| mask & m.0 != 0;
        let text: Vec<u16> = q[16..536].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        Sent {
            id: num(q, 4),
            place: has(THB_BITMAP).then(|| num(q, 8)),
            // Handles have 32 bits that count, also between programs of different kinds.
            icon: has(THB_ICON).then(|| num(q, 12) as i32 as isize),
            tip: has(THB_TOOLTIP).then(|| String::from_utf16_lossy(&text)),
            flags: has(THB_FLAGS).then(|| num(q, 536) as i32),
        }
    };
    rest.as_chunks::<ONE>().0.iter().take((num(n, 0) as usize).min(MOST)).map(|q| one(q)).collect()
}

/// The buttons of one window, and the pictures they can choose from.
#[derive(Default)]
struct Bar {
    buttons: Vec<Button>,
    images: Vec<Option<Arc<Pixels>>>,
}
impl Bar {
    /// `anew`: these are all there are. Otherwise only what is known already changes.
    fn apply(&mut self, sent: Vec<Sent>, anew: bool, icon: impl Fn(isize) -> Option<Pixels>) {
        if anew {
            self.buttons = sent.iter().map(|s| Button { id: s.id, ..Default::default() }).collect();
        }
        for s in sent {
            let Some(b) = self.buttons.iter_mut().find(|b| b.id == s.id) else { continue };
            if let Some(p) = s.place {
                b.image = self.images.get(p as usize).cloned().flatten();
            }
            if let Some(i) = s.icon {
                b.image = icon(i).map(Arc::new);
            }
            if let Some(t) = s.tip {
                b.tip = t;
            }
            if let Some(f) = s.flags {
                b.flags = f;
            }
        }
    }
}

struct Host {
    bars: HashMap<isize, Bar>,
    post: Post<(isize, Vec<Button>)>,
    window: isize,
}
thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });

/// Memory that was shared with us, copied. `size` finds out from its beginning how much of it counts.
fn shared(l: LPARAM, size: impl Fn(&[u8]) -> usize) -> Option<Vec<u8>> {
    let sh = sh_shared().filter(|_| l.0 != 0)?;
    unsafe {
        let p = (sh.lock)(l.0 as *mut c_void, GetCurrentProcessId());
        if p.is_null() {
            return None;
        }
        let mut m = MEMORY_BASIC_INFORMATION::default();
        let known = VirtualQuery(Some(p), &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) != 0;
        let there = if known { (m.BaseAddress as usize + m.RegionSize).saturating_sub(p as usize) } else { 0 };
        let all = std::slice::from_raw_parts(p as *const u8, there);
        let out = all.get(..size(all)).map(<[u8]>::to_vec);
        let _ = (sh.unlock)(p);
        out
    }
}
fn first(b: &[u8]) -> usize {
    b.first_chunk::<4>().map_or(0, |n| u32::from_le_bytes(*n) as usize)
}
/// How much of the shared memory a message needs, or `None` if it brings none.
fn extent(m: u32) -> Option<fn(&[u8]) -> usize> {
    match m {
        ADD | UPDATE => Some(|b| 4 + first(b).min(MOST) * ONE),
        IMAGES => Some(|b| first(b).saturating_add(4)),
        TIP | OVERLAY_TEXT => Some(|b| b.as_chunks::<2>().0.iter().position(|c| *c == [0, 0]).map_or(b.len(), |n| n * 2 + 2)),
        CLIP => Some(|_| size_of::<RECT>()),
        _ => None,
    }
}

/// Explorer's own list of tasks.
fn real() -> Option<HWND> {
    explorer().map(|e| unsafe { GetPropW(e, TASKS) }).filter(|h| !h.is_invalid()).map(|h| HWND(h.0))
}
fn forward(m: u32, w: WPARAM, l: LPARAM, bytes: Option<&[u8]>) -> LRESULT {
    let Some(to) = real() else { return LRESULT(0) };
    let send = |l| {
        let mut out = 0usize;
        unsafe { SendMessageTimeoutW(to, m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out)) };
        LRESULT(out as isize)
    };
    // Memory is shared with one program only. This was for us, so Explorer needs its own.
    let (Some(b), Some(sh)) = (bytes, sh_shared()) else { return send(l) };
    let pid = crate::wins::pid(to);
    unsafe {
        let copy = (sh.alloc)(b.as_ptr() as _, b.len() as u32, pid);
        if copy.is_null() {
            return LRESULT(0);
        }
        let out = send(LPARAM(copy as isize));
        let _ = (sh.free)(copy, pid);
        out
    }
}

/// The pictures of an image list, as `ImageList_Write` has left them.
fn images(b: &[u8]) -> Vec<Option<Arc<Pixels>>> {
    unsafe {
        let Some(s) = SHCreateMemStream(Some(b)) else { return vec![] };
        let list = ImageList_Read(&s);
        if list.is_invalid() {
            return vec![];
        }
        let one = |i| {
            let icon = ImageList_GetIcon(list, i, ILD_TRANSPARENT);
            let p = image::from_hicon(icon);
            let _ = DestroyIcon(icon);
            p.map(Arc::new)
        };
        let v = (0..ImageList_GetImageCount(list).clamp(0, 64)).map(one).collect();
        let _ = ImageList_Destroy(Some(list));
        v
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m < WM_USER {
        return unsafe { DefWindowProcW(h, m, w, l) };
    }
    let bytes = extent(m).and_then(|size| shared(l, size));
    if let (ADD | UPDATE | IMAGES, Some(b)) = (m, &bytes) {
        let win = w.0 as isize;
        let news = HOST.with_borrow_mut(|host| {
            let host = host.as_mut()?;
            let bar = host.bars.entry(win).or_default();
            if m == IMAGES {
                bar.images = images(&b[4..]);
                return None;
            }
            let was = bar.buttons.clone();
            // Before Explorer has them: the icons may be gone afterwards.
            bar.apply(parse(b), m == ADD, |i| image::from_hicon(HICON(i as _)));
            (was != bar.buttons).then(|| (host.post.clone(), bar.buttons.clone()))
        });
        if let Some((post, v)) = news {
            post((win, v));
        }
    }
    let out = forward(m, w, l, bytes.as_deref());
    // Explorer takes the buttons of a window only once. We take them again, so for the program this went well.
    if m == ADD && bytes.is_some() {
        return LRESULT(0);
    }
    out
}

/// Make the window that stands in for Explorer's. It belongs to the thread of the tray.
pub(crate) fn open(post: Post<(isize, Vec<Button>)>) -> Option<HWND> {
    unsafe {
        let hi = GetModuleHandleW(None).ok()?;
        const CLASS: PCWSTR = w!("SmoothTasks");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, ..Default::default() });
        let h = CreateWindowExW(Default::default(), CLASS, None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi.into()), None).ok()?;
        // Programs with fewer rights than we have may talk to it too, as they may to Explorer.
        for m in WM_USER + 50..=WM_USER + 100 {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        HOST.set(Some(Host { bars: HashMap::new(), post, window: id(h) }));
        Some(h)
    }
}
pub(crate) fn window() -> Option<HWND> {
    HOST.with_borrow(|h| h.as_ref().map(|h| hwnd(h.window)))
}
/// Forget windows that are gone.
pub(crate) fn sweep() {
    let gone: Vec<_> = HOST.with_borrow_mut(|host| {
        let Some(host) = host else { return vec![] };
        let gone: Vec<isize> = host.bars.keys().copied().filter(|h| unsafe { !IsWindow(Some(hwnd(*h))).as_bool() }).collect();
        gone.into_iter().filter(|h| host.bars.remove(h).is_some_and(|b| !b.buttons.is_empty())).map(|h| (host.post.clone(), h)).collect()
    });
    for (post, h) in gone {
        post((h, vec![]));
    }
}
/// Programs find their way back to Explorer's once ours is gone.
pub(crate) fn close() {
    if let Some(h) = HOST.take() {
        unsafe {
            let _ = DestroyWindow(hwnd(h.window));
        }
    }
}
/// Have programs that run already send their buttons again, as they do for a taskbar that has just started.
pub fn ask(windows: impl IntoIterator<Item = isize>) {
    unsafe {
        let m = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
        for h in windows {
            let _ = PostMessageW(Some(hwnd(h)), m, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn press(window: isize, button: u32) {
    crate::wins::let_forward();
    unsafe {
        let _ = PostMessageW(Some(hwnd(window)), WM_COMMAND, WPARAM((THBN_CLICKED << 16 | button & 0xffff) as usize), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(mask: i32, id: u32, icon: u32, tip: &str, flags: i32) -> Vec<u8> {
        let mut b: Vec<u8> = [mask as u32, id, 1, icon].iter().flat_map(|n| n.to_le_bytes()).collect();
        b.extend(tip.encode_utf16().flat_map(u16::to_le_bytes));
        b.resize(536, 0);
        b.extend(flags.to_le_bytes());
        b
    }
    fn message(v: &[Vec<u8>]) -> Vec<u8> {
        (v.len() as u32).to_le_bytes().into_iter().chain(v.concat()).collect()
    }
    fn picture(i: isize) -> Option<Pixels> {
        (i != 0).then(|| Pixels { w: 1, h: 1, bgra: vec![i as u8; 4] })
    }

    #[test]
    fn buttons_are_read_and_kept_up_to_date() {
        let mut bar = Bar::default();
        bar.apply(parse(&message(&[one(14, 7, 3, "Shuffle", 0), one(14, 8, 4, "Pause", 8)])), true, picture);
        assert_eq!(bar.buttons.iter().map(|b| (b.id, b.tip.as_str(), b.hidden())).collect::<Vec<_>>(), [(7, "Shuffle", false), (8, "Pause", true)]);
        // Only the flags are said to count, and a button nobody has added stays away.
        bar.apply(parse(&message(&[one(8, 8, 9, "no", 1), one(14, 99, 9, "no", 0)])), false, picture);
        assert_eq!(bar.buttons.len(), 2);
        assert_eq!((bar.buttons[1].tip.as_str(), bar.buttons[1].disabled(), bar.buttons[1].hidden()), ("Pause", true, false));
        assert_eq!(bar.buttons[1].image.as_ref().unwrap().bgra[0], 4);
        // A program that starts over replaces all of them.
        bar.apply(parse(&message(&[one(14, 1, 3, "Play", 0)])), true, picture);
        assert_eq!(bar.buttons.len(), 1);
    }
    #[test]
    fn pictures_can_come_from_a_list() {
        let mut bar = Bar { images: vec![None, picture(5).map(Arc::new)], ..Default::default() };
        bar.apply(parse(&message(&[one(1, 7, 0, "", 0)])), true, picture);
        assert_eq!(bar.buttons[0].image.as_ref().unwrap().bgra[0], 5);
    }
    #[test]
    fn anything_can_arrive() {
        let whole = message(&[one(15, 7, 3, "x", 0)]);
        for n in 0..whole.len() {
            assert!(parse(&whole[..n]).is_empty());
        }
        let mut lies = whole.clone();
        lies[..4].fill(0xff);
        assert_eq!(parse(&lies).len(), 1);
        for m in [ADD, UPDATE, IMAGES, TIP, CLIP, OVERLAY_TEXT] {
            let size = extent(m).unwrap();
            for b in [&[][..], &[0xff; 3], &[0xff; 64]] {
                let _ = b.get(..size(b));
            }
        }
        assert_eq!(extent(TIP).unwrap()(&[65, 0, 0, 0, 9, 9]), 4);
        assert!(images(&[1, 2, 3]).is_empty());
    }
}
