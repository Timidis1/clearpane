//! The file manager: a program of its own, one for every window. It waits, hears what happened, and shows what that changed.
mod dnd;
pub(crate) mod frame;
mod menu;
pub(crate) mod view;
mod work;

use crate::ui::g;
use crate::uia::Ask;
use crate::win::{self, Button, Ev, Ime};
use frame::More;
use menu::{Item, Menu};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Clock, Config, Glass as GlassKind, MotionSpeed, MotionStyle, Theme};
use smooth_core::edit::{Move, TextBox};
use smooth_core::files::{self, By, Chosen, Entry, Manner, Place, Sheet, Trail, Undo};
use smooth_core::i18n::tr;
use smooth_core::{rect, store, Rect};
use smooth_motion::{Animated, Motion, Speed, Style};
use smooth_platform::extras::{self, Extras, Of};
use smooth_platform::fileop::{self, Done, Job};
use smooth_platform::folder::{self, Places};
use smooth_platform::{clipboard, util, wallpaper};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use view::{glyph, Scene, Spot, CORNER};
use windows::core::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows_numerics::Vector2;
use work::{Link, Msg, Pool, Want};

/// What a press does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    Back,
    Forward,
    Up,
    Go(Place),
    Path,
    CrumbMenu(Vec<(String, String)>),
    Search,
    ViewMenu,
    Minimize,
    Maximize,
    Close,
    List(bool),
    Sort(By),
    Open,
    OpenWith,
    Paint,
    Wallpaper,
    MoveTo,
    CopyPath,
    More,
    /// What other programs have added to the menu: a page of it, or one of its lines.
    Extras(u16),
    Extra(u32),
    Properties,
    Cut,
    Copy,
    Paste,
    Rename,
    Share,
    Delete,
    Restore,
    EmptyBin,
    NewFolder,
    NewWindow,
    Undo,
    Refresh,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hover {
    None,
    Spot(usize),
    Item(usize),
}
/// What is being typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Rename(usize),
    Search,
    Path,
}
pub struct Edit {
    pub what: What,
    pub t: TextBox,
    /// How far a long text is pushed to the left.
    pub from: f32,
}
#[derive(Clone, Debug, PartialEq)]
enum Grab {
    None,
    /// Down on a thing; it may become a drag. The number is chosen alone when nothing comes of it.
    Item(i32, i32, Option<usize>),
    /// Down in the open: where in the list, and what was chosen before.
    Band((f32, f32), Chosen),
    Spot(usize),
    /// How far below the top of the bar it was taken.
    Bar(f32),
    Text,
}
#[derive(Clone, Copy, PartialEq)]
enum Tick {
    Jump,
    Toast,
    Pull,
    Search,
    Reload,
}
/// What has to be painted again. The list finds that out by itself.
#[derive(Default)]
pub struct Stale {
    top: bool,
    side: bool,
    head: bool,
    field: bool,
    empty: bool,
    toast: bool,
}
impl Stale {
    fn all() -> Stale {
        Stale { top: true, side: true, head: true, field: true, empty: true, toast: true }
    }
}
type Pics = HashMap<Want, (Option<Rc<Bitmap>>, u64)>;

pub struct App {
    gfx: Rc<Gfx>,
    win: isize,
    k: f32,
    /// In pixels.
    size: (i32, i32),
    zoomed: bool,
    _target: DesktopWindowTarget,
    shade: frame::Shade,
    style: GlassStyle,
    scene: Option<Scene>,
    link: Link,
    rx: Receiver<Msg>,
    pool: Pool,
    cfg: Config,
    cfg_at: Option<SystemTime>,
    look: util::SystemLook,
    wall: Option<Color>,
    pal: Palette,
    motion: Motion,
    h24: bool,

    places: Places,
    trail: Trail,
    title: Option<String>,
    entries: Vec<Entry>,
    /// What was looked for; the list shows what was found.
    found: Option<String>,
    trouble: Option<String>,
    busy: bool,
    turn: u64,
    turns: Arc<AtomicU64>,
    watch: Option<folder::Watch>,
    manner: Manner,
    chosen: Chosen,
    cut: HashSet<String>,
    undo: Vec<Undo>,
    /// What waits for a quick change to be through. Nothing stands for taking back the last one.
    queue: VecDeque<Option<Job>>,
    /// A quick change is being made.
    quick: bool,
    /// To be chosen as soon as they are there, and whether the first is to be renamed.
    want: Vec<String>,
    rename: bool,

    side_w: f32,
    side_total: f32,
    side_scroll: f32,
    side_from: usize,
    lane: Rect,
    crumb_icon: Rect,
    crumbs: Vec<(String, Rect)>,
    spots: Vec<Spot>,
    sheet: Sheet,
    /// Rows with room for pictures.
    tall: Vec<bool>,
    scroll: Animated,
    gliding: bool,
    heights: RefCell<HashMap<(String, u32), f32>>,
    /// How long the names are on one line, once somebody wanted to know.
    widths: RefCell<Vec<f32>>,
    pics: Pics,
    asked: Vec<Want>,
    clock: u64,
    /// Counts up when everything looks different.
    paints: u64,
    stale: Stale,
    dirty: bool,

    edit: Option<Edit>,
    menu: Option<Menu>,
    /// What other programs have added to the menu: who knows it, which question it answers, its pages, where it was
    /// asked for and about what.
    extras: Option<Extras>,
    extras_no: u64,
    want_extras: bool,
    pages: Vec<smooth_core::extras::Page>,
    extras_at: (i32, i32, Vec<String>),
    hover: Hover,
    focus: Option<usize>,
    over: Option<usize>,
    grab: Grab,
    clicked: (Instant, i32, i32, Option<usize>),
    typed: String,
    toast: Option<String>,
    timers: Vec<(Tick, Instant)>,
    quit: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// What brings up windows of Windows. It waits in loops of its own, and we must be able to answer meanwhile.
    static LATER: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(vec![]) };
}
fn later(f: impl FnOnce() + 'static) {
    LATER.with_borrow_mut(|l| l.push(Box::new(f)));
}
/// Take care of everything that has happened. Returns when there is something to do again. Does nothing if we are at it already.
pub fn pump() -> Option<Instant> {
    let next = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| a.turn())));
    let next = next?;
    loop {
        let all = LATER.take();
        if all.is_empty() {
            return next;
        }
        all.into_iter().for_each(|f| f());
    }
}

/// What Windows knows the file manager by.
pub const APP_ID: &str = "Clearpane.Files";

/// In `"C:\"` the quote belongs to the path, as far as the rules for arguments are concerned.
fn drive(path: &str) -> String {
    path.trim_matches('"').replace('/', "\\")
}
pub fn run(path: &str) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash-files.txt"), text);
        before(p);
    }));
    if let Err(e) = start(path) {
        crate::install::failed(&e);
        std::process::exit(1);
    }
}

/// Before an update: Windows does not let go of a program with open windows.
pub fn close_all() {
    for class in [frame::CLASS, crate::desk::TASKS, crate::desk::PREFS] {
        unsafe {
            let mut last = None;
            while let Ok(h) = FindWindowExW(None, last, class, None) {
                if h.is_invalid() {
                    break;
                }
                let _ = PostMessageW(Some(h), WM_CLOSE, Default::default(), Default::default());
                last = Some(h);
            }
        }
    }
}

fn start(path: &str) -> Result<()> {
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID));
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = CreateDispatcherQueueController(options)?;
        let _ = OleInitialize(None);
        let (app, screen) = App::new(path)?;
        let zoomed = app.manner.zoomed;
        // Once the window is up, so that opening it takes no longer.
        util::thread("warm", || {
            std::thread::sleep(Duration::from_millis(1500));
            extras::ready();
        });
        APP.set(Some(app));
        pump();
        // While something is being tried out, the keyboard stays where it is.
        let quiet = std::env::var_os("SMOOTH_TEST").is_some();
        let how = if quiet { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL };
        let _ = ShowWindow(util::hwnd(screen), if zoomed { SW_SHOWMAXIMIZED } else { how });
        if !quiet {
            util::foreground(util::hwnd(screen));
        }
        loop {
            let next = pump();
            if APP.with_borrow(|a| a.as_ref().is_none_or(|a| a.quit)) {
                break;
            }
            match next {
                Some(t) => SetTimer(Some(util::hwnd(screen)), 1, t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1, None),
                None => KillTimer(Some(util::hwnd(screen)), 1).is_ok() as usize,
            };
            // The compositor sends what was changed from inside this call.
            let mut m = MSG::default();
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                break;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        dnd::refuse(screen);
        win::visible(screen, false);
        let app = APP.take();
        if let Some(a) = &app {
            a.keep();
        }
        drop(app);
        win::destroy(screen);
    }
    Ok(())
}

