//! The windows that come up while files are copied, moved or deleted: how far it is, and what has to be decided.
//! Every job has a thread and a window of its own, so none of them waits for another, or for the window it was started in.
use super::frame::{self, More};
use super::view::glyph;
use super::{changed_at, config_file, motion, palette, strength, style};
use crate::ui::{bytes, g, Role, Ui};
use crate::uia::{Node, Snap};
use crate::win::{self, Button, Ev};
use smooth_compose::parts::Frame;
use smooth_compose::{Align, Bitmap, Gfx, Glass, GlassStyle, Layer, Painter, Shape, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Clock, Config};
use smooth_core::i18n::{percent, plural, tr};
use smooth_core::{files, rect, store, Rect};
use smooth_motion::Motion;
use smooth_platform::carry::{Answer, Ask, Choice, Host, Kind, Side, State, Task, Trouble, Why, HOST};
use smooth_platform::image::Pixels;
use smooth_platform::{fileop, folder, util, wallpaper};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NORMAL, TBPF_PAUSED};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::ContainerVisual;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows_numerics::Vector2;

pub const CLASS: PCWSTR = w!("ClearpaneJob");
/// What is over sooner is not worth a window.
const PATIENCE: Duration = Duration::from_millis(600);
const PAD: f32 = 20.0;
const CORNER: f32 = 22.0;
const BUTTON: f32 = 36.0;
const BIN: &str = "shell:RecycleBinFolder";

pub fn host() {
    let _ = HOST.set(Host { wanted: || Config::load(&config_file()).general.replace_popups, open });
}
fn open(task: Arc<Task>) {
    /// Nobody can answer a window that is not there.
    struct Lost(Arc<Task>);
    impl Drop for Lost {
        fn drop(&mut self) {
            self.0.stop();
        }
    }
    let lost = Lost(task.clone());
    util::thread("popup", move || {
        let since = Instant::now();
        loop {
            let s = task.state();
            if s.over {
                return;
            }
            if s.ask.is_some() || s.kind != Kind::Small && since.elapsed() > PATIENCE {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        if let Err(e) = show(task) {
            eprintln!("{e}");
        }
        drop(lost);
    });
}

thread_local! {
    static WIN: RefCell<Option<Popup>> = const { RefCell::new(None) };
}
fn pump() {
    WIN.with(|w| {
        if let Ok(mut w) = w.try_borrow_mut() {
            if let Some(w) = w.as_mut() {
                w.turn();
            }
        }
    });
}
fn show(task: Arc<Task>) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = CreateDispatcherQueueController(options)?;
        let w = Popup::new(task)?;
        let h = util::hwnd(w.win);
        WIN.set(Some(w));
        SetTimer(Some(h), 1, 50, None);
        while !WIN.with_borrow(|w| w.as_ref().is_none_or(|w| w.over)) {
            pump();
            let mut m = MSG::default();
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                break;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = KillTimer(Some(h), 1);
        let w = WIN.take();
        drop(w);
        win::destroy(util::id(h));
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Minimize,
    Close,
    Fold,
    /// The folder, in a window.
    Folder(String),
    Open(String),
    Pause,
    Stop,
    All,
    Alike,
    Storage,
    Say(Choice),
}
struct Spot {
    r: Rect,
    radius: f32,
    act: Act,
    label: String,
    on: Option<bool>,
}
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Main,
    Plain,
    Bad,
}
/// Which picture, and whether what is in the file will do.
type Pic = (String, bool);

fn manner_file() -> std::path::PathBuf {
    util::data_dir().join("jobs.json")
}

/// How fast it has been, and what that says about the rest.
#[derive(Default)]
struct Pace {
    /// How far, and how fast it was there.
    seen: Vec<(f32, f32)>,
    speed: f64,
    last: Option<(Instant, u64)>,
}
impl Pace {
    /// `now`: bytes or things that are done.
    fn tell(&mut self, t: Instant, now: u64, part: f32) {
        let Some((at, was)) = self.last else {
            self.last = Some((t, now));
            return;
        };
        let dt = (t - at).as_secs_f64();
        // Another pass begins from the front.
        if now < was {
            self.last = Some((t, now));
            return;
        }
        if dt < 0.25 {
            return;
        }
        let v = (now - was) as f64 / dt;
        self.speed = if self.speed == 0.0 { v } else { self.speed * 0.75 + v * 0.25 };
        self.last = Some((t, now));
        if self.seen.last().is_none_or(|s| part > s.0) {
            self.seen.push((part, self.speed as f32));
        }
    }
    /// The heights of the line, evenly spaced up to where it is now.
    fn line(&self) -> Vec<f32> {
        let Some(end) = self.seen.last() else { return vec![] };
        let most = self.seen.iter().map(|s| s.1).fold(1.0, f32::max) * 1.25;
        let n = ((end.0 * 40.0).ceil() as usize).max(2);
        (0..=n)
            .map(|i| {
                let x = end.0 * i as f32 / n as f32;
                let k = self.seen.partition_point(|s| s.0 < x).min(self.seen.len() - 1);
                let (b, a) = (self.seen[k], self.seen[k.saturating_sub(1)]);
                let f = if b.0 > a.0 { ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 1.0 };
                (a.1 + (b.1 - a.1) * f) / most
            })
            .collect()
    }
    fn left(&self, rest: u64) -> Option<u64> {
        (self.speed > 0.0 && self.seen.len() > 3).then(|| (rest as f64 / self.speed).ceil() as u64)
    }
}
/// `8 seconds`, `3 minutes`.
fn lasts(s: u64) -> String {
    match s {
        0..60 => plural(s.max(1), "second", "seconds"),
        60..3600 => plural((s + 30) / 60, "minute", "minutes"),
        _ => plural((s + 1800) / 3600, "hour", "hours"),
    }
}
/// How far it is, of 1.
fn part(s: &State) -> f32 {
    let (a, b) = if s.size.1 > 0 { s.size } else { s.points };
    if b == 0 {
        0.0
    } else {
        (a as f64 / b as f64).clamp(0.0, 1.0) as f32
    }
}

struct Popup {
    task: Arc<Task>,
    state: State,
    win: isize,
    k: f32,
    gfx: Rc<Gfx>,
    cfg: Config,
    cfg_at: Option<SystemTime>,
    wall: Option<Color>,
    h24: bool,
    pal: Palette,
    style: GlassStyle,
    motion: Motion,
    shade: frame::Shade,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    glass: Glass,
    layer: Layer,
    glow: Frame,
    ring: Frame,
    /// In units of the interface.
    size: (f32, f32),
    spots: Vec<Spot>,
    hover: Option<usize>,
    focus: Option<usize>,
    /// The focus is only shown to whoever uses the keyboard.
    keys: bool,
    down: Option<Act>,
    all: bool,
    alike: bool,
    fewer: bool,
    pace: Pace,
    shown: bool,
    /// Since when there is nothing to decide.
    calm: Instant,
    /// The question that is on the screen, by its number.
    asked: u64,
    dirty: bool,
    over: bool,
    pics: RefCell<HashMap<Pic, Option<Rc<Bitmap>>>>,
    names: RefCell<HashMap<String, String>>,
    tx: Sender<(Pic, Option<Pixels>)>,
    rx: Receiver<(Pic, Option<Pixels>)>,
    bar: Option<ITaskbarList3>,
    title: String,
}

/// The colour of the wallpaper, from the last window that needed it.
static WALL: Mutex<Option<(Instant, Option<Color>)>> = Mutex::new(None);
fn wall(cfg: &Config, x: i32, y: i32) -> Option<Color> {
    if !cfg.look.accent.is_empty() {
        return None;
    }
    let mut w = WALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, c)) = w.filter(|w| w.0.elapsed() < Duration::from_secs(60)) {
        return c;
    }
    let c = smooth_core::color::accent(&wallpaper::pixels(&wallpaper::current(x, y), 320, 180).rgba());
    *w = Some((Instant::now(), c));
    c
}

