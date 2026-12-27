//! Files dragged into the window, and out of it.
use super::frame::{self, More, MAP};
use super::work::{Link, Msg};
use smooth_core::files;
use smooth_platform::clipboard;
use smooth_platform::fileop::{self, Job};
use smooth_platform::util::{cursor, hwnd};
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

#[implement(IDropTarget)]
struct Target {
    win: isize,
    link: Link,
    files: RefCell<Vec<String>>,
    /// What the other side allows.
    may: Cell<DROPEFFECT>,
    helper: Option<IDropTargetHelper>,
}

fn paths(d: &IDataObject) -> Vec<String> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let v = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::all_dropped(HDROP(m.u.hGlobal.0)) } else { vec![] };
        ReleaseStgMedium(&mut m);
        v
    }
}
/// The folder under the pointer.
fn under(win: isize, x: i32, y: i32) -> Option<String> {
    let (ox, oy, ..) = frame::client(win);
    let (x, y) = ((x - ox) as f32, (y - oy) as f32);
    MAP.with_borrow(|m| m.drops.iter().rev().find(|d| d.0.contains(x, y)).map(|d| d.1.clone()).or_else(|| m.here.clone()))
}

impl Target {
    /// Where to, and whether it moves.
    fn plan(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL) -> Option<(String, bool)> {
        let to = under(self.win, pt.x, pt.y)?;
        let moves = files::drop_moves(&self.files.borrow(), &to, keys.contains(MK_CONTROL), keys.contains(MK_SHIFT))?;
        let may = |e: DROPEFFECT| self.may.get().contains(e);
        match (moves && may(DROPEFFECT_MOVE), may(DROPEFFECT_COPY)) {
            (true, _) => Some((to, true)),
            (_, true) => Some((to, false)),
            _ => None,
        }
    }
    fn effect(p: &Option<(String, bool)>) -> DROPEFFECT {
        match p {
            Some((_, true)) => DROPEFFECT_MOVE,
            Some(_) => DROPEFFECT_COPY,
            None => DROPEFFECT_NONE,
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            self.may.set(*out);
            *self.files.borrow_mut() = d.as_ref().map(paths).unwrap_or_default();
            *out = Target::effect(&self.plan(keys, pt));
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, *out);
            }
        }
        frame::push(More::Over(Some((pt.x, pt.y))));
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let plan = self.plan(keys, pt);
        unsafe {
            *out = Target::effect(&plan);
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, *out);
            }
        }
        frame::push(More::Over(plan.is_some().then_some((pt.x, pt.y))));
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = &self.helper {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        self.files.borrow_mut().clear();
        frame::push(More::Over(None));
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let plan = self.plan(keys, pt);
        frame::push(More::Over(None));
        unsafe {
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, Target::effect(&plan));
            }
            // We do all of a move ourselves. Whoever is told of one may delete what is left, or what is not.
            *out = if matches!(plan, Some((_, false))) { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        let v = self.files.take();
        let Some((to, moves)) = plan else { return Ok(()) };
        // Archivers unpack to a place of their own and tidy up as soon as this returns.
        let temp = std::env::temp_dir().to_string_lossy().into_owned();
        if v.iter().any(|f| files::within(f, &temp)) && !files::within(&to, &temp) {
            let job = Job::Copy(v, to);
            let done = fileop::carry_out(&job, self.win);
            self.link.send(Msg::Done(job, done, super::Way::New));
        } else {
            frame::push(More::Drop(v, to, moves));
        }
        Ok(())
    }
}
pub fn accept(win: isize, link: &Link) {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { win, link: link.clone(), files: Default::default(), may: Cell::new(DROPEFFECT_NONE), helper }.into();
        let _ = RegisterDragDrop(hwnd(win), &t);
    }
}
pub fn refuse(win: isize) {
    unsafe {
        let _ = RevokeDragDrop(hwnd(win));
    }
}

/// Take files out of the window, while the button is down. Windows waits in a loop of its own until it is let go, so that
/// happens elsewhere. The answer is `Msg::Dragged`.
pub fn take(link: &Link, v: Vec<String>) {
    let link = link.clone();
    let ui = unsafe { GetCurrentThreadId() };
    let _ = std::thread::Builder::new().name("drag".into()).spawn(move || unsafe {
        let ole = OleInitialize(None);
        let me = GetCurrentThreadId();
        // The button went down in the window. This lets another thread take over the pointer.
        let shared = AttachThreadInput(me, ui, true).as_bool();
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        if GetAsyncKeyState(button.0 as i32) < 0 {
            if let Ok(d) = crate::take::files(&v) {
                // With this source Windows draws what is dragged.
                let _ = SHDoDragDrop(None, &d, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
            }
        }
        if shared {
            let _ = AttachThreadInput(me, ui, false);
        }
        link.send(Msg::Dragged);
        if ole.is_ok() {
            OleUninitialize();
        }
    });
}
pub fn pointer() -> (i32, i32) {
    cursor()
}