pub(crate) fn motion(cfg: &Config, look: &util::SystemLook) -> Motion {
    Motion {
        style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
        speed: match cfg.look.speed {
            MotionSpeed::Relaxed => Speed::Relaxed,
            MotionSpeed::Normal => Speed::Normal,
            MotionSpeed::Snappy => Speed::Snappy,
        },
        reduced: !look.animations,
    }
}
pub(crate) fn config_file() -> std::path::PathBuf {
    util::data_dir().join("config.toml")
}
pub(crate) fn changed_at() -> Option<SystemTime> {
    std::fs::metadata(config_file()).and_then(|m| m.modified()).ok()
}
pub(crate) fn palette(cfg: &Config, look: &util::SystemLook, wall: Option<Color>) -> Palette {
    let dark = match cfg.look.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::Auto => look.dark,
    };
    let accent = match cfg.look.accent.as_str() {
        "windows" => look.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c))),
        c => Color::parse(c),
    };
    Palette::new(dark, accent.or(wall).unwrap_or(smooth_core::color::rgb(0x6aa5e8)), cfg.look.tint)
}
pub(crate) fn style(gfx: &Rc<Gfx>, cfg: &Config, look: &util::SystemLook, pal: &Palette, k: f32) -> Result<GlassStyle> {
    let live = look.transparency && util::win11() && cfg.look.glass != GlassKind::Solid;
    GlassStyle::new(gfx, if live { Backdrop::Live } else { Backdrop::Solid }, k, strength(pal))
}
pub(crate) fn strength(pal: &Palette) -> f32 {
    if pal.dark {
        1.0
    } else {
        0.55
    }
}

impl App {
    fn new(path: &str) -> Result<(App, isize)> {
        let cfg = Config::load(&config_file());
        let look = util::system_look();
        smooth_core::i18n::set_language(smooth_core::i18n::resolve(&cfg.general.language, look.language));
        let manner: Manner = store::load(&util::data_dir().join("files.json"));
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        gfx.shared.set_locale(smooth_core::i18n::tag());
        let least = frame::LEAST;
        let pump = || {
            pump();
        };
        frame::register(frame::Who { class: frame::CLASS, least, pump }, frame::folder_icon())?;
        let (win, k) = frame::window(smooth_core::APP, manner.width.max(least.0), manner.height.max(least.1), cfg.general.size.factor())?;
        let (tx, rx) = std::sync::mpsc::channel();
        let link = Link::new(tx, win);
        let screen = frame::client(win);
        // The colours come from the wallpaper. It is worth a moment, so that nothing changes colour on the way in.
        let mut wall = None;
        if cfg.look.accent.is_empty() {
            let (tell, told) = std::sync::mpsc::channel();
            let link = link.clone();
            util::thread("wallpaper", move || {
                let c = smooth_core::color::accent(&wallpaper::pixels(&wallpaper::current(screen.0 + screen.2 / 2, screen.1 + screen.3 / 2), 320, 180).rgba());
                let Some(c) = c else { return };
                if tell.send(c).is_err() {
                    link.send(Msg::Accent(c));
                }
            });
            wall = told.recv_timeout(Duration::from_millis(250)).ok();
        }
        let pal = palette(&cfg, &look, wall);
        let style = style(&gfx, &cfg, &look, &pal, k)?;
        let shade = frame::Shade::new(&gfx)?;
        shade.style(&gfx, k, CORNER * k, strength(&pal))?;
        let scene = Scene::new(&gfx, &pal, (screen.2 as f32, screen.3 as f32), k)?;
        scene.glass.style(&style, &pal)?;
        // Its shadow is the other window's business.
        scene.glass.bare()?;
        scene.glass.show()?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        root.Children()?.InsertAtTop(&scene.glass.root)?;
        let target = frame::target(&gfx, win, &root)?;
        dnd::accept(win, &link);
        let path = drive(path);
        let mut want = vec![];
        let first = match std::path::Path::new(&path) {
            _ if path.is_empty() => Place::Folder(folder::profile()),
            _ if path.eq_ignore_ascii_case(folder::BIN) => Place::Bin,
            p if p.is_file() => {
                want.push(path.clone());
                Place::Folder(files::parent(&path).unwrap_or(path.clone()))
            }
            _ if path.ends_with(':') => Place::Folder(path + "\\"),
            _ => Place::Folder(path),
        };
        let mut a = App {
            pool: Pool::new(&link),
            motion: motion(&cfg, &look),
            h24: match cfg.general.clock {
                Clock::Auto => look.h24,
                Clock::H24 => true,
                Clock::H12 => false,
            },
            cfg_at: changed_at(),
            _target: target,
            scene: Some(scene),
            trail: Trail::new(first),
            size: (screen.2, screen.3),
            zoomed: false,
            title: None,
            places: Places::default(),
            entries: vec![],
            found: None,
            trouble: None,
            busy: true,
            turn: 0,
            turns: Default::default(),
            watch: None,
            chosen: Default::default(),
            cut: Default::default(),
            undo: vec![],
            queue: Default::default(),
            quick: false,
            rename: false,
            side_w: 153.0,
            side_total: 0.0,
            side_scroll: 0.0,
            side_from: 0,
            lane: Rect::default(),
            crumb_icon: Rect::default(),
            crumbs: vec![],
            spots: vec![],
            sheet: Sheet::default(),
            tall: vec![],
            scroll: Animated::new(0.0),
            gliding: false,
            heights: Default::default(),
            widths: Default::default(),
            pics: HashMap::new(),
            asked: vec![],
            clock: 0,
            paints: 0,
            stale: Stale::all(),
            dirty: true,
            edit: None,
            menu: None,
            extras: None,
            extras_no: 0,
            want_extras: false,
            pages: vec![],
            extras_at: Default::default(),
            hover: Hover::None,
            focus: None,
            over: None,
            grab: Grab::None,
            clicked: (Instant::now(), 0, 0, None),
            typed: String::new(),
            toast: None,
            timers: vec![],
            quit: false,
            want,
            gfx,
            win,
            k,
            shade,
            style,
            link,
            rx,
            cfg,
            look,
            wall,
            pal,
            manner,
        };
        a.find_places();
        a.arrive();
        Ok((a, win))
    }
    fn find_places(&self) {
        let link = self.link.clone();
        util::thread("places", move || link.send(Msg::Places(folder::places())));
    }
    fn keep(&self) {
        let _ = store::save(&util::data_dir().join("files.json"), &self.manner);
    }