impl Popup {
    fn new(task: Arc<Task>) -> Result<Popup> {
        let cfg = Config::load(&config_file());
        let look = util::system_look();
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        gfx.shared.set_locale(smooth_core::i18n::tag(), smooth_core::i18n::zero());
        let icon = frame::icon_from(&crate::desk::system32("imageres.dll"), frame::FOLDERS);
        frame::register(frame::Who { class: CLASS, least: (0.0, 0.0), app: super::APP_ID, pump }, icon)?;
        frame::MAP.with_borrow_mut(|m| m.fixed = true);
        // In the middle of the window it was started from. The desktop is a child, and lies under every screen.
        let (owner, size) = (util::hwnd(task.owner), (470.0, 358.0));
        let mut o = windows::Win32::Foundation::RECT::default();
        let from = unsafe {
            task.owner != 0 && IsWindowVisible(owner).as_bool() && !IsIconic(owner).as_bool() && GetWindowRect(owner, &mut o).is_ok() && GetWindowLongPtrW(owner, GWL_STYLE) as u32 & WS_CHILD.0 == 0
        };
        let (win, _) = frame::window(smooth_core::APP, size.0, size.1, cfg.general.size / 100.0)?;
        let h = util::hwnd(win);
        let c = frame::client(win);
        let at = if from { ((o.left + o.right) / 2, (o.top + o.bottom) / 2) } else { (c.0 + c.2 / 2, c.1 + c.3 / 2) };
        // Several at once do not hide each other.
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let step = (COUNT.fetch_add(1, SeqCst) % 5) as i32 * 28 * fileop::several() as i32;
        unsafe {
            SetWindowLongPtrW(h, GWL_STYLE, (WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX).0 as isize);
            let _ = SetWindowPos(h, None, at.0 + step, at.1 + step, 10, 10, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        let k = frame::scale_of(win) * cfg.general.size / 100.0;
        let wall = wall(&cfg, at.0, at.1);
        let pal = palette(&cfg, &look, wall);
        let style = style(&gfx, &cfg, &look, &pal, k)?;
        let shade = frame::Shade::new(&gfx)?;
        shade.style(&gfx, k, CORNER * k, strength(&pal))?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let _target = frame::target(&gfx, win, &root)?;
        let (tx, rx) = channel();
        let made = Popup::scene(&gfx, &style, &pal, &root)?;
        let mut p = Popup {
            state: task.state(),
            task,
            win,
            k,
            h24: match cfg.general.clock {
                Clock::Auto => look.h24,
                Clock::H24 => true,
                Clock::H12 => false,
            },
            motion: motion(&cfg, &look),
            cfg,
            cfg_at: changed_at(),
            wall,
            pal,
            style,
            shade,
            _target,
            root,
            glass: made.0,
            layer: made.1,
            glow: made.2,
            ring: made.3,
            gfx,
            size: (0.0, 0.0),
            spots: vec![],
            hover: None,
            focus: None,
            keys: false,
            down: None,
            all: false,
            alike: false,
            fewer: store::load(&manner_file()),
            pace: Pace::default(),
            shown: false,
            calm: Instant::now() - PATIENCE,
            asked: 0,
            dirty: true,
            over: false,
            pics: Default::default(),
            names: Default::default(),
            tx,
            rx,
            bar: unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_ALL) }.ok(),
            title: String::new(),
        };
        p.settle();
        p.fit(at)?;
        Ok(p)
    }
    fn scene(gfx: &Rc<Gfx>, style: &GlassStyle, pal: &Palette, root: &ContainerVisual) -> Result<(Glass, Layer, Frame, Frame)> {
        // Big enough for every one of them, so that only the glass changes its shape.
        let all = (3000.0, 3000.0);
        let glass = Glass::new(gfx, all)?;
        glass.style(style, pal)?;
        // Its shadow is the other window's business.
        glass.flat()?;
        glass.show()?;
        let (layer, glow, ring) = (gfx.layer()?, Frame::new(gfx, all, 0.0, pal.glow)?, Frame::new(gfx, all, 2.0, pal.accent)?);
        let kids = glass.content.Children()?;
        kids.InsertAtTop(&layer.visual)?;
        kids.InsertAtTop(&glow.visual)?;
        kids.InsertAtTop(&ring.visual)?;
        root.Children()?.RemoveAll()?;
        root.Children()?.InsertAtTop(&glass.root)?;
        Ok((glass, layer, glow, ring))
    }
    /// Take over what the job says.
    fn settle(&mut self) {
        let s = self.task.state();
        if s.asked != self.asked && s.ask.is_some() {
            self.asked = s.asked;
            (self.all, self.alike, self.keys) = (false, false, false);
            self.focus = None;
        }
        self.state = s;
    }
    fn height(&self) -> f32 {
        match &self.state.ask {
            None if self.fewer => 166.0,
            None => 358.0,
            Some(Ask::Taken { left, alike, new, old, .. }) => {
                let pictures = if new.folder && old.folder { 0.0 } else { 128.0 };
                let checks = (*left > 1) as usize + (*alike > 0 && *left > 1) as usize;
                // Heading, both of them, what goes for all, and the buttons.
                78.0 + 56.0 + pictures + if pictures > 0.0 { 14.0 } else { 0.0 } + 16.0 + checks as f32 * 30.0 + BUTTON + PAD
            }
            Some(Ask::Trouble { left, .. }) if *left > 1 => 178.0,
            Some(_) => 150.0,
        }
    }
    /// The window takes the size of what is in it, around the same middle.
    fn fit(&mut self, middle: (i32, i32)) -> Result<()> {
        let size = (if self.state.ask.is_some() { 480.0 } else { 470.0 }, self.height());
        self.size = size;
        let (w, h) = ((size.0 * self.k).round() as i32, (size.1 * self.k).round() as i32);
        let (l, t, r, b) = frame::work_area(middle.0, middle.1);
        let (x, y) = ((middle.0 - w / 2).min(r - w - 8).max(l + 8), (middle.1 - h / 2).min(b - h - 8).max(t + 8));
        self.glass.move_to(Shape { rect: rect(0.0, 0.0, w as f32, h as f32), radius: CORNER * self.k }, None)?;
        frame::MAP.with_borrow_mut(|m| {
            m.scale = self.k;
            m.top = size.1;
        });
        unsafe {
            let _ = SetWindowPos(util::hwnd(self.win), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.dirty = true;
        Ok(())
    }
    fn middle(&self) -> (i32, i32) {
        let c = frame::client(self.win);
        (c.0 + c.2 / 2, c.1 + c.3 / 2)
    }

    fn turn(&mut self) {
        while let Some(m) = frame::next() {
            match m {
                More::Close => self.act(Act::Close),
                More::Scale => self.restyle(),
                _ => {}
            }
        }
        while let Some(e) = win::next() {
            self.event(e);
        }
        while let Ok((k, p)) = self.rx.try_recv() {
            self.pics.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
            self.dirty = true;
        }
        let before = (self.state.ask.is_some(), self.asked);
        self.settle();
        let s = self.state.clone();
        if s.over {
            win::visible(self.win, false);
            self.over = true;
            return;
        }
        let now = Instant::now();
        let asks = s.ask.is_some();
        if asks != before.0 || self.asked != before.1 {
            if !asks {
                // Most of the time that was all, and it is over at once.
                self.calm = now;
                self.shown = false;
                win::visible(self.win, false);
            }
            self.hover = None;
            let _ = self.fit(self.middle());
        }
        if !asks && !s.paused {
            let at = if s.size.1 > 0 { s.size.0 } else { s.items.0 };
            self.pace.tell(now, at, part(&s));
        } else {
            self.pace.last = None;
        }
        self.dirty |= !asks && self.shown;
        let shows = asks || self.state.kind != Kind::Small && self.calm.elapsed() >= PATIENCE;
        if self.dirty && (shows || self.shown) && self.paint().is_err() && self.gfx.recover() {
            self.restyle();
            let _ = self.paint();
        }
        if shows && !self.shown {
            self.shown = true;
            self.appear(asks);
        }
        self.tell_bar();
        if self.cfg_at != changed_at() {
            self.cfg = Config::load(&config_file());
            self.cfg_at = changed_at();
            self.restyle();
        }
    }
    fn appear(&mut self, asks: bool) {
        // While something is being tried out, the keyboard stays where it is.
        let quiet = std::env::var_os("SMOOTH_TEST").is_some() || !asks;
        unsafe {
            let h = util::hwnd(self.win);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            // On top of the others without taking the keyboard, which Windows grants to nobody who only asks to be at the top.
            if std::env::var_os("SMOOTH_TEST").is_none() {
                for how in [HWND_TOPMOST, HWND_NOTOPMOST] {
                    let _ = SetWindowPos(h, Some(how), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        frame::follow(util::hwnd(self.win));
        let _ = self.glass.pop_in((self.size.0 * self.k / 2.0, self.size.1 * self.k / 2.0), self.motion.popover());
        if !quiet {
            util::foreground(util::hwnd(self.win));
        }
    }
    /// What the taskbar shows of it, and the name of the window.
    fn tell_bar(&mut self) {
        if !self.shown {
            return;
        }
        let (h, s) = (util::hwnd(self.win), &self.state);
        let at = (part(s) * 100.0) as u64;
        let title = match &s.ask {
            Some(_) => self.words().0,
            None => format!("{} - {}", percent(at), self.heading()),
        };
        if title == self.title {
            return;
        }
        unsafe {
            let _ = SetWindowTextW(h, &HSTRING::from(title.as_str()));
            if let Some(b) = &self.bar {
                let how = match () {
                    _ if s.ask.is_some() => TBPF_ERROR,
                    _ if s.paused => TBPF_PAUSED,
                    _ if s.size.1 == 0 && s.points.1 == 0 => TBPF_INDETERMINATE,
                    _ => TBPF_NORMAL,
                };
                let _ = b.SetProgressState(h, how);
                if how != TBPF_INDETERMINATE {
                    let _ = b.SetProgressValue(h, if s.ask.is_some() { at.max(4) } else { at }, 100);
                }
            }
        }
        self.title = title;
    }
    fn restyle(&mut self) {
        let look = util::system_look();
        self.pal = palette(&self.cfg, &look, self.wall);
        self.motion = motion(&self.cfg, &look);
        self.k = frame::scale_of(self.win) * self.cfg.general.size / 100.0;
        self.gfx.shared.set_family(&self.cfg.look.font);
        let made = (|| -> Result<()> {
            self.style = style(&self.gfx, &self.cfg, &look, &self.pal, self.k)?;
            self.shade.style(&self.gfx, self.k, CORNER * self.k, strength(&self.pal))?;
            (self.glass, self.layer, self.glow, self.ring) = Popup::scene(&self.gfx, &self.style, &self.pal, &self.root)?;
            self.hover = None;
            self.fit(self.middle())
        })();
        if made.is_err() {
            self.task.stop();
        }
    }

    // ---- What comes in

    fn under(&self, x: i32, y: i32) -> Option<usize> {
        let c = frame::client(self.win);
        let (x, y) = ((x - c.0) as f32 / self.k, (y - c.1) as f32 / self.k);
        self.spots.iter().position(|s| s.r.contains(x, y))
    }
    fn event(&mut self, e: Ev) {
        match e {
            Ev::Move(_, x, y) => self.point(self.under(x, y)),
            Ev::Leave(_) => self.point(None),
            Ev::Press(_, Button::Left, x, y) => {
                self.keys = false;
                self.down = self.under(x, y).map(|i| self.spots[i].act.clone());
                self.dirty = true;
            }
            Ev::Release(_, Button::Left, x, y) => {
                let on = self.under(x, y).map(|i| self.spots[i].act.clone());
                if let Some(a) = self.down.take().filter(|a| Some(a) == on.as_ref()) {
                    self.act(a);
                }
            }
            Ev::Lost => self.down = None,
            Ev::Key(k) => self.key(VIRTUAL_KEY(k)),
            Ev::Settings(_) => self.restyle(),
            Ev::Ask(_, id, crate::uia::Ask::Press) => {
                if let Some(a) = id.checked_sub(10).and_then(|i| self.spots.get(i)).map(|s| s.act.clone()) {
                    self.act(a);
                }
            }
            _ => {}
        }
    }
    fn point(&mut self, at: Option<usize>) {
        if at == self.hover {
            return;
        }
        self.hover = at;
        let _ = match at.and_then(|i| self.spots.get(i)) {
            Some(s) => self.glow.go(s.r.scale(self.k), s.radius * self.k, self.motion.follow(), self.motion.content_in()),
            None => self.glow.hide(self.motion.content_out()),
        };
    }
    /// The one that Enter stands for.
    fn main(&self) -> Option<usize> {
        let n = |f: &dyn Fn(&Act) -> bool| self.spots.iter().rposition(|s| f(&s.act));
        n(&|a| matches!(a, Act::Say(Choice::Replace | Choice::Yes))).or_else(|| n(&|a| *a == Act::Say(Choice::Both))).or_else(|| n(&|a| *a == Act::Pause))
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        let n = self.spots.len();
        let from = self.focus.or(self.main());
        match k {
            VK_ESCAPE => self.act(Act::Close),
            VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if n > 0 => {
                let back = matches!(k, VK_LEFT | VK_UP) || k == VK_TAB && win::held(VK_SHIFT);
                self.focus = Some(match from {
                    Some(i) if self.keys => (i + if back { n - 1 } else { 1 }) % n,
                    Some(i) => i,
                    None => 0,
                });
                self.keys = true;
                self.dirty = true;
            }
            VK_RETURN | VK_SPACE => {
                if let Some(a) = from.and_then(|i| self.spots.get(i)).map(|s| s.act.clone()) {
                    self.act(a);
                }
            }
            _ => {}
        }
    }
    fn act(&mut self, a: Act) {
        self.dirty = true;
        match a {
            Act::Minimize => unsafe {
                let _ = ShowWindow(util::hwnd(self.win), SW_MINIMIZE);
            },
            Act::Close if self.state.ask.is_some() => self.act(Act::Say(Choice::Cancel)),
            Act::Close | Act::Stop => self.task.stop(),
            Act::Fold => {
                self.fewer ^= true;
                let _ = store::save(&manner_file(), &self.fewer);
                let m = self.middle();
                let _ = self.fit(m);
            }
            Act::Folder(p) => super::new_window(&p),
            Act::Open(p) => {
                let win = self.win;
                fileop::alone(move || {
                    let _ = fileop::open(&p, win);
                });
            }
            Act::Pause => self.task.pause(!self.state.paused),
            Act::All => self.all ^= true,
            Act::Alike => self.alike ^= true,
            Act::Storage => {
                crate::desk::open(crate::desk::Room::Prefs(crate::desk::Topic::Storage));
            }
            Act::Say(what) => self.task.answer(Answer { what, all: self.all, alike: self.alike }),
        }
        unsafe {
            let _ = PostMessageW(Some(util::hwnd(self.win)), win::WAKE, WPARAM(0), LPARAM(0));
        }
    }

    // ---- What is shown

    /// Fetched on the side the first time it is wanted.
    fn pic(&self, path: &str, inside: bool, px: f32, then: impl FnOnce(&Bitmap)) -> bool {
        let key = (path.to_string(), inside);
        let mut all = self.pics.borrow_mut();
        if let Some(p) = all.get(&key) {
            if let Some(b) = p {
                then(b);
            }
            return p.is_some();
        }
        all.insert(key.clone(), None);
        let (tx, px, win) = (self.tx.clone(), (px * self.k) as i32, self.win);
        fileop::alone(move || {
            let p = if inside { folder::thumbnail(&key.0, px) } else { folder::icon(&key.0, px) };
            let _ = tx.send((key, p));
            unsafe {
                let _ = PostMessageW(Some(util::hwnd(win)), win::WAKE, WPARAM(0), LPARAM(0));
            }
        });
        false
    }
    /// What Windows calls a place.
    fn name(&self, path: &str) -> String {
        self.names.borrow_mut().entry(path.into()).or_insert_with(|| folder::called(path).unwrap_or_else(|| files::last(path).into())).clone()
    }
    fn heading(&self) -> String {
        let s = &self.state;
        let what = plural(s.items.1.max(s.count).max(1), "item", "items");
        let t = match s.kind {
            Kind::Move => tr("Moving {}"),
            Kind::Delete | Kind::Destroy => tr("Deleting {}"),
            Kind::Restore => tr("Restoring {}"),
            Kind::Unzip => tr("Unpacking {}"),
            Kind::Copy | Kind::Small => tr("Copying {}"),
        };
        t.replace("{}", &what)
    }
    /// What a question says: heading, and a line below it.
    fn words(&self) -> (String, String) {
        let last = |p: &str| files::last(p).to_string();
        let some = |first: &str, n: usize| if n == 1 { last(first) } else { plural(n as u64, "item", "items") };
        match &self.state.ask {
            Some(Ask::Taken { new, old, .. }) => {
                let t = if old.folder { tr("There is already a folder called this") } else { tr("There is already a file called this") };
                let _ = new;
                (t.into(), last(&old.path))
            }
            Some(Ask::Gone { first, count, size, why }) => {
                let what = match size {
                    Some(n) if *n > 0 => format!("{}, {}.", some(first, *count), bytes(*n)),
                    _ => format!("{}.", some(first, *count)),
                };
                let end = if *count == 1 { tr("It cannot be restored.") } else { tr("They cannot be restored.") };
                match why {
                    Why::All => (tr("Empty the Recycle Bin?").into(), format!("{what} {end}")),
                    Why::Wanted => (tr("Delete for good?").into(), format!("{what} {end}")),
                    Why::NoBin => (tr("Delete for good?").into(), format!("{what} {}", tr("There is no Recycle Bin for this drive."))),
                    Why::TooBig => (tr("Delete for good?").into(), format!("{what} {}", tr("Too big for the Recycle Bin."))),
                }
            }
            Some(Ask::ToBin { first, count }) => (tr("Move to the Recycle Bin?").into(), some(first, *count)),
            Some(Ask::Ending { name, .. }) => (tr("Change the ending of the name?").into(), format!("{name}. {}", tr("The file may no longer open."))),
            Some(Ask::Full { drive, need, .. }) => (tr("Not enough space on {}").replace("{}", &self.name(drive)), tr("{} more is needed.").replace("{}", &bytes((*need).max(1024)))),
            Some(Ask::Trouble { path, what, .. }) => {
                let n = if path.len() <= 3 { self.name(path) } else { last(path) };
                let with = |t: &str| t.replace("{}", &n);
                match what {
                    Trouble::Open(Some(app)) => (with(tr("{} is open")), tr("Close it in {}, then try again.").replace("{}", app)),
                    Trouble::Open(None) => (with(tr("{} is open")), tr("Close it, then try again.").into()),
                    Trouble::Admin => (tr("Only an administrator may do this").into(), n),
                    Trouble::Denied => (tr("You are not allowed to do this").into(), n),
                    Trouble::Long => (tr("The name is too long").into(), n),
                    Trouble::Big => (tr("Too big for this drive").into(), n),
                    Trouble::Gone => (with(tr("{} is no longer there")), tr("It may have been moved or renamed.").into()),
                    Trouble::Inside => (tr("A folder cannot go into itself").into(), n),
                    Trouble::Same => (tr("It is already there").into(), n),
                    Trouble::Away => (tr("The drive can no longer be reached").into(), tr("Connect it, then try again.").into()),
                    Trouble::Protected => (tr("The drive is write-protected").into(), n),
                    Trouble::Bare(false) => (tr("Go on without its extra details?").into(), n),
                    Trouble::Bare(true) => (tr("Go on without encryption?").into(), n),
                    Trouble::Other(why) => (tr("Something went wrong").into(), if why.is_empty() { n } else { why.trim().into() }),
                }
            }
            None => (self.heading(), String::new()),
        }
    }
    fn paint(&mut self) -> Result<()> {
        self.dirty = false;
        let spots = RefCell::new(vec![]);
        self.layer.paint(self.size.0, self.size.1, self.k, |p| {
            let d = Draw { w: self, p, spots: &spots };
            match &self.state.ask {
                None => d.progress(),
                Some(Ask::Taken { new, old, left, alike, rename }) => d.taken(new, old, *left, *alike, *rename),
                Some(q) => d.question(q),
            }
        })?;
        self.spots = spots.into_inner();
        frame::MAP.with_borrow_mut(|m| m.solid = self.spots.iter().map(|s| s.r.scale(self.k)).collect());
        let focus = self.focus.or(self.main()).filter(|_| self.keys).and_then(|i| self.spots.get(i));
        match focus {
            Some(s) => self.ring.go(s.r.scale(self.k).inset(-2.0 * self.k, -2.0 * self.k), (s.radius + 2.0) * self.k, self.motion.follow(), self.motion.content_in())?,
            None => self.ring.hide(self.motion.content_out())?,
        }
        if self.hover.is_some_and(|h| h >= self.spots.len()) {
            self.point(None);
        }
        self.publish();
        Ok(())
    }
    fn publish(&self) {
        if !crate::uia::listening() {
            return;
        }
        let c = frame::client(self.win);
        let mut out = Snap { origin: (c.0, c.1), ..Default::default() };
        let (title, sub) = self.words();
        out.nodes.push(Node { id: 1, name: format!("{title} {sub}"), r: rect(0.0, 0.0, c.2 as f32, c.3 as f32), ..Default::default() });
        for (i, s) in self.spots.iter().enumerate() {
            let role = s.on.map_or(Role::Button, Role::Toggle);
            out.nodes.push(Node { id: 10 + i, parent: 1, name: s.label.clone(), role: Some(role), r: s.r.scale(self.k), ..Default::default() });
        }
        out.focus = self.focus.or(self.main()).map_or(0, |i| 10 + i);
        crate::uia::show(self.win, out);
    }
}

struct Draw<'a, 'p> {
    w: &'a Popup,
    p: &'a Painter<'p>,
    spots: &'a RefCell<Vec<Spot>>,
}
impl Draw<'_, '_> {
    fn text(&self, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
        self.p.text(s, r, Ui::style(size, weight, col, Align::Left));
    }
    fn right(&self, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
        self.p.text(s, r, Ui::style(size, weight, col, Align::Right));
    }
    fn spot(&self, r: Rect, radius: f32, act: Act, label: &str) {
        self.spots.borrow_mut().push(Spot { r, radius, act, label: label.into(), on: None });
    }
    fn button(&self, r: Rect, icon: Option<char>, label: &str, look: Look, act: Act) {
        let c = &self.w.pal;
        let (bg, fg) = match look {
            Look::Main => (c.accent, c.on_accent),
            Look::Plain => (c.track, c.text),
            Look::Bad => (c.bad, smooth_core::color::rgb(0x101014)),
        };
        let q = if self.w.down.as_ref() == Some(&act) { r.inset(1.5, 1.0) } else { r };
        self.p.fill(q, 12.0, bg);
        let w = self.p.measure(label, 13.0, 600).ceil();
        let whole = w + if icon.is_some() { 22.0 } else { 0.0 };
        let mut x = r.cx() - whole / 2.0;
        if let Some(g) = icon {
            self.p.icon(g, rect(x, r.y, 16.0, r.h), 14.0, fg);
            x += 22.0;
        }
        self.text(label, rect(x, r.y, w + 1.0, r.h), 13.0, 600, fg);
        self.spot(r, 12.0, act, label);
    }
    /// From the right edge, in the order they stand in.
    fn row(&self, y: f32, v: &[(Option<char>, &str, Look, Act)]) -> f32 {
        let mut x = self.w.size.0 - PAD;
        let mut at = vec![];
        for b in v.iter().rev() {
            let w = (self.p.measure(b.1, 13.0, 600).ceil() + if b.0.is_some() { 54.0 } else { 32.0 }).max(70.0);
            x -= w;
            at.push(rect(x, y, w, BUTTON));
            x -= 10.0;
        }
        for (b, r) in v.iter().zip(at.iter().rev()) {
            self.button(*r, b.0, b.1, b.2, b.3.clone());
        }
        x
    }
    fn corner(&self, n: f32, icon: char, label: &str, act: Act) {
        let r = rect(self.w.size.0 - 41.0 - n * 33.0, 16.0, 30.0, 30.0);
        self.p.icon(icon, r, if act == Act::Fold { 12.0 } else { 13.0 }, self.w.pal.text);
        self.spot(r, 9.0, act, label);
    }
    fn check(&self, y: f32, on: bool, label: &str, act: Act) {
        let c = &self.w.pal;
        let b = rect(PAD, y, 20.0, 20.0);
        if on {
            self.p.fill(b, 6.0, c.accent);
            self.p.icon(g::CHECK, b, 12.0, c.on_accent);
        } else {
            self.p.stroke(b.inset(0.75, 0.75), 6.0, 1.5, c.dim);
        }
        let w = self.p.measure(label, 13.0, 400).ceil();
        self.text(label, rect(PAD + 30.0, y, w + 2.0, 20.0), 13.0, 400, c.text);
        self.spots.borrow_mut().push(Spot { r: rect(PAD - 5.0, y - 4.0, w + 42.0, 28.0), radius: 9.0, act, label: label.into(), on: Some(on) });
    }

    fn progress(&self) {
        let (w, c, p) = (self.w, &self.w.pal, self.p);
        let s = &w.state;
        let (right, wide) = (w.size.0 - PAD, w.size.0 - 2.0 * PAD);
        self.text(&w.heading(), rect(PAD, 18.0, wide - 100.0, 28.0), 18.0, 600, c.text);
        self.corner(2.0, if w.fewer { g::DOWN } else { g::UP }, if w.fewer { tr("More details") } else { tr("Fewer details") }, Act::Fold);
        self.corner(1.0, glyph::MINIMIZE, tr("Minimize"), Act::Minimize);
        self.corner(0.0, glyph::CLOSE, tr("Cancel"), Act::Close);
        let done = part(s);
        let mut y = 58.0;
        if !w.fewer {
            let to = if s.to.is_empty() {
                if s.kind == Kind::Delete {
                    BIN
                } else {
                    ""
                }
            } else {
                &s.to
            };
            let tile = if to.is_empty() { wide } else { (wide - 50.0) / 2.0 };
            self.place(rect(PAD, y, tile, 54.0), &s.from);
            if !to.is_empty() {
                p.icon(glyph::FORWARD, rect(PAD + tile, y, 50.0, 54.0), 18.0, c.accent);
                self.place(rect(right - tile, y, tile, 54.0), to);
            }
            y += 70.0;
            let a = rect(PAD, y, wide, 96.0);
            p.fill(a, 14.0, c.card);
            let v = w.pace.line();
            if v.len() > 1 {
                let end = w.pace.seen.last().map_or(0.0, |s| s.0);
                let q = rect(a.x + 2.0, a.y + 8.0, (a.w - 4.0) * end, a.h - 9.0);
                p.chart(q, &v, 2.2, c.accent, true);
                p.circle(q.right().clamp(a.x + 7.0, a.right() - 7.0), q.bottom() - v[v.len() - 1].clamp(0.0, 1.0) * q.h, 5.0, c.text);
            }
            y += 112.0;
        }
        let ready = s.size.1 > 0 || s.points.1 > 0;
        let big = percent((done * 100.0) as u32);
        let mut x = PAD;
        if ready {
            self.text(&big, rect(PAD, y, 110.0, 32.0), 26.0, 700, c.text);
            x += p.measure(&big, 26.0, 700) + 10.0;
        }
        let sized = s.size.1 > 0;
        let rest = if sized { s.size.1.saturating_sub(s.size.0) } else { s.items.1.saturating_sub(s.items.0) };
        let left = match w.pace.left(rest) {
            _ if s.stopped => tr("Cancelling…").to_string(),
            _ if s.paused => tr("Paused").into(),
            Some(n) if ready => tr("{} left").replace("{}", &lasts(n)),
            _ => tr("Getting ready…").into(),
        };
        self.text(&left, rect(x, y + 4.0, 230.0, 28.0), 13.0, 400, c.dim);
        if w.pace.speed >= 1.0 && !s.paused {
            let v = w.pace.speed as u64;
            let v = if sized { bytes(v) } else { plural(v, "item", "items") };
            self.right(&format!("{v}/s"), rect(right - 160.0, y, 160.0, 28.0), 13.0, 600, c.text);
        }
        y += 38.0;
        p.fill(rect(PAD, y, wide, 8.0), 4.0, c.track);
        p.fill(rect(PAD, y, (wide * done).max(if ready { 8.0 } else { 0.0 }), 8.0), 4.0, if s.paused { c.warn } else { c.accent });
        y += 24.0;
        let hold = if s.paused { (Some(g::PLAY), tr("Resume")) } else { (Some(g::PAUSE), tr("Pause")) };
        let x = self.row(y, &[(hold.0, hold.1, Look::Plain, Act::Pause), (None, tr("Cancel"), Look::Plain, Act::Stop)]);
        self.text(&s.file, rect(PAD, y - 1.0, x - PAD, 19.0), 13.0, 400, c.text);
        let mut of = if sized { tr("{} of {}").replacen("{}", &bytes(s.size.0), 1).replacen("{}", &bytes(s.size.1), 1) } else { String::new() };
        let n = s.items.1.saturating_sub(s.items.0);
        if s.items.1 > 1 && n > 0 {
            of += if of.is_empty() { "" } else { "  " };
            of += &tr("{} left").replace("{}", &plural(n, "item", "items"));
        }
        self.text(&of, rect(PAD, y + 18.0, x - PAD, 18.0), 12.0, 400, c.dim);
    }
    fn place(&self, r: Rect, path: &str) {
        let (w, c) = (self.w, &self.w.pal);
        self.p.fill(r, 14.0, c.card);
        w.pic(path, false, 30.0, |b| self.p.image_fit(b, rect(r.x + 12.0, r.cy() - 15.0, 30.0, 30.0), 1.0));
        let t = rect(r.x + 52.0, r.y, r.w - 60.0, r.h);
        let root = path.get(..3).filter(|d| d.ends_with(":\\"));
        let drive = root.map(|d| w.name(d)).filter(|_| path.len() > 3);
        match drive {
            Some(d) => {
                self.text(&w.name(path), rect(t.x, t.y + 9.0, t.w, 19.0), 13.0, 600, c.text);
                self.text(&d, rect(t.x, t.y + 27.0, t.w, 18.0), 12.0, 400, c.dim);
            }
            None => self.text(&w.name(path), t, 13.0, 600, c.text),
        }
        if path != BIN && !path.is_empty() {
            self.spot(r, 14.0, Act::Folder(path.into()), &w.name(path));
        }
    }

    fn taken(&self, new: &Side, old: &Side, left: usize, alike: usize, rename: bool) {
        let (w, c, p) = (self.w, &self.w.pal, self.p);
        let wide = w.size.0 - 2.0 * PAD;
        let (title, sub) = w.words();
        self.text(&title, rect(PAD, 18.0, wide, 26.0), 18.0, 600, c.text);
        self.text(&sub, rect(PAD, 45.0, wide, 18.0), 13.0, 400, c.dim);
        let both = new.folder && old.folder;
        let (tw, th) = ((wide - 12.0) / 2.0, if both { 56.0 } else { 198.0 });
        let mut y = 78.0;
        let newer = |a: &Side, b: &Side| !both && a.modified > b.modified + 2 && b.modified != 0;
        for (n, (s, o, name)) in [(new, old, tr("New one")), (old, new, tr("One that is there"))].into_iter().enumerate() {
            let r = rect(PAD + n as f32 * (tw + 12.0), y, tw, th);
            p.fill(r, 16.0, c.card);
            if n == 0 {
                p.stroke(r.inset(1.0, 1.0), 15.0, 2.0, c.accent);
            }
            let mut a = r.inset(10.0, 10.0);
            if !both {
                let pic = a.cut_top(118.0);
                let seen = w.pic(&s.path, true, 220.0, |b| p.image(b, pic, 10.0, 1.0));
                if !seen {
                    w.pic(&s.path, false, 64.0, |b| p.image_fit(b, rect(pic.cx() - 32.0, pic.cy() - 32.0, 64.0, 64.0), 1.0));
                }
                a.cut_top(9.0);
            }
            let line = a.cut_top(18.0);
            self.text(name, line, 13.0, 600, c.text);
            if newer(s, o) {
                self.right(tr("Newer"), line, 12.0, 400, c.accent);
            }
            self.text(&w.when(s.modified), a.cut_top(17.0), 12.0, 400, c.dim);
            if !s.folder {
                // As in the list: nothing that has something in it is 0 KB.
                self.text(&bytes(if s.size == 0 { 0 } else { s.size.max(1024) }), a.cut_top(17.0), 12.0, 400, c.dim);
            }
            let act = if s.folder { Act::Folder(s.path.clone()) } else { Act::Open(s.path.clone()) };
            self.spot(r, 16.0, act, &format!("{name}, {}, {}", w.when(s.modified), bytes(s.size)));
        }
        y += th + 16.0;
        if left > 1 {
            self.check(y, w.all, &tr("Do this for all {}").replace("{}", &left.to_string()), Act::All);
            y += 30.0;
            if alike > 0 {
                self.check(y, w.alike, &tr("Skip the ones that are the same ({})").replace("{}", &alike.to_string()), Act::Alike);
                y += 30.0;
            }
        }
        let odd = new.folder != old.folder;
        let mut v = vec![];
        if both {
            v.push((tr("Merge"), Look::Main, Choice::Replace));
        } else if !rename && !odd {
            v.push((tr("Replace"), Look::Main, Choice::Replace));
        }
        v.push((tr("Keep both"), if v.is_empty() { Look::Main } else { Look::Plain }, Choice::Both));
        v.push(if rename { (tr("Cancel"), Look::Plain, Choice::Cancel) } else { (tr("Skip"), Look::Plain, Choice::Skip) });
        let each = (wide - 10.0 * (v.len() - 1) as f32) / v.len() as f32;
        for (i, (label, look, what)) in v.into_iter().enumerate() {
            self.button(rect(PAD + i as f32 * (each + 10.0), y, each, BUTTON), None, label, look, Act::Say(what));
        }
        self.corner(0.0, glyph::CLOSE, tr("Cancel"), Act::Close);
    }

    fn question(&self, q: &Ask) {
        let (w, c, p) = (self.w, &self.w.pal, self.p);
        let (title, sub) = w.words();
        let (path, wide) = match q {
            Ask::Gone { why: Why::All, .. } => (BIN.to_string(), false),
            Ask::Gone { first, .. } | Ask::ToBin { first, .. } => (first.clone(), true),
            Ask::Trouble { path, .. } => (path.clone(), false),
            Ask::Full { drive, .. } => (drive.clone(), false),
            Ask::Ending { path, .. } => (path.clone(), false),
            Ask::Taken { .. } => return,
        };
        let r = rect(PAD, PAD, if wide { 74.0 } else { 44.0 }, if wide { 58.0 } else { 44.0 });
        let seen = wide && w.pic(&path, true, 110.0, |b| p.image(b, r, 10.0, 1.0));
        let mut x = r.right() + 14.0;
        if !seen {
            let i = rect(PAD, PAD, 44.0, 44.0);
            w.pic(&path, false, 44.0, |b| p.image_fit(b, i, 1.0));
            x = i.right() + 16.0;
        }
        let room = w.size.0 - x - PAD;
        self.text(&title, rect(x, 20.0, room, 26.0), 18.0, 600, c.text);
        // Some of what Windows says is long.
        let lines = Ui::style(13.0, 400, c.dim, Align::Left);
        if p.measure(&sub, 13.0, 400) > room {
            p.text(&sub, rect(x, 46.0, room, 38.0), TextStyle { wrap: true, ..lines });
        } else {
            p.text(&sub, rect(x, 47.0, room, 18.0), lines);
        }
        let y = w.size.1 - PAD - BUTTON;
        let cancel = (None, tr("Cancel"), Look::Plain, Act::Say(Choice::Cancel));
        match q {
            Ask::Gone { .. } => {
                self.row(y, &[cancel, (Some(g::DELETE), tr("Delete"), Look::Bad, Act::Say(Choice::Yes))]);
            }
            Ask::ToBin { .. } => {
                self.row(y, &[cancel, (Some(g::DELETE), tr("Delete"), Look::Main, Act::Say(Choice::Yes))]);
            }
            Ask::Ending { .. } => {
                self.row(y, &[cancel, (None, tr("Change"), Look::Main, Act::Say(Choice::Yes))]);
            }
            Ask::Full { .. } => {
                self.row(y, &[(None, tr("Free up space"), Look::Plain, Act::Storage), cancel, (None, tr("Try again"), Look::Main, Act::Say(Choice::Yes))]);
            }
            Ask::Trouble { what, left, .. } => {
                if *left > 1 {
                    self.check(y - 32.0, w.all, &tr("Do this for all {}").replace("{}", &left.to_string()), Act::All);
                }
                let skip = (None, tr("Skip"), Look::Plain, Act::Say(Choice::Skip));
                match what {
                    Trouble::Admin => self.row(y, &[cancel, skip, (Some(g::SHIELD), tr("Continue"), Look::Main, Act::Say(Choice::Yes))]),
                    Trouble::Bare(_) => self.row(y, &[cancel, skip, (None, tr("Continue"), Look::Main, Act::Say(Choice::Yes))]),
                    // Once more would be the same.
                    Trouble::Inside | Trouble::Same => self.row(y, &[cancel, skip]),
                    _ => self.row(y, &[cancel, skip, (None, tr("Try again"), Look::Main, Act::Say(Choice::Yes))]),
                };
            }
            Ask::Taken { .. } => {}
        }
    }
}
impl Popup {
    fn when(&self, t: i64) -> String {
        if t <= 0 {
            return String::new();
        }
        let (d, today) = (smooth_core::date::Date::of(t), smooth_core::date::Date::of(util::local_now()));
        let day = match today.days() - d.days() {
            0 => tr("Today").to_string(),
            1 => tr("Yesterday").into(),
            _ => folder::short_date(d),
        };
        format!("{day}, {}", smooth_core::date::clock(smooth_core::date::minutes(t), self.h24))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_line_grows_along() {
        let (mut p, t) = (Pace::default(), Instant::now());
        for i in 0..=8u32 {
            p.tell(t + Duration::from_millis(300) * i, i as u64 * 300, i as f32 / 10.0);
        }
        assert!((p.speed - 1000.0).abs() < 1.0 && p.left(2000) == Some(2));
        let v = p.line();
        assert!(v.len() > 20 && v.iter().all(|x| (x - 0.8).abs() < 0.01), "{v:?}");
        // The next pass begins from the front, and is not taken for a jump.
        p.tell(t + Duration::from_secs(4), 10, 0.8);
        assert!((p.speed - 1000.0).abs() < 1.0);
    }
    /// To look at one of them: `SMOOTH_JOB="copy|a;b|to"`, and the same with `move`, `delete`, `forever`, `rename`, `restore`.
    #[test]
    #[ignore]
    fn shows_a_real_job() {
        let Ok(what) = std::env::var("SMOOTH_JOB") else { return };
        let v: Vec<&str> = what.split('|').collect();
        let (from, to) = (v[1].split(';').map(String::from).collect::<Vec<_>>(), v.get(2).unwrap_or(&"").to_string());
        let job = match v[0] {
            "copy" => fileop::Job::Copy(from, to),
            "move" => fileop::Job::Move(from, to),
            "delete" => fileop::Job::Delete(from, false),
            "forever" => fileop::Job::Delete(from, true),
            "rename" => fileop::Job::Rename(from[0].clone(), to),
            "unzip" => fileop::Job::Unzip(from[0].clone(), to),
            _ => fileop::Job::Restore(from),
        };
        host();
        let (tx, rx) = channel();
        fileop::start(job, 0, move |d| {
            let _ = tx.send(d);
        });
        println!("{:?}", rx.recv());
        std::thread::sleep(Duration::from_millis(300));
    }
    #[test]
    fn how_far_it_is() {
        let s = |size, points| part(&State { size, points, ..Default::default() });
        assert_eq!((s((50, 100), (1, 9)), s((0, 0), (1, 4)), s((0, 0), (0, 0)), s((9, 3), (0, 0))), (0.5, 0.25, 0.0, 1.0));
    }
}