    fn after(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.timers.push((t, Instant::now() + Duration::from_millis(ms)));
    }
    fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    fn turn(&mut self) -> Option<Instant> {
        loop {
            let mut any = false;
            while let Some(m) = frame::next() {
                self.more(m);
                any = true;
            }
            while let Some(e) = win::next() {
                self.event(e);
                any = true;
            }
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
                any = true;
            }
            let now = Instant::now();
            let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
            for t in due {
                self.cancel(t);
                self.tick(t);
                any = true;
            }
            if !any {
                break;
            }
        }
        if std::mem::take(&mut self.dirty) && self.paint().is_err() && self.gfx.recover() {
            self.restyle();
            let _ = self.paint();
        }
        self.timers.iter().map(|t| t.1).min()
    }
    /// Everything is somewhere else, or there is something else.
    fn relay(&mut self) {
        if self.widths.borrow().len() != self.entries.len() {
            self.widths.borrow_mut().clear();
        }
        self.arrange();
        self.stale = Stale { toast: self.stale.toast, ..Stale::all() };
        self.dirty = true;
    }
    fn restyle(&mut self) {
        self.pal = palette(&self.cfg, &self.look, self.wall);
        self.motion = motion(&self.cfg, &self.look);
        self.k = frame::scale_of(self.win) * self.cfg.general.size.factor();
        self.gfx.shared.set_family(&self.cfg.look.font);
        self.heights.borrow_mut().clear();
        self.widths.borrow_mut().clear();
        self.paints += 1;
        let made = (|| -> Result<()> {
            self.style = style(&self.gfx, &self.cfg, &self.look, &self.pal, self.k)?;
            self.shade.style(&self.gfx, self.k, CORNER * self.k, strength(&self.pal))?;
            let s = Scene::new(&self.gfx, &self.pal, (self.size.0 as f32, self.size.1 as f32), self.k)?;
            s.glass.style(&self.style, &self.pal)?;
            s.glass.bare()?;
            s.glass.show()?;
            if let Some(old) = &self.scene {
                let kids = old.glass.root.Parent()?.Children()?;
                kids.InsertAtTop(&s.glass.root)?;
                kids.Remove(&old.glass.root)?;
            }
            smooth_compose::parts::glide(&s.scroller, 0.0, -(self.scroll.target() * self.k).round(), None)?;
            self.scene = Some(s);
            Ok(())
        })();
        if made.is_err() {
            self.say(tr("Something went wrong").into());
        }
        frame::follow(util::hwnd(self.win));
        self.relay();
        self.stale = Stale::all();
    }
    fn say(&mut self, s: String) {
        self.toast = Some(s);
        self.stale.toast = true;
        self.dirty = true;
        self.after(Tick::Toast, 6000);
    }

    // ---- Places

    fn arrive(&mut self) {
        self.turn += 1;
        self.turns.store(self.turn, SeqCst);
        self.busy = true;
        self.trouble = None;
        self.watch = None;
        self.found = None;
        self.title = match self.trail.here() {
            Place::Folder(p) => Some(folder::title(p)).filter(|t| !t.is_empty()),
            Place::Bin => None,
        };
        let name = match (self.trail.here(), &self.title) {
            // The list of places comes a moment after the window.
            (Place::Bin, _) if self.places.bin.is_empty() => folder::title(folder::BIN),
            (Place::Bin, _) => self.places.bin.clone(),
            (_, Some(t)) => t.clone(),
            (Place::Folder(p), _) => files::last(p).into(),
        };
        unsafe {
            let _ = SetWindowTextW(util::hwnd(self.win), &HSTRING::from(name));
        }
        self.ask();
        if let Place::Folder(p) = self.trail.here() {
            let (link, turn) = (self.link.clone(), self.turn);
            self.watch = folder::watch(p, move || link.send(Msg::Changed(turn)));
        }
    }
    fn ask(&self) {
        let (hidden, endings) = folder::habits();
        work::list(&self.link, self.turn, self.trail.here().clone(), hidden, endings);
    }
    fn go(&mut self, to: Place) {
        let was = self.trail.here().clone();
        let searching = self.found.is_some();
        self.stop_edit(true);
        if self.trail.go(to.clone()) || searching {
            // Going up shows where one has been.
            if let (Place::Folder(old), Place::Folder(new)) = (&was, &to) {
                if files::within(old, new) && !files::same(old, new) {
                    let rest = old[new.trim_end_matches('\\').len()..].trim_start_matches('\\');
                    self.want = vec![files::join(new, rest.split('\\').next().unwrap_or(rest))];
                }
            }
            self.moved();
        }
    }
    fn moved(&mut self) {
        self.stop_edit(false);
        self.dismiss_menu();
        self.chosen = Chosen::default();
        (self.hover, self.focus, self.over) = (Hover::None, None, None);
        self.entries.clear();
        self.scroll_to(0.0, false);
        self.arrive();
        self.relay();
    }
    fn step(&mut self, forward: bool) {
        if self.found.is_some() && !forward {
            return self.moved();
        }
        let was = self.trail.here().clone();
        if self.trail.step(forward) {
            if let Place::Folder(p) = was {
                self.want = vec![p];
            }
            self.moved();
        }
    }
    fn up(&mut self) {
        if let Place::Folder(p) = self.trail.here() {
            if let Some(p) = files::parent(p) {
                self.go(Place::Folder(p));
            }
        }
    }
    /// The new list takes the place of the old one, with the same things chosen.
    fn listed(&mut self, mut v: Vec<Entry>) {
        if self.found.is_none() {
            files::sort(&mut v, self.manner.by, self.manner.down);
        }
        self.busy = false;
        if v == self.entries && self.want.is_empty() {
            return self.relay();
        }
        let first = self.entries.is_empty();
        let mut on: HashSet<String> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).map(|e| e.path.to_lowercase()).collect();
        let at = self.entries.get(self.chosen.at).map(|e| e.path.to_lowercase());
        let wanted: HashSet<String> = self.want.iter().map(|w| w.to_lowercase()).collect();
        let there = v.iter().any(|e| wanted.contains(&e.path.to_lowercase()));
        if there {
            on = wanted;
        }
        let renaming = match &self.edit {
            Some(e) => match e.what {
                What::Rename(i) => self.entries.get(i).map(|e| e.path.clone()),
                _ => None,
            },
            None => None,
        };
        self.entries = v;
        self.widths.borrow_mut().clear();
        // What had no picture before may have one now, or another file may stand for its kind.
        self.pics.retain(|_, p| p.0.is_some());
        let find = |p: &str| self.entries.iter().position(|e| e.path.to_lowercase() == p);
        self.chosen.on = self.entries.iter().enumerate().filter(|e| on.contains(&e.1.path.to_lowercase())).map(|e| e.0).collect();
        let at = if there { None } else { at.and_then(|p| find(&p)) };
        let at = at.or(self.chosen.on.first().copied()).unwrap_or(0);
        (self.chosen.at, self.chosen.anchor) = (at, at);
        self.hover = Hover::None;
        if let Some(p) = renaming {
            match self.entries.iter().position(|e| e.path == p) {
                Some(i) => {
                    if let Some(e) = &mut self.edit {
                        e.what = What::Rename(i);
                    }
                }
                None => self.stop_edit(false),
            }
        }
        self.relay();
        if there {
            self.want.clear();
            self.show(at);
            if std::mem::take(&mut self.rename) {
                self.start_rename();
            }
        } else if first {
            // What was wanted is not here, and never will be.
            self.want.clear();
        }
    }

    // ---- What comes in

    fn message(&mut self, m: Msg) {
        match m {
            Msg::Listed(turn, r) if turn == self.turn && self.found.is_none() => match r {
                Ok(v) => {
                    self.trouble = None;
                    self.listed(v);
                }
                Err(e) => {
                    (self.busy, self.trouble) = (false, Some(e));
                    self.entries.clear();
                    self.chosen = Chosen::default();
                    self.relay();
                }
            },
            Msg::Listed(..) => {}
            Msg::Found(turn, v, end) => {
                if turn != self.turn || self.found.is_none() {
                    return;
                }
                self.busy = !end;
                self.entries.extend(v);
                self.relay();
            }
            Msg::Changed(turn) => {
                if turn == self.turn && self.found.is_none() {
                    self.after(Tick::Reload, 60);
                }
            }
            Msg::Places(p) => {
                if p != self.places {
                    self.places = p;
                    self.relay();
                }
            }
            Msg::Picture(w, p) => {
                self.asked.retain(|x| *x != w);
                let top = !w.inside && w.px < (24.0 * self.k) as i32;
                self.pics.insert(w, (p.map(|p| Bitmap::new(p.w, p.h, p.bgra)), self.clock));
                if top {
                    (self.stale.top, self.stale.side) = (true, true);
                }
                self.dirty = true;
            }
            Msg::Done(job, done, back) => self.done(job, done, back),
            Msg::Accent(c) => {
                self.wall = Some(c);
                self.restyle();
            }
            Msg::Extras(no, p) if no == self.extras_no => match p {
                Some(p) => {
                    self.pages = p;
                    if std::mem::take(&mut self.want_extras) {
                        self.extras_menu(0);
                    }
                }
                None if !self.want_extras => {}
                None => {
                    self.want_extras = false;
                    let ((x, y, v), win, link) = (self.extras_at.clone(), self.win, self.link.clone());
                    // Better the menu of Windows than none.
                    later(move || {
                        if let Err(e) = fileop::everything(&v, win, x, y) {
                            link.send(Msg::Error(e.message()));
                        }
                    });
                }
            },
            Msg::Extras(..) => {}
            Msg::MoveTo(v, to) => self.work(Job::Move(v, to)),
            Msg::Went(p) => self.go(Place::Folder(p)),
            Msg::Error(e) => self.say(e),
            Msg::Dragged => self.grab = Grab::None,
        }
    }
    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Jump => self.typed.clear(),
            Tick::Toast => {
                self.toast = None;
                self.stale.toast = true;
                self.dirty = true;
            }
            Tick::Reload => self.ask(),
            Tick::Search => self.look_for(),
            Tick::Pull => {
                if let Grab::Band(..) = self.grab {
                    let (x, y) = dnd::pointer();
                    self.pull(x, y);
                }
            }
        }
    }
    fn more(&mut self, m: More) {
        match m {
            More::Placed => {
                let (_, _, w, h) = frame::client(self.win);
                let zoomed = unsafe { IsZoomed(util::hwnd(self.win)).as_bool() };
                if unsafe { IsIconic(util::hwnd(self.win)).as_bool() } || w == 0 {
                    return;
                }
                self.dismiss_menu();
                if (w, h) != self.size || zoomed != self.zoomed {
                    (self.size, self.zoomed, self.manner.zoomed) = ((w, h), zoomed, zoomed);
                    if !zoomed {
                        (self.manner.width, self.manner.height) = (w as f32 / self.k, h as f32 / self.k);
                    }
                    self.relay();
                }
            }
            More::Scale => self.restyle(),
            More::Close => self.quit = true,
            More::Step(forward) => self.step(forward),
            More::Maximize => self.act(Act::Maximize, None),
            More::Devices => self.find_places(),
            More::Show(_) => {}
            More::Over(at) => {
                let at = at.map(|(x, y)| self.unit_at(x, y));
                self.over = at.and_then(|(x, y)| self.item_at(x, y)).filter(|i| self.entries[*i].folder && *self.trail.here() != Place::Bin);
                if let Some((x, y)) = at {
                    let a = self.area();
                    let edge = 36.0;
                    let by = if y < a.y + edge && a.contains(x, y) { -46.0 } else { (y > a.bottom() - edge) as u8 as f32 * 46.0 };
                    if by != 0.0 {
                        self.scroll_to(self.scroll.target() + by, true);
                    }
                    self.hover = self.spots.iter().position(|s| matches!(s.act, Act::Go(Place::Folder(_))) && s.r.contains(x, y)).map_or(Hover::None, Hover::Spot);
                } else {
                    self.hover = Hover::None;
                }
                self.dirty = true;
            }
            More::Drop(v, to, moves) => {
                self.over = None;
                self.work(if moves { Job::Move(v, to) } else { Job::Copy(v, to) });
            }
        }
    }

    // ---- Files

    fn work(&mut self, job: Job) {
        self.queue.push_back(Some(job));
        self.next_job();
    }
    /// Copies run side by side, but whatever comes right after a new name has to wait for it.
    fn next_job(&mut self) {
        while !self.quick {
            let Some(next) = self.queue.pop_front() else { return };
            let (job, back) = match next {
                Some(job) => (job, false),
                None => match self.undo.pop() {
                    Some(Undo::Move(v)) => (Job::Back(v), true),
                    Some(Undo::Remove(v)) => (Job::Delete(v, false), true),
                    Some(Undo::Restore(v)) => (Job::Restore(v), true),
                    None => continue,
                },
            };
            self.quick = !matches!(job, Job::Copy(..) | Job::Move(..));
            self.start_job(job, back);
        }
    }
    fn start_job(&self, job: Job, back: bool) {
        let link = self.link.clone();
        let j = job.clone();
        fileop::start(job, self.win, move |d| link.send(Msg::Done(j, d, back)));
    }
    fn done(&mut self, job: Job, d: Done, back: bool) {
        if let Some(e) = d.error {
            self.say(e);
        }
        // Whatever took the place of something else is better left alone.
        let clean: Vec<(String, String)> = d.made.iter().filter(|m| !m.1.is_empty() && !d.mixed.iter().any(|x| files::same(x, &m.1))).cloned().collect();
        let made: Vec<String> = d.made.iter().map(|m| m.1.clone()).filter(|m| !m.is_empty()).collect();
        let undo = match &job {
            Job::Copy(..) | Job::NewFolder(..) => Some(Undo::Remove(clean.iter().map(|c| c.1.clone()).collect())),
            Job::Move(..) | Job::Rename(..) => Some(Undo::Move(clean.iter().map(|c| (c.1.clone(), c.0.clone())).collect())),
            Job::Delete(_, false) => Some(Undo::Restore(made.clone())),
            _ => None,
        };
        let empty = |u: &Undo| match u {
            Undo::Move(v) => v.is_empty(),
            Undo::Remove(v) | Undo::Restore(v) => v.is_empty(),
        };
        if let Some(u) = undo.filter(|u| !back && !empty(u)) {
            self.undo.push(u);
        }
        if let Place::Folder(here) = self.trail.here().clone() {
            let shown = |p: &String| files::parent(p).is_some_and(|p| files::same(&p, &here));
            let new: Vec<String> = made.into_iter().filter(shown).collect();
            if !new.is_empty() && !matches!(job, Job::Delete(..)) {
                self.want = new;
                self.rename = matches!(job, Job::NewFolder(..));
            }
        }
        if let (Job::Rename(..), Some(_)) = (&job, &self.found) {
            for (from, to) in &d.made {
                for e in self.entries.iter_mut().filter(|e| files::same(&e.path, from)) {
                    (e.path, e.name, e.shown) = (to.clone(), files::last(to).into(), String::new());
                }
            }
            self.widths.borrow_mut().clear();
            self.relay();
        }
        if self.found.is_some() && matches!(job, Job::Delete(..) | Job::Move(..)) {
            self.entries.retain(|e| std::path::Path::new(&e.path).exists());
            self.chosen = Chosen::default();
            self.relay();
        }
        if let (Job::Rename(from, name), true) = (&job, d.made.is_empty()) {
            // It keeps the name it had.
            self.want.clear();
            if let Some(e) = self.entries.iter_mut().find(|e| e.name == *name && files::parent(&e.path) == files::parent(from)) {
                (e.path, e.name, e.shown) = (from.clone(), files::last(from).into(), String::new());
            }
            self.widths.borrow_mut().clear();
            self.relay();
        }
        if self.found.is_none() {
            self.ask();
        }
        if !matches!(job, Job::Copy(..) | Job::Move(..)) {
            self.quick = false;
            self.next_job();
        }
    }
    fn undo(&mut self) {
        self.queue.push_back(None);
        self.next_job();
    }
    fn taken(&self) -> Vec<String> {
        self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).map(|e| e.path.clone()).collect()
    }
    fn open(&mut self) {
        let bin = *self.trail.here() == Place::Bin;
        let v: Vec<Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).cloned().collect();
        if v.is_empty() {
            return;
        }
        if bin {
            return self.act(Act::Properties, None);
        }
        if let [e] = &v[..] {
            if e.folder {
                return self.go(Place::Folder(e.path.clone()));
            }
        }
        // Nobody wants a hundred programs at once.
        for e in v.into_iter().take(15) {
            if e.folder {
                new_window(&e.path);
                continue;
            }
            let (link, win) = (self.link.clone(), self.win);
            fileop::alone(move || {
                if e.ext() == "lnk" {
                    if let Some(p) = folder::shortcut_folder(&e.path) {
                        return link.send(Msg::Went(p));
                    }
                }
                if let Err(e) = fileop::open(&e.path, win) {
                    if e.code() != windows::Win32::Foundation::ERROR_CANCELLED.to_hresult() {
                        link.send(Msg::Error(e.message()));
                    }
                }
            });
        }
    }

    fn act(&mut self, a: Act, at: Option<(i32, i32)>) {
        let win = self.win;
        let v = self.taken();
        let link = self.link.clone();
        let tell = move |r: Result<()>| {
            if let Err(e) = r.map_err(|e| (e.code(), e.message())) {
                if e.0 != windows::Win32::Foundation::ERROR_CANCELLED.to_hresult() {
                    link.send(Msg::Error(e.1));
                }
            }
        };
        let bin = *self.trail.here() == Place::Bin;
        match a {
            Act::None => {}
            Act::Back => self.step(false),
            Act::Forward => self.step(true),
            Act::Up => self.up(),
            Act::Go(p) => {
                self.go(p);
            }
            Act::Path => {
                if let Place::Folder(p) = self.trail.here() {
                    let mut t = TextBox::new(p);
                    t.select_all();
                    self.start_edit(What::Path, t);
                }
            }
            Act::CrumbMenu(v) => {
                let items = v.into_iter().map(|(name, path)| Item::row(g::FOLDER, &name, "", Act::Go(Place::Folder(path)))).collect();
                self.open_menu(items, at, false);
            }
            Act::Search => self.start_edit(What::Search, TextBox::new(self.found.as_deref().unwrap_or(""))),
            Act::ViewMenu => {
                let list = self.manner.list;
                let by = self.manner.by;
                let mut m = vec![Item::choice(!list, tr("Pictures view"), Act::List(false)), Item::choice(list, tr("List view"), Act::List(true)), Item::Line];
                m.extend([(By::Name, tr("Name")), (By::Date, tr("Date")), (By::Size, tr("Size")), (By::Kind, tr("Type"))].map(|(b, l)| {
                    let mark = (b == by).then_some(if self.manner.down { g::DOWN } else { g::UP });
                    Item::Row { glyph: mark, pic: None, label: l.into(), key: "", act: Act::Sort(b) }
                }));
                self.open_menu(m, at, true);
            }
            Act::Minimize => unsafe {
                let _ = ShowWindow(util::hwnd(win), SW_MINIMIZE);
            },
            Act::Maximize => unsafe {
                let _ = ShowWindow(util::hwnd(win), if self.zoomed { SW_RESTORE } else { SW_MAXIMIZE });
            },
            Act::Close => self.quit = true,
            Act::List(on) => {
                self.manner.list = on;
                self.relay();
                if !self.chosen.on.is_empty() {
                    self.show(self.chosen.at);
                }
                self.keep();
            }
            Act::Sort(by) => {
                // The newest and the biggest are what one looks for.
                self.manner.down = if self.manner.by == by { !self.manner.down } else { matches!(by, By::Date | By::Size) };
                self.manner.by = by;
                let v = self.entries.clone();
                self.listed(v);
                self.keep();
            }
            Act::Open => self.open(),
            Act::OpenWith => {
                if let Some(p) = v.into_iter().next() {
                    later(move || tell(fileop::open_with(&p, win)));
                }
            }
            Act::Paint => {
                for p in v {
                    fileop::alone(move || {
                        util::run("mspaint.exe", &format!("\"{p}\""), false);
                    });
                }
            }
            Act::Wallpaper => {
                if let Some(p) = v.into_iter().next() {
                    let link = self.link.clone();
                    fileop::alone(move || {
                        if !wallpaper::set(&p) {
                            link.send(Msg::Error(tr("Windows did not allow it").into()));
                        }
                    });
                }
            }
            Act::MoveTo => {
                let (link, from) = (self.link.clone(), files::parent(v.first().map_or("", |p| p)).unwrap_or_default());
                if !v.is_empty() {
                    fileop::alone(move || {
                        if let Some(to) = fileop::choose_folder(win, &from) {
                            link.send(Msg::MoveTo(v, to));
                        }
                    });
                }
            }
            Act::CopyPath => {
                let v = match (v.is_empty(), self.trail.here()) {
                    (true, Place::Folder(p)) => vec![p.clone()],
                    _ => v,
                };
                clipboard::write(win, &clipboard::Clip::Text(v.join("\r\n")));
            }
            Act::More => {
                if self.pages.is_empty() {
                    self.want_extras = true;
                } else {
                    self.extras_menu(0);
                }
            }
            Act::Extras(page) => self.extras_menu(page),
            Act::Extra(id) => {
                if let Some(e) = self.extras.take() {
                    e.choose(id);
                }
            }
            Act::Properties => {
                let v = match (v.is_empty(), self.trail.here()) {
                    (true, Place::Folder(p)) => vec![p.clone()],
                    _ => v,
                };
                if !v.is_empty() {
                    later(move || tell(fileop::properties(&v, win)));
                }
            }
            Act::Share => {
                if !v.is_empty() {
                    later(move || tell(fileop::share(&v, win)));
                }
            }
            Act::Cut | Act::Copy if !v.is_empty() && !bin => {
                let cut = a == Act::Cut;
                if clipboard::write_files(win, &v, cut) {
                    self.cut = if cut { v.into_iter().collect() } else { HashSet::new() };
                    self.dirty = true;
                }
            }
            Act::Cut | Act::Copy => {}
            Act::Paste => {
                let Place::Folder(to) = self.trail.here().clone() else { return };
                let Some((v, cut)) = clipboard::files(win) else { return };
                if v.iter().any(|f| files::within(&to, f)) {
                    return self.say(tr("A folder cannot go into itself").into());
                }
                if cut {
                    // It works once: after that they are somewhere else.
                    clipboard::clear(win);
                    self.cut.clear();
                    if v.iter().all(|f| files::parent(f).is_some_and(|p| files::same(&p, &to))) {
                        self.dirty = true;
                        return;
                    }
                }
                self.work(if cut { Job::Move(v, to) } else { Job::Copy(v, to) });
            }
            Act::Rename => self.start_rename(),
            Act::Delete if v.is_empty() => {}
            Act::Delete => self.work(if bin { Job::Destroy(v) } else { Job::Delete(v, false) }),
            Act::Restore if !v.is_empty() => self.work(Job::Restore(v)),
            Act::Restore => {}
            Act::EmptyBin => {
                let link = self.link.clone();
                let turn = self.turn;
                fileop::alone(move || {
                    fileop::empty_bin(win);
                    link.send(Msg::Changed(turn));
                });
            }
            Act::NewFolder => {
                let Place::Folder(to) = self.trail.here().clone() else { return };
                let name = files::free_name(tr("New folder"), |n| std::path::Path::new(&files::join(&to, n)).exists());
                self.work(Job::NewFolder(to, name));
            }
            Act::NewWindow => match self.trail.here() {
                Place::Folder(p) => new_window(p),
                Place::Bin => new_window(folder::BIN),
            },
            Act::Undo => self.undo(),
            Act::Refresh => {
                self.pics.clear();
                self.asked.clear();
                self.find_places();
                if self.found.is_some() {
                    self.look_for();
                } else {
                    self.ask();
                }
            }
        }
    }

    // ---- Menus

    fn open_menu(&mut self, items: Vec<Item>, at: Option<(i32, i32)>, centred: bool) {
        self.close_menu();
        let at = at.unwrap_or_else(dnd::pointer);
        self.menu = Menu::open(&self.gfx, self.win, items, at, centred, &self.style, &self.pal, self.motion, self.k).ok();
        self.hover = Hover::None;
        self.dirty = true;
    }
    /// Closed without a choice: whoever knows more of it can go too.
    fn dismiss_menu(&mut self) {
        if self.menu.is_some() {
            self.close_menu();
            self.extras = None;
        }
    }
    fn close_menu(&mut self) {
        if let Some(m) = self.menu.take() {
            m.close();
            self.dirty = true;
        }
    }
    fn item_menu(&mut self, at: Option<(i32, i32)>) {
        let v: Vec<&Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).collect();
        let Some(first) = v.first() else { return self.space_menu(at) };
        if *self.trail.here() == Place::Bin {
            let m = vec![
                Item::row(glyph::UNDO, tr("Restore"), "", Act::Restore),
                Item::row(g::DELETE, tr("Delete for good"), "Del", Act::Delete),
                Item::Line,
                Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties),
            ];
            return self.open_menu(m, at, false);
        }
        let one = v.len() == 1;
        let picture = v.iter().all(|e| matches!(e.ext().as_str(), "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tif" | "tiff" | "webp" | "heic"));
        let mut icons = vec![(glyph::CUT, tr("Cut"), Act::Cut), (g::COPY, tr("Copy"), Act::Copy)];
        if one {
            icons.push((glyph::RENAME, tr("Rename"), Act::Rename));
        }
        if v.iter().all(|e| !e.folder) {
            icons.push((glyph::SHARE, tr("Share"), Act::Share));
        }
        icons.push((g::DELETE, tr("Delete"), Act::Delete));
        let mut m = vec![Item::Icons(icons), Item::row(glyph::OPEN, tr("Open"), "Enter", Act::Open)];
        if one && !first.folder {
            m.push(Item::row(glyph::OPEN_WITH, tr("Open with"), "", Act::OpenWith));
        }
        if picture {
            m.push(Item::row(g::EDIT, tr("Edit in Paint"), "", Act::Paint));
            if one {
                m.push(Item::row(g::BRUSH, tr("Set as wallpaper"), "", Act::Wallpaper));
            }
        }
        m.extend([
            Item::Line,
            Item::row(glyph::MOVE, tr("Move to folder"), "", Act::MoveTo),
            Item::row(g::COPY, tr("Copy the path"), "Ctrl+Shift+C", Act::CopyPath),
            Item::row(g::MORE, tr("More options"), menu::MORE, Act::More),
            Item::Line,
            Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties),
        ]);
        self.open_menu(m, at, false);
        self.ask_extras(at);
    }
    /// Before anybody asks for it, so that it is there by then.
    fn ask_extras(&mut self, at: Option<(i32, i32)>) {
        let mut v: Vec<String> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).map(|e| e.path.clone()).collect();
        let Place::Folder(dir) = self.trail.here().clone() else { return };
        let of = if v.is_empty() { Of::Space(dir.clone()) } else { Of::Things(v.clone()) };
        if v.is_empty() {
            v.push(dir);
        }
        let (x, y) = at.unwrap_or_else(dnd::pointer);
        self.extras_at = (x, y, v);
        self.pages.clear();
        self.want_extras = false;
        self.extras_no += 1;
        let (link, no) = (self.link.clone(), self.extras_no);
        self.extras = Some(extras::ask(of, move |p| link.send(Msg::Extras(no, p))));
    }
    fn extras_menu(&mut self, page: u16) {
        let Some(p) = self.pages.get(page as usize) else { return };
        if p.rows.is_empty() {
            return self.say(tr("Nothing found").into());
        }
        let mut m = vec![];
        if page > 0 {
            m.extend([Item::row(g::BACK, &p.title, "", Act::Extras(p.parent)), Item::Line]);
        }
        m.extend(p.rows.iter().map(|r| match r {
            None => Item::Line,
            Some(r) => Item::Row {
                glyph: r.checked.then_some(g::CHECK),
                pic: r.icon.as_ref().map(|(w, h, b)| Bitmap::new(*w, *h, b.clone())),
                label: r.name.clone(),
                key: if r.page.is_some() { menu::MORE } else { "" },
                act: r.page.map_or(Act::Extra(r.id), Act::Extras),
            },
        }));
        let at = (self.extras_at.0, self.extras_at.1);
        self.open_menu(m, Some(at), false);
    }
    fn space_menu(&mut self, at: Option<(i32, i32)>) {
        let mut m = vec![];
        if *self.trail.here() == Place::Bin {
            if !self.entries.is_empty() {
                m.push(Item::row(g::DELETE, tr("Empty Recycle Bin"), "", Act::EmptyBin));
            }
            m.push(Item::row(g::REFRESH, tr("Refresh"), "F5", Act::Refresh));
            return self.open_menu(m, at, false);
        }
        if self.found.is_none() {
            m.push(Item::row(glyph::NEW_FOLDER, tr("New folder"), "Ctrl+Shift+N", Act::NewFolder));
            if clipboard::has_files() {
                m.push(Item::row(g::PASTE, tr("Paste"), "Ctrl+V", Act::Paste));
            }
        }
        if !self.undo.is_empty() {
            m.push(Item::row(glyph::UNDO, tr("Undo"), "Ctrl+Z", Act::Undo));
        }
        if !m.is_empty() {
            m.push(Item::Line);
        }
        m.extend([
            Item::row(g::REFRESH, tr("Refresh"), "F5", Act::Refresh),
            Item::row(glyph::NEW_WINDOW, tr("New window"), "Ctrl+N", Act::NewWindow),
            Item::row(g::COPY, tr("Copy the path"), "Ctrl+Shift+C", Act::CopyPath),
            Item::row(g::MORE, tr("More options"), menu::MORE, Act::More),
            Item::Line,
            Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties),
        ]);
        self.open_menu(m, at, false);
        self.ask_extras(at);
    }
    fn choose(&mut self, n: usize) {
        let Some(m) = &self.menu else { return };
        let act = m.spots.get(n).map(|s| s.1.clone());
        let at = dnd::pointer();
        let chosen = act.clone();
        self.close_menu();
        if let Some(a) = act {
            self.act(a, Some(at));
        }
        // Nobody is choosing any more, so whoever waits for it can go.
        if !matches!(&self.menu, Some(m) if m.spots.iter().any(|s| matches!(s.1, Act::Extra(_) | Act::Extras(_)))) && !matches!(chosen, Some(Act::More)) {
            self.extras = None;
        }
    }

    // ---- Typing

    fn start_edit(&mut self, what: What, t: TextBox) {
        self.stop_edit(true);
        self.dismiss_menu();
        self.edit = Some(Edit { what, t, from: 0.0 });
        self.focus = None;
        self.paints += matches!(what, What::Rename(_)) as u64;
        self.relay();
    }
    fn start_rename(&mut self) {
        let i = self.chosen.at;
        if self.chosen.on.len() != 1 || !self.chosen.has(i) || *self.trail.here() == Place::Bin {
            return;
        }
        let Some(e) = self.entries.get(i) else { return };
        let mut t = TextBox::new(&e.name);
        t.place(0, false);
        t.place(files::stem(&e.name, e.folder), true);
        self.show(i);
        self.start_edit(What::Rename(i), t);
    }
    /// `take`: what was typed counts.
    fn stop_edit(&mut self, take: bool) {
        let Some(mut e) = self.edit.take() else { return };
        win::cancel_ime(self.win);
        win::text_cursor(false);
        e.t.preedit = None;
        self.relay();
        match e.what {
            What::Rename(i) if take => {
                let Some(old) = self.entries.get(i) else { return };
                let name = e.t.text.trim_end_matches([' ', '.']).trim_start().to_string();
                if name.is_empty() || name == old.name {
                    return;
                }
                if !files::good_name(&name) {
                    return self.say(tr("Windows does not allow that name").into());
                }
                let path = old.path.clone();
                let Some(dir) = files::parent(&path) else { return };
                // The new name is there at once. Windows takes half a second for it.
                let new = files::join(&dir, &name);
                let e = &mut self.entries[i];
                (e.path, e.name, e.shown) = (new.clone(), name.clone(), String::new());
                self.widths.borrow_mut().clear();
                self.relay();
                self.want = vec![new];
                self.work(Job::Rename(path, name));
            }
            _ => {}
        }
    }
    fn look_for(&mut self) {
        let Some(e) = self.edit.as_ref().filter(|e| e.what == What::Search) else { return };
        let q = e.t.text.trim().to_string();
        let Place::Folder(dir) = self.trail.here().clone() else { return };
        if self.found.as_ref() == Some(&q) {
            return;
        }
        self.turn += 1;
        self.turns.store(self.turn, SeqCst);
        self.chosen = Chosen::default();
        self.entries.clear();
        self.trouble = None;
        self.busy = true;
        self.scroll_to(0.0, false);
        if q.is_empty() {
            self.found = None;
            // Back to what is in the folder; the field stays.
            let (link, turn) = (self.link.clone(), self.turn);
            self.watch = folder::watch(&dir, move || link.send(Msg::Changed(turn)));
            self.ask();
        } else {
            self.found = Some(q.clone());
            let (hidden, endings) = folder::habits();
            work::search(&self.link, &self.turns, self.turn, dir, q, hidden, endings);
        }
        self.relay();
    }
    fn typing(&mut self) {
        self.stale.field = true;
        self.dirty = true;
        if self.edit.as_ref().is_some_and(|e| e.what == What::Search) {
            self.after(Tick::Search, 180);
        }
    }
    /// `true` if the field has use for the key.
    fn edit_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let win = self.win;
        let Some(e) = &mut self.edit else { return false };
        let what = e.what;
        let before = e.t.text.clone();
        let t = &mut e.t;
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X if ctrl => {
                let s = t.selected();
                if !s.is_empty() {
                    clipboard::write(win, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(win) {
                    t.insert(s.lines().next().unwrap_or(""));
                }
            }
            VK_ESCAPE => {
                self.stop_edit(false);
                if what == What::Search {
                    if self.found.is_some() {
                        self.moved();
                    }
                    self.cancel(Tick::Search);
                }
                return true;
            }
            VK_RETURN => {
                match what {
                    What::Path => {
                        let p = t.text.trim().trim_matches('"').replace('/', "\\");
                        self.stop_edit(false);
                        self.go_to_typed(p);
                    }
                    What::Search => {
                        self.look_for();
                        self.cancel(Tick::Search);
                        self.stop_edit(false);
                        if !self.entries.is_empty() {
                            self.chosen.only(0);
                        }
                    }
                    What::Rename(_) => self.stop_edit(true),
                }
                return true;
            }
            VK_TAB | VK_UP | VK_DOWN if what == What::Search => {
                self.look_for();
                self.stop_edit(false);
                return false;
            }
            VK_TAB if matches!(what, What::Rename(_)) => {
                // On to the next one, as in Explorer.
                self.stop_edit(true);
                return true;
            }
            _ => return ctrl || matches!(k, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_SPACE),
        }
        if self.edit.as_ref().is_some_and(|e| e.t.text != before) {
            self.typing();
        }
        self.stale.field = true;
        self.dirty = true;
        true
    }
    fn go_to_typed(&mut self, p: String) {
        if p.is_empty() {
            return;
        }
        let p = p.split('%').enumerate().map(|(n, s)| if n % 2 == 1 { std::env::var(s).unwrap_or_else(|_| format!("%{s}%")) } else { s.into() }).collect::<String>();
        let p = if p.ends_with(':') { p + "\\" } else { p };
        // This can take a while on a network.
        let (link, win) = (self.link.clone(), self.win);
        fileop::alone(move || {
            let at = std::path::Path::new(&p);
            if at.is_dir() {
                link.send(Msg::Went(p));
            } else if let Err(e) = fileop::open(&p, win) {
                link.send(Msg::Error(e.message()));
            }
        });
    }

    // ---- Keys and pointer

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Key(k) => self.key(VIRTUAL_KEY(k)),
            Ev::Char(c) => self.char(c),
            Ev::Ime(i) => {
                let Some(e) = &mut self.edit else { return };
                match i {
                    Ime::Preedit(s, at) => e.t.set_preedit(&s, at),
                    Ime::Commit(s) => e.t.commit_preedit(&s),
                    Ime::End => e.t.preedit = None,
                }
                self.typing();
            }
            Ev::Move(w, x, y) => self.moves(w, x, y),
            Ev::Leave(_) => {
                if self.grab == Grab::None && self.hover != Hover::None {
                    self.hover = Hover::None;
                    self.dirty = true;
                }
            }
            Ev::Press(w, b, x, y) => self.press(w, b, x, y),
            Ev::Release(w, b, x, y) => self.release(w, b, x, y),
            Ev::Lost => {
                if matches!(self.grab, Grab::Band(..) | Grab::Bar(_) | Grab::Text) && !win::captured() {
                    self.let_go();
                }
            }
            Ev::Wheel(_, d, x, y) => {
                self.dismiss_menu();
                let (x, y) = self.unit_at(x, y);
                let by = -d as f32 * 0.9;
                if x < self.area().x {
                    let h = self.size.1 as f32 / self.k;
                    let to = (self.side_scroll + by).clamp(0.0, (self.side_total - (h - frame::TOP)).max(0.0));
                    if to != self.side_scroll {
                        self.side_scroll = to;
                        self.relay();
                    }
                    return;
                }
                self.scroll_to(self.scroll.target() + by, d.abs() >= 60);
                self.hover = self.hover_at(x, y);
            }
            Ev::Active(_, on) => {
                if !on {
                    self.dismiss_menu();
                    if self.edit.as_ref().is_some_and(|e| matches!(e.what, What::Rename(_))) {
                        self.stop_edit(true);
                    }
                    return;
                }
                let at = changed_at();
                if at != self.cfg_at {
                    self.cfg_at = at;
                    let cfg = Config::load(&config_file());
                    if (&cfg.look, cfg.general.size, cfg.general.clock) != (&self.cfg.look, self.cfg.general.size, self.cfg.general.clock) {
                        self.cfg = cfg;
                        self.h24 = match self.cfg.general.clock {
                            Clock::Auto => self.look.h24,
                            Clock::H24 => true,
                            Clock::H12 => false,
                        };
                        self.restyle();
                    }
                }
            }
            Ev::Settings(_) | Ev::Display => {
                let look = util::system_look();
                if look != self.look || self.gfx.recover() {
                    self.look = look;
                    self.restyle();
                }
            }
            Ev::Ask(_, id, a) => self.asked_for(id, a),
            _ => {}
        }
    }
    fn asked_for(&mut self, id: usize, a: Ask) {
        match (id, a) {
            (9, Ask::Text(s)) => {
                if let Some(e) = &mut self.edit {
                    e.t.set(&s);
                    self.typing();
                }
            }
            (10..900, Ask::Press) => {
                if let Some(s) = self.spots.get(id - 10).filter(|s| s.alive).cloned() {
                    self.press_spot(s);
                }
            }
            (900..1000, Ask::Press) => self.choose(id - 900),
            (1000.., _) if id - 1000 < self.entries.len() => {
                self.chosen.only(id - 1000);
                self.show(id - 1000);
            }
            _ => {}
        }
        self.dirty = true;
    }
    fn press_spot(&mut self, s: Spot) {
        let (ox, oy, ..) = frame::client(self.win);
        let at = (ox + (s.r.cx() * self.k) as i32, oy + ((s.r.bottom() + 6.0) * self.k) as i32);
        if matches!(s.act, Act::Search) && self.edit.is_some() {
            return self.stop_edit(false);
        }
        self.act(s.act, Some(at));
    }

    fn char(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) || self.menu.is_some() {
            return;
        }
        if let Some(e) = &mut self.edit {
            if matches!(e.what, What::Rename(_)) && r#"\/:*?"<>|"#.contains(c) {
                return self.say(tr("Windows does not allow that name").into());
            }
            e.t.insert(&c.to_string());
            return self.typing();
        }
        if self.entries.is_empty() || self.typed.is_empty() && c == ' ' {
            return;
        }
        // To the next name that begins with what was typed.
        self.typed.extend(c.to_lowercase());
        self.after(Tick::Jump, 900);
        let same = self.typed.chars().all(|x| self.typed.starts_with(x));
        let from = if self.chosen.on.is_empty() { 0 } else { self.chosen.at + (self.typed.chars().count() == 1 || same) as usize };
        let n = self.entries.len();
        let find = |what: &str| (0..n).map(|i| (from + i) % n).find(|i| self.entries[*i].label().to_lowercase().starts_with(what));
        let hit = find(&self.typed).or_else(|| same.then(|| find(&c.to_lowercase().to_string())).flatten());
        if let Some(i) = hit {
            self.pick(i, false, false);
        }
    }
    fn pick(&mut self, i: usize, ctrl: bool, shift: bool) {
        self.chosen.click(i, ctrl, shift);
        self.focus = None;
        self.show(i);
        self.dirty = true;
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let (ctrl, shift, alt) = (win::held(VK_CONTROL), win::held(VK_SHIFT), win::held(VK_MENU));
        if let Some(m) = &mut self.menu {
            let step = match k {
                VK_UP => (0, -1),
                VK_DOWN | VK_TAB => (0, 1),
                VK_LEFT => (-1, 0),
                VK_RIGHT => (1, 0),
                VK_RETURN | VK_SPACE => {
                    if let Some(n) = m.at {
                        self.choose(n);
                    }
                    return;
                }
                VK_ESCAPE | VK_MENU | VK_F10 => return self.dismiss_menu(),
                _ => return,
            };
            let to = m.step(step.0, step.1);
            let _ = m.point(Some(to), self.motion).and_then(|_| m.paint(&self.pal));
            self.dirty = true;
            return;
        }
        if self.edit.is_some() && !alt && self.edit_key(k, ctrl, shift) {
            return;
        }
        if self.edit.is_some() && !ctrl && !alt && !matches!(k, VK_F2 | VK_F5 | VK_ESCAPE) {
            return;
        }
        let act = match k {
            VK_LEFT if alt => Act::Back,
            VK_RIGHT if alt => Act::Forward,
            VK_UP if alt => Act::Up,
            VK_BACK if self.edit.is_none() => {
                if self.found.is_some() || self.trail.can(false) {
                    Act::Back
                } else {
                    Act::Up
                }
            }
            VK_RETURN if alt => Act::Properties,
            VK_D if alt => Act::Path,
            VK_L if ctrl => Act::Path,
            VK_F4 if !alt => Act::Path,
            VK_F | VK_E if ctrl => Act::Search,
            VK_F3 => Act::Search,
            VK_N if ctrl && shift => Act::NewFolder,
            VK_N if ctrl => Act::NewWindow,
            VK_W if ctrl => Act::Close,
            VK_C if ctrl && shift => Act::CopyPath,
            VK_C if ctrl => Act::Copy,
            VK_X if ctrl => Act::Cut,
            VK_V if ctrl => Act::Paste,
            VK_Z if ctrl => Act::Undo,
            VK_R if ctrl => Act::Refresh,
            VK_1 if ctrl => Act::List(false),
            VK_2 if ctrl => Act::List(true),
            VK_F5 => Act::Refresh,
            VK_F2 => Act::Rename,
            VK_DELETE if shift && *self.trail.here() != Place::Bin => {
                let v = self.taken();
                if !v.is_empty() {
                    self.work(Job::Delete(v, true));
                }
                return;
            }
            VK_DELETE => Act::Delete,
            _ => Act::None,
        };
        if act != Act::None {
            let at = self.focus_point();
            return self.act(act, Some(at));
        }
        let n = self.entries.len();
        let at = self.chosen.at.min(n.saturating_sub(1));
        let cols = self.sheet.cols.max(1);
        let page = (self.area().h / self.sheet.rows.first().map_or(40.0, |r| r.1 + 2.0)).max(1.0) as usize * cols;
        let to = match k {
            VK_A if ctrl => {
                self.chosen.all(n);
                self.dirty = true;
                return;
            }
            VK_ESCAPE => {
                if self.found.is_some() {
                    return self.moved();
                }
                self.chosen.clear();
                self.cut.clear();
                self.focus = None;
                self.dirty = true;
                return;
            }
            VK_TAB if !ctrl && !alt => {
                // Round through everything outside of the list, and then the list.
                let alive: Vec<usize> = (0..self.spots.len()).filter(|n| self.spots[*n].alive).collect();
                let pos = self.focus.and_then(|f| alive.iter().position(|a| *a == f));
                let next = match (pos, shift) {
                    (None, false) => Some(0),
                    (None, true) => alive.len().checked_sub(1),
                    (Some(p), false) => Some(p + 1),
                    (Some(p), true) => p.checked_sub(1),
                };
                self.focus = next.and_then(|p| alive.get(p)).copied();
                if self.focus.is_none() && self.chosen.on.is_empty() && n > 0 {
                    self.chosen.only(at);
                }
                self.dirty = true;
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => {
                if let Some(s) = self.focus.and_then(|f| self.spots.get(f)).cloned() {
                    self.press_spot(s);
                }
                return;
            }
            VK_RETURN => return self.open(),
            VK_APPS => {
                let at = self.focus_point();
                return self.item_menu(Some(at));
            }
            VK_F10 if shift => {
                let at = self.focus_point();
                return self.item_menu(Some(at));
            }
            _ if n == 0 => return,
            VK_SPACE => {
                self.chosen.click(at, ctrl, false);
                self.dirty = true;
                return;
            }
            // The first press only shows where one is.
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if self.chosen.on.is_empty() => at,
            VK_LEFT if cols > 1 => at.saturating_sub(1),
            VK_RIGHT if cols > 1 => (at + 1).min(n - 1),
            VK_UP => at.checked_sub(cols).unwrap_or(at),
            VK_DOWN if at + cols < n => at + cols,
            // From the last whole row to the end of the one that is not.
            VK_DOWN if at / cols < (n - 1) / cols => n - 1,
            VK_HOME => 0,
            VK_END => n - 1,
            VK_PRIOR => at.checked_sub(page).unwrap_or(at % cols),
            VK_NEXT => (at + page).min(n - 1),
            _ => return,
        };
        if ctrl && !shift {
            // Only the place moves.
            self.chosen.at = to;
            return self.show(to);
        }
        self.pick(to, false, shift);
    }
    /// On the screen: where a menu belongs that was asked for with the keyboard.
    fn focus_point(&self) -> (i32, i32) {
        let (ox, oy, ..) = frame::client(self.win);
        let a = self.area();
        let (x, y) = if self.chosen.has(self.chosen.at) {
            let r = self.sheet.rect(self.chosen.at);
            (a.x + r.cx(), (a.y + r.cy() - self.scroll.target()).clamp(a.y, a.bottom()))
        } else {
            (a.x + 20.0, a.y + 20.0)
        };
        (ox + (x * self.k) as i32, oy + (y * self.k) as i32)
    }

    fn unit_at(&self, x: i32, y: i32) -> (f32, f32) {
        let (ox, oy, ..) = frame::client(self.win);
        ((x - ox) as f32 / self.k, (y - oy) as f32 / self.k)
    }
    fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        let a = self.area();
        if !a.contains(x, y) {
            return None;
        }
        let (x, y) = self.inside(x, y);
        self.sheet.at(x, y).filter(|i| *i < self.entries.len())
    }
    fn hover_at(&self, x: f32, y: f32) -> Hover {
        match self.spots.iter().position(|s| s.r.contains(x, y) && (y < self.area().y || x < self.area().x)) {
            Some(n) => Hover::Spot(n),
            None => self.item_at(x, y).map_or(Hover::None, Hover::Item),
        }
    }
    fn on_field(&self, x: f32, y: f32) -> bool {
        let Some(e) = &self.edit else { return false };
        let r = self.field_rect();
        let a = self.area();
        let r = if matches!(e.what, What::Rename(_)) { r.offset(a.x, a.y - self.scroll.value(Instant::now())) } else { r };
        r.contains(x, y)
    }
    fn caret_to(&mut self, x: f32, select: bool) {
        let r = self.field_rect();
        let left = if matches!(self.edit.as_ref().map(|e| e.what), Some(What::Rename(_))) { self.area().x } else { 0.0 };
        let sh = self.gfx.shared.clone();
        if let Some(e) = &mut self.edit {
            let at = sh.char_at(&e.t.text, 13.0, 400, x - left - r.x - 12.0 + e.from);
            e.t.place(at, select);
        }
        self.stale.field = true;
        self.dirty = true;
    }

    fn moves(&mut self, w: isize, x: i32, y: i32) {
        if let Some(m) = &mut self.menu {
            let at = m.under(x, y).filter(|_| w == m.win);
            if m.point(at, self.motion) == Ok(true) {
                let _ = m.paint(&self.pal);
            }
            return;
        }
        let (ux, uy) = self.unit_at(x, y);
        match self.grab.clone() {
            Grab::Item(sx, sy, _) => {
                let far = (4.0 * self.k) as i32;
                if (x - sx).abs() > far || (y - sy).abs() > far {
                    self.grab = Grab::None;
                    let v = self.taken();
                    if !v.is_empty() && *self.trail.here() != Place::Bin {
                        win::capture(None);
                        dnd::take(&self.link, v);
                    }
                }
            }
            Grab::Band(..) => self.pull(x, y),
            Grab::Bar(by) => {
                let a = self.area();
                let b = self.bar();
                let room = (a.h - 14.0 - b.h).max(1.0);
                self.scroll_to((uy - by - a.y - 2.0) / room * self.most(), false);
            }
            Grab::Text => self.caret_to(ux, true),
            Grab::Spot(_) => {}
            Grab::None => {
                win::text_cursor(self.on_field(ux, uy));
                let h = self.hover_at(ux, uy);
                if h != self.hover {
                    self.hover = h;
                    self.dirty = true;
                }
            }
        }
    }
    /// A frame drawn around things.
    fn pull(&mut self, x: i32, y: i32) {
        let (ux, uy) = self.unit_at(x, y);
        let Grab::Band(from, before) = self.grab.clone() else { return };
        let a = self.area();
        let by = if uy < a.y + 4.0 { (uy - a.y).max(-60.0) } else { (uy - a.bottom() + 4.0).clamp(0.0, 60.0) };
        if by != 0.0 && self.most() > 0.0 {
            self.scroll_to(self.scroll.target() + by * 0.5, false);
            self.after(Tick::Pull, 16);
        }
        let (px, py) = self.inside(ux.clamp(a.x, a.right()), uy.clamp(a.y, a.bottom()));
        let r = rect(from.0.min(px), from.1.min(py), (from.0 - px).abs(), (from.1 - py).abs());
        self.chosen = before.clone();
        self.chosen.on.extend(self.sheet.touched(r));
        if let Some(i) = self.chosen.on.last() {
            (self.chosen.at, self.chosen.anchor) = (*i, *i);
        }
        if let Some(s) = &self.scene {
            let _ = s.band.go(r.offset(8.0, 8.0).scale(self.k), 6.0 * self.k, None, Duration::ZERO);
        }
        self.dirty = true;
    }
    fn let_go(&mut self) {
        if let (Grab::Band(..), Some(s)) = (&self.grab, &self.scene) {
            let _ = s.band.hide(self.motion.content_out());
        }
        self.cancel(Tick::Pull);
        self.grab = Grab::None;
        self.dirty = true;
    }
    fn press(&mut self, w: isize, b: Button, x: i32, y: i32) {
        if let Some(m) = &self.menu {
            if m.win == w && m.under(x, y).is_some() {
                return;
            }
            // The press that closes a menu does nothing else, except to open another one.
            self.dismiss_menu();
            if b == Button::Left {
                return;
            }
        }
        let (ux, uy) = self.unit_at(x, y);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.on_field(ux, uy) {
            if b == Button::Left {
                let again = self.twice(x, y, None);
                self.caret_to(ux, shift);
                if again {
                    if let Some(e) = &mut self.edit {
                        e.t.select_all();
                    }
                } else {
                    self.grab = Grab::Text;
                    win::capture(Some(self.win));
                }
            }
            return;
        }
        let hit = self.hover_at(ux, uy);
        // The magnifying glass closes its own field.
        let keep = matches!(hit, Hover::Spot(n) if self.spots[n].act == Act::Search);
        if self.edit.is_some() && !keep {
            let search = self.edit.as_ref().is_some_and(|e| e.what == What::Search);
            if search && self.edit.as_ref().is_some_and(|e| e.t.text.trim() != self.found.as_deref().unwrap_or("")) {
                self.look_for();
            }
            self.stop_edit(true);
        }
        self.focus = None;
        self.dirty = true;
        if let Hover::Spot(n) = hit {
            if b == Button::Left && self.spots[n].alive {
                self.grab = Grab::Spot(n);
            }
            return;
        }
        let a = self.area();
        if b == Button::Left && self.most() > 0.0 && ux > a.right() - 15.0 && a.contains(ux, uy) {
            let bar = self.bar();
            let by = if uy >= bar.y && uy <= bar.bottom() { uy - bar.y } else { bar.h / 2.0 };
            self.grab = Grab::Bar(by);
            win::capture(Some(self.win));
            return self.moves(w, x, y);
        }
        let item = match hit {
            Hover::Item(i) => Some(i),
            _ => None,
        };
        match (b, item) {
            (Button::Left, Some(i)) => {
                if self.twice(x, y, Some(i)) && !ctrl && !shift {
                    self.chosen.only(i);
                    self.open();
                    return;
                }
                let alone = self.chosen.has(i) && !ctrl && !shift;
                if !alone {
                    self.chosen.click(i, ctrl, shift);
                }
                self.grab = Grab::Item(x, y, alone.then_some(i));
                win::capture(Some(self.win));
            }
            (Button::Left, None) if a.contains(ux, uy) => {
                if !ctrl && !shift {
                    self.chosen.clear();
                }
                self.grab = Grab::Band(self.inside(ux, uy), self.chosen.clone());
                win::capture(Some(self.win));
            }
            (Button::Right, Some(i)) if !self.chosen.has(i) => self.chosen.only(i),
            (Button::Right, None) => self.chosen.clear(),
            (Button::Middle, Some(i)) if self.entries[i].folder => new_window(&self.entries[i].path),
            _ => {}
        }
    }
    /// Is this the second click of two?
    fn twice(&mut self, x: i32, y: i32, on: Option<usize>) -> bool {
        let (when, ox, oy, was) = self.clicked;
        let near = (5.0 * self.k) as i32;
        let yes = when.elapsed() < Duration::from_millis(unsafe { GetDoubleClickTime() } as u64) && (x - ox).abs() <= near && (y - oy).abs() <= near && was == on;
        self.clicked = if yes { (Instant::now() - Duration::from_secs(9), x, y, None) } else { (Instant::now(), x, y, on) };
        yes
    }
    fn release(&mut self, w: isize, b: Button, x: i32, y: i32) {
        if let Some(m) = &self.menu {
            if let Some(n) = m.under(x, y).filter(|_| m.win == w) {
                self.choose(n);
            }
            return;
        }
        let (ux, uy) = self.unit_at(x, y);
        let grab = self.grab.clone();
        self.let_go();
        if win::captured() {
            win::capture(None);
        }
        match (b, grab) {
            (Button::Left, Grab::Spot(n)) => {
                if let Some(s) = self.spots.get(n).filter(|s| s.r.contains(ux, uy)).cloned() {
                    self.press_spot(s);
                }
            }
            (Button::Left, Grab::Item(_, _, Some(i))) if i < self.entries.len() => self.chosen.only(i),
            (Button::Right, _) => match self.hover_at(ux, uy) {
                Hover::Item(_) => self.item_menu(Some((x, y))),
                Hover::Spot(n) => {
                    let m = match &self.spots[n].act {
                        Act::Go(Place::Bin) => vec![Item::row(glyph::OPEN, tr("Open"), "", Act::Go(Place::Bin)), Item::row(g::DELETE, tr("Empty Recycle Bin"), "", Act::EmptyBin)],
                        Act::Go(p) => vec![Item::row(glyph::OPEN, tr("Open"), "", Act::Go(p.clone()))],
                        _ => return,
                    };
                    self.open_menu(m, Some((x, y)), false);
                }
                Hover::None if self.area().contains(ux, uy) => self.space_menu(Some((x, y))),
                Hover::None => {}
            },
            _ => {}
        }
        self.hover = self.hover_at(ux, uy);
    }
}

fn new_window(path: &str) {
    if let Ok(exe) = std::env::current_exe() {
        // A path that ends with a backslash would swallow the quotation mark.
        let _ = std::process::Command::new(exe).arg("--files").arg(path).spawn();
    }
}
