//! The file manager: a program of its own, one for every window. It waits, hears what happened, and shows what that changed.
mod choose;
mod dnd;
pub(crate) mod frame;
mod menu;
pub(crate) mod popup;
mod seek;
mod tabs;
pub(crate) mod view;
mod work;

use crate::ui::g;
use crate::uia::Ask;
use crate::win::{self, Button, Ev, Ime};
use frame::More;
use menu::{At, Item, Menu};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Clock, Config, Glass as GlassKind, MotionSpeed, MotionStyle, Theme};
use smooth_core::date::Date;
use smooth_core::edit::{Move, TextBox};
use smooth_core::files::{self, By, Chosen, Entry, Known, Manner, Place, Sheet, Trail, Undo, View};
use smooth_core::i18n::tr;
use smooth_core::sieve::{Big, Kin, Reach, Sieve, When};
use smooth_core::{rect, store, Rect};
use smooth_motion::{Animated, Motion, Speed, Style};
use smooth_platform::about::{self, About};
use smooth_platform::extras::{self, Extras, Of};
use smooth_platform::fileop::{self, Done, Job};
use smooth_platform::folder::{self, Habits, Places};
use smooth_platform::sight::{self, Sight};
use smooth_platform::{clipboard, desktop, pack, places, util, wallpaper};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tabs::Tab;
use view::{glyph, Scene, Spot, CORNER, HEAD};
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
    View(View),
    Sort(By),
    Group(Option<By>),
    /// The left edge of a column.
    Edge(By),
    Column(By),
    Tab(usize),
    NewTab,
    CloseTab(usize),
    CloseOthers(usize),
    /// In a tab behind this one, or in a window of its own.
    Beside(Vec<String>),
    Window(Place),
    Unfold(String),
    NewMenu,
    SortMenu,
    GroupMenu,
    RestMenu,
    NewFile(String),
    Pane,
    Preview,
    Pin(String, bool),
    Zip,
    Unpack,
    Stop,
    Terminal,
    Admin,
    Eject(String),
    Reveal,
    Habit(Habits),
    /// What a search lets through: the menus, and what is in them.
    KinMenu,
    WhenMenu,
    BigMenu,
    ReachMenu,
    Kin(Option<Kin>),
    When(Option<When>),
    Big(Option<Big>),
    Reach(Reach),
    Contents(bool),
    Packed(bool),
    /// A month, and the first day if that was chosen already.
    Days(Date, Option<Date>),
    Day(Option<Date>, Date),
    Recents,
    Seek(String),
    SaveSeek,
    OpenSeek(String),
    ForgetSeeks,
    Unseek,
    /// The gallery.
    PhotoMenu,
    Photos(Option<bool>),
    AlbumMenu,
    Album(Option<String>),
    AddAlbum,
    DropAlbum(String),
    Size,
    Bigger(bool),
    SortAll,
    Shift(By, bool),
    Fit(Option<By>),
    /// All of them, or none.
    Whole,
    RestoreAll,
    Map,
    Unmap,
    UnmapOne(String),
    All,
    TurnRound,
    Redo,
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
    /// While a file is being chosen for a program.
    Accept,
    Name,
    NameMenu,
    Named(String),
    WhereMenu,
    OfKindMenu,
    OfKind(usize),
    Organize,
    ToolsMenu,
    Help,
    Fold,
    Reply(bool),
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
    /// That of a file somebody asks for.
    Name,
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
    Tab(usize),
    /// The edge of a column, and where the pointer was.
    Edge(By, f32),
    /// The slider of the gallery.
    Size,
    Text,
}
#[derive(Clone, Copy, PartialEq)]
enum Tick {
    Jump,
    Toast,
    Pull,
    Search,
    Reload,
    Tip,
    About,
    Shape,
    Nest,
    Theirs,
}
/// What can be done with what is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Can {
    /// The things themselves, so that anything new is noticed.
    on: std::collections::BTreeSet<usize>,
    count: usize,
    some: bool,
    change: bool,
    copy: bool,
    share: bool,
    unpack: bool,
    make: bool,
    clip: bool,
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
    foot: bool,
    pane: bool,
    tip: bool,
}
impl Stale {
    fn all() -> Stale {
        Stale { top: true, side: true, head: true, field: true, empty: true, toast: true, foot: true, pane: true, tip: true }
    }
}
/// What to do next: something new, or taking back the last thing, or that again.
enum Next {
    New(Job),
    Undo,
    Redo,
}
/// Where the change came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    New,
    Undo,
    Redo,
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
    watch: Vec<folder::Watch>,
    manner: Manner,
    habits: Habits,
    /// What a search lets through, the search that is shown, and the order what was found is put in.
    sieve: Sieve,
    looked_for: Option<(String, Sieve)>,
    seek_by: Option<(By, bool)>,
    seek_group: Option<By>,
    days_at: (i32, i32),
    count: Option<(String, Rect)>,
    /// The one folder the gallery is about now, and its slider.
    /// Whether there are searches that were saved.
    kept: bool,
    album: Option<String>,
    album_read: bool,
    slide: Rect,
    /// What a look into files has told, and what is being looked for now.
    known: HashMap<String, Known>,
    closer: (u64, Vec<By>, HashSet<String>),
    chosen: Chosen,
    cut: HashSet<String>,
    undo: Vec<Undo>,
    redo: Vec<Undo>,
    /// What waits for a quick change to be through.
    queue: VecDeque<Next>,
    /// A quick change is being made.
    quick: bool,
    /// Since when.
    quick_at: Instant,
    /// To be chosen as soon as they are there, and whether the first is to be renamed.
    want: Vec<String>,
    rename: bool,

    /// One of them is in front, and what it shows is what the window shows.
    tabs: Vec<Tab>,
    tab: usize,
    /// The folders in those that are unfolded at the side.
    tree: HashMap<String, Vec<(String, String)>>,
    kinds: Vec<(String, String)>,
    could: Can,
    about: Option<(String, About)>,
    /// An archive that is being made, how far it is, and how to end it.
    packing: Option<(String, f32)>,
    /// What is being taken back, or done again.
    taking: Option<Undo>,
    stop: Arc<AtomicBool>,
    tip: Option<usize>,

    side_w: f32,
    side_total: f32,
    side_scroll: f32,
    side_from: usize,
    lane: Rect,
    /// Where one types what to look for.
    seek: Rect,
    crumb_icon: Rect,
    crumbs: Vec<(String, Rect)>,
    spots: Vec<Spot>,
    sheet: Sheet,
    heads: Vec<(String, usize)>,
    /// Things in rows with room for pictures.
    tall: Vec<bool>,
    scroll: Animated,
    /// What is inside of the chosen file, how far down one has gone in it, and where its lines or pages begin at a width.
    sight: Option<(String, Sight)>,
    sight_at: f32,
    sight_rows: (f32, Vec<f32>),
    gliding: bool,
    heights: RefCell<HashMap<(String, u32), f32>>,
    /// How wide and high each of the common letters is.
    letters: RefCell<Vec<Option<(f32, f32)>>>,
    /// How long the names are on one line, once somebody wanted to know.
    widths: RefCell<Vec<f32>>,
    pics: Pics,
    asked: Vec<Want>,
    clock: u64,
    /// Counts up when everything looks different.
    paints: u64,
    stale: Stale,
    dirty: bool,

    /// A program wants to know a file.
    picker: Option<choose::Picker>,
    edit: Option<Edit>,
    menu: Option<Menu>,
    /// The ones it came out of, which stay open next to it.
    under: Vec<Menu>,
    /// The next menu opens next to the row of the open one that leads to it.
    nested: bool,
    /// Where the pointer was last seen over them.
    rests: (i32, i32),
    /// What other programs have added to the menu: who knows it, which question it answers, its pages, where it was
    /// asked for and about what.
    extras: Option<Extras>,
    extras_no: u64,
    want_extras: bool,
    /// They cannot be had. Then only the menu of Windows helps.
    no_extras: bool,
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
    if let Err(e) = start(path, None) {
        crate::install::failed(&e);
        std::process::exit(1);
    }
}

pub use choose::run as choose;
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

fn start(path: &str, picker: Option<choose::Picker>) -> Result<()> {
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID));
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = CreateDispatcherQueueController(options)?;
        let _ = OleInitialize(None);
        popup::host();
        smooth_platform::image::keep_gdiplus();
        let (app, screen) = App::new(path, picker)?;
        let zoomed = app.manner.zoomed;
        // Once the window is up, so that opening it takes no longer.
        util::thread("warm", || {
            std::thread::sleep(Duration::from_millis(1500));
            extras::ready();
        });
        let link = app.link.clone();
        util::thread("kinds", move || link.send(Msg::Kinds(desktop::kinds())));
        APP.set(Some(app));
        pump();
        // While something is being tried out, the keyboard stays where it is.
        let quiet = std::env::var_os("SMOOTH_TEST").is_some();
        let how = if quiet { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL };
        let _ = ShowWindow(util::hwnd(screen), if zoomed { SW_SHOWMAXIMIZED } else { how });
        if !quiet {
            util::foreground(util::hwnd(screen));
        }
        APP.with_borrow_mut(|a| {
            if let Some(a) = a.as_mut() {
                a.begin_choosing();
            }
        });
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
        APP.with_borrow_mut(|a| {
            if let Some(a) = a.as_mut() {
                a.end_choosing();
            }
        });
        win::visible(screen, false);
        let app = APP.take();
        if let Some(a) = &app {
            a.keep();
            a.keep_album();
        }
        drop(app);
        win::destroy(screen);
        // Whatever is still being copied has a window of its own, and goes on without this one.
        while fileop::busy() {
            std::thread::sleep(Duration::from_millis(100));
        }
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
    GlassStyle::new(gfx, if live { Backdrop::Live } else { Backdrop::Solid }, k, (strength(pal), 1.0), (0.0, 1.0))
}
pub(crate) fn strength(pal: &Palette) -> f32 {
    if pal.dark {
        1.0
    } else {
        0.55
    }
}

fn manner_file() -> std::path::PathBuf {
    util::data_dir().join("files.json")
}
fn kept_manner() -> Manner {
    store::load(&manner_file())
}

impl App {
    fn new(path: &str, mut picker: Option<choose::Picker>) -> Result<(App, isize)> {
        let cfg = Config::load(&config_file());
        let look = util::system_look();
        smooth_core::i18n::set_language(smooth_core::i18n::resolve(&cfg.general.language, look.language));
        let mut manner = kept_manner();
        let mut least = frame::LEAST;
        if let Some(p) = &picker {
            manner = p.manner(manner);
            least.1 = HEAD + p.foot();
        }
        let gfx = match picker.as_mut().and_then(|p| p.gfx.take()) {
            Some(g) => g,
            None => Gfx::new()?,
        };
        gfx.shared.set_family(&cfg.look.font);
        gfx.shared.set_locale(smooth_core::i18n::tag(), smooth_core::i18n::zero());
        let pump = || {
            pump();
        };
        frame::register(frame::Who { class: frame::CLASS, least, app: APP_ID, pump }, frame::icon_from(&crate::desk::system32("imageres.dll"), frame::FOLDERS))?;
        let (win, k) = frame::window(smooth_core::APP, manner.width.max(least.0), manner.height.max(least.1), cfg.general.size / 100.0)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let link = Link::new(tx, win);
        if let Some(p) = &picker {
            p.place(win);
        }
        let screen = frame::client(win);
        // The colours come from the wallpaper. It is worth a moment, so that nothing changes colour on the way in.
        let mut wall = None;
        if cfg.look.accent.is_empty() {
            let (tell, told) = std::sync::mpsc::channel();
            let link = link.clone();
            let hurry = picker.is_some();
            util::thread("wallpaper", move || {
                let c = smooth_core::color::accent(&wallpaper::pixels(&wallpaper::current(screen.0 + screen.2 / 2, screen.1 + screen.3 / 2), 320, 180).rgba());
                let Some(c) = c else { return };
                if tell.send(c).is_err() || hurry {
                    link.send(Msg::Accent(c));
                }
            });
            // A program is waiting: the colour of the last time is right nearly always.
            wall = picker.as_ref().and_then(|p| p.colour());
            if wall.is_none() {
                wall = told.recv_timeout(Duration::from_millis(250)).ok();
            }
        }
        let pal = palette(&cfg, &look, wall);
        let style = style(&gfx, &cfg, &look, &pal, k)?;
        let shade = frame::Shade::new(&gfx)?;
        shade.style(&gfx, k, CORNER * k, strength(&pal))?;
        let scene = Scene::new(&gfx, &pal, (screen.2 as f32, screen.3 as f32), k)?;
        scene.glass.style(&style, &pal)?;
        // Its shadow is the other window's business.
        scene.glass.flat()?;
        scene.glass.show()?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        root.Children()?.InsertAtTop(&scene.glass.root)?;
        let target = frame::target(&gfx, win, &root)?;
        dnd::accept(win, &link);
        let path = drive(path);
        let mut want = vec![];
        let first = match std::path::Path::new(&path) {
            p if p.is_file() && !places::archive(&path) => {
                want.push(path.clone());
                Place::Folder(files::parent(&path).unwrap_or(path.clone()))
            }
            _ => Place::of(&path),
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
            tabs: vec![Tab::new(first.clone())],
            tab: 0,
            tree: HashMap::new(),
            kinds: vec![],
            could: Can::default(),
            about: None,
            packing: None,
            taking: None,
            stop: Default::default(),
            tip: None,
            redo: vec![],
            seek: Rect::default(),
            heads: vec![],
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
            watch: vec![],
            habits: folder::habits(),
            sieve: Sieve::default(),
            looked_for: None,
            seek_by: None,
            seek_group: None,
            days_at: Default::default(),
            count: None,
            kept: false,
            album: None,
            album_read: false,
            slide: Rect::default(),
            known: HashMap::new(),
            closer: Default::default(),
            chosen: Default::default(),
            cut: Default::default(),
            undo: vec![],
            queue: Default::default(),
            quick: false,
            quick_at: Instant::now(),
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
            sight: None,
            sight_at: 0.0,
            sight_rows: (0.0, vec![]),
            gliding: false,
            heights: Default::default(),
            letters: RefCell::new(vec![None; view::LETTERS]),
            widths: Default::default(),
            pics: HashMap::new(),
            asked: vec![],
            clock: 0,
            paints: 0,
            stale: Stale::all(),
            dirty: true,
            picker,
            edit: None,
            menu: None,
            under: vec![],
            nested: false,
            rests: (0, 0),
            extras: None,
            extras_no: 0,
            want_extras: false,
            no_extras: false,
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
        if self.picker.is_some() {
            return;
        }
        // Another window may have changed some folder in the meantime.
        let _ = store::save(&manner_file(), &Manner { own: kept_manner().own, ..self.manner.clone() });
    }
    /// Remember how the folder that is open is shown, for the next time.
    fn keep_way(&mut self) {
        if let Place::Folder(_) | Place::Bin = self.trail.here() {
            self.manner.own = kept_manner().own;
            let path = self.trail.here().path().to_string();
            self.manner.keep_way(&path);
            if self.picker.is_some() {
                // The rest is not that of the file manager.
                let _ = store::save(&manner_file(), &Manner { own: self.manner.own.clone(), ..kept_manner() });
                return;
            }
            let _ = store::save(&manner_file(), &self.manner);
        }
    }
    /// Show this folder as it was left: here, or else in Windows.
    fn take_way(&mut self) {
        if let Place::Folder(_) | Place::Bin = self.trail.here() {
            self.manner.own = kept_manner().own;
            let path = self.trail.here().path().to_string();
            let way = self.manner.own_way(&path).unwrap_or_else(|| folder::way(&path));
            self.manner.take_way(way);
        }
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
        if self.dirty {
            self.follow_chosen();
        }
        if self.dirty && (self.manner.pane || self.manner.preview) && self.chosen.on != self.could.on {
            self.after(Tick::About, 90);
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
        self.k = frame::scale_of(self.win) * self.cfg.general.size / 100.0;
        self.gfx.shared.set_family(&self.cfg.look.font);
        self.heights.borrow_mut().clear();
        self.letters.borrow_mut().fill(None);
        self.widths.borrow_mut().clear();
        self.paints += 1;
        let made = (|| -> Result<()> {
            self.style = style(&self.gfx, &self.cfg, &self.look, &self.pal, self.k)?;
            self.shade.style(&self.gfx, self.k, CORNER * self.k, strength(&self.pal))?;
            let s = Scene::new(&self.gfx, &self.pal, (self.size.0 as f32, self.size.1 as f32), self.k)?;
            s.glass.style(&self.style, &self.pal)?;
            s.glass.flat()?;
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
        self.found = None;
        self.forget_search();
        self.habits = folder::habits();
        self.take_way();
        if *self.trail.here() == Place::Gallery {
            self.read_album();
        }
        self.title = Some(folder::title(self.trail.here().path())).filter(|t| !t.is_empty());
        let name = self.picker.as_ref().map_or_else(|| self.tab_title(self.tab), |p| p.title().into());
        unsafe {
            let _ = SetWindowTextW(util::hwnd(self.win), &HSTRING::from(name));
        }
        self.ask();
        self.look_out();
    }
    /// Notice what changes here from now on.
    fn look_out(&mut self) {
        let dirs = match self.trail.here() {
            Place::Folder(p) => vec![p.clone()],
            Place::Gallery => self.open_albums(),
            _ => vec![],
        };
        let deep = *self.trail.here() == Place::Gallery;
        let turn = self.turn;
        self.watch = dirs
            .iter()
            .filter_map(|p| {
                let link = self.link.clone();
                folder::watch(p, deep, move || link.send(Msg::Changed(turn)))
            })
            .collect();
    }
    fn ask(&self) {
        let photos = (self.open_albums(), self.manner.photos.map(|p| if p { Kin::Picture } else { Kin::Video }));
        work::list(&self.link, &self.turns, self.turn, self.trail.here().clone(), self.habits, photos);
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
        self.moved_on();
        (self.hover, self.focus, self.over) = (Hover::None, None, None);
        self.forget();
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
        if let Some(p) = self.trail.here().up() {
            if let Place::Folder(p) = self.trail.here() {
                self.want = vec![p.clone()];
            }
            self.go(p);
        }
    }
    /// The new list takes the place of the old one, with the same things chosen.
    fn listed(&mut self, mut v: Vec<Entry>) {
        if let Some(p) = &self.picker {
            p.sift(&mut v);
        }
        self.put_in_order(&mut v);
        self.busy = false;
        if v == self.entries && self.want.is_empty() {
            self.look_closer();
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
        self.look_closer();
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
                    self.forget();
                    self.chosen = Chosen::default();
                    self.relay();
                }
            },
            Msg::Listed(..) => {}
            Msg::Found(turn, v, end) => {
                if turn != self.turn || self.found.is_none() {
                    return;
                }
                let mut all = self.entries.clone();
                all.extend(v);
                self.listed(all);
                self.busy = !end;
                self.stale.empty = true;
            }
            Msg::Changed(turn) => {
                if turn == self.turn && self.found.is_none() {
                    // The gallery hears of everything below its folders, and looks through all of them again.
                    self.after(Tick::Reload, if self.in_gallery() { 1500 } else { 60 });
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
                if let Some(p) = p.as_ref().filter(|p| w.inside && p.h > 0) {
                    self.shaped(&w.key, p.w as f32 / p.h as f32);
                }
                let top = !w.inside && w.px < (24.0 * self.k) as i32;
                self.pics.insert(w, (p.map(|p| Bitmap::new(p.w, p.h, p.bgra)), self.clock));
                if top {
                    (self.stale.top, self.stale.side) = (true, true);
                }
                self.stale.pane |= self.manner.pane || self.manner.preview;
                self.dirty = true;
            }
            Msg::Done(job, done, way) => self.done(job, done, way),
            Msg::Looked(turn, wanted, v) => self.looked(turn, &wanted, v),
            Msg::Drives => {
                self.find_places();
                if matches!(self.trail.here(), Place::Pc | Place::Net) && self.found.is_none() {
                    self.ask();
                }
            }
            Msg::Album(p) => {
                let mut v = self.albums();
                if !v.iter().any(|a| files::same(a, &p)) {
                    v.push(p);
                }
                self.set_albums(v);
            }
            Msg::Below(p, v) => {
                self.tree.insert(p, v);
                self.relay();
            }
            Msg::Kinds(v) => self.kinds = v,
            Msg::About(p, a) => {
                self.about = Some((p, a));
                self.stale.pane = true;
                self.dirty = true;
            }
            Msg::Sight(p, s) => {
                self.sight = Some((p, s));
                self.sight_rows = (0.0, vec![]);
                self.stale.pane = true;
                self.dirty = true;
            }
            Msg::Packing(part) => {
                if let Some(p) = &mut self.packing {
                    p.1 = part;
                    self.stale.foot = true;
                    self.dirty = true;
                }
            }
            Msg::Packed(r) => {
                self.packing = None;
                match r {
                    Ok(p) => {
                        self.undo.push(Undo::Remove(vec![p.clone()]));
                        self.redo.clear();
                        if self.trail.here().up().is_some() && files::parent(&p).is_some_and(|d| Place::Folder(d).is(self.trail.here())) {
                            self.want = vec![p];
                            self.rename = true;
                        }
                        if self.found.is_none() {
                            self.ask();
                        }
                    }
                    Err(e) if e.is_empty() => {}
                    Err(e) => self.say(e),
                }
                self.relay();
            }
            Msg::Accent(c) => {
                if let Some(p) = &mut self.picker {
                    p.keep_colour(c);
                }
                if self.wall != Some(c) {
                    self.wall = Some(c);
                    self.restyle();
                }
            }
            Msg::Extras(no, p) if no == self.extras_no => match p {
                Some(p) => {
                    self.pages = p;
                    if std::mem::take(&mut self.want_extras) {
                        // Next to the row that asked for it, if that is still the one.
                        self.nested = matches!(&self.menu, Some(m) if m.at.or(m.leads).is_some_and(|n| m.spots[n].1 == Act::More));
                        if self.nested || self.menu.is_none() {
                            self.extras_menu(0);
                        }
                    }
                }
                None => {
                    self.no_extras = true;
                    if std::mem::take(&mut self.want_extras) {
                        self.windows_menu();
                    }
                }
            },
            Msg::Extras(..) => {}
            Msg::MoveTo(v, to) => self.work(Job::Move(v, to)),
            Msg::Went(p) => self.go(Place::of(&p)),
            Msg::Error(e) => self.say(e),
            Msg::Dragged => self.grab = Grab::None,
        }
    }
    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Jump => self.typed.clear(),
            Tick::Nest => self.follow_pointer(),
            Tick::Theirs => self.look_at_theirs(),
            Tick::Toast => {
                self.toast = None;
                self.stale.toast = true;
                self.dirty = true;
            }
            Tick::Reload => self.ask(),
            Tick::Shape => {
                let v = self.entries.clone();
                self.listed(v);
            }
            Tick::Search => self.look_for(),
            Tick::Tip => {
                self.tip = match self.hover {
                    Hover::Spot(n) if self.menu.is_none() => Some(n),
                    _ => None,
                };
                self.stale.tip = true;
                self.dirty = true;
            }
            Tick::About => self.ask_about(),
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
            More::Devices => self.message(Msg::Drives),
            More::Show(_) | More::Heard(_) => {}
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
                    self.hover = self.spots.iter().position(|s| matches!(s.act, Act::Go(Place::Folder(_)) | Act::Tab(_)) && s.r.contains(x, y)).map_or(Hover::None, Hover::Spot);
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
        self.queue.push_back(Next::New(job));
        self.next_job();
    }
    /// Copies run side by side, but whatever comes right after a new name has to wait for it.
    fn next_job(&mut self) {
        loop {
            // A question may be waiting for its answer, and that must not keep other files from being deleted.
            let passes = self.quick_at.elapsed() > Duration::from_millis(1500) && matches!(self.queue.front(), Some(Next::New(Job::Delete(..) | Job::Destroy(..))));
            if self.quick && !passes {
                return;
            }
            let Some(next) = self.queue.pop_front() else { return };
            let of = |u: Undo| match u {
                Undo::Move(v) => Job::Back(v),
                Undo::Remove(v) => Job::Delete(v, false),
                Undo::Restore(v) => Job::Restore(v.into_iter().map(|x| x.0).collect()),
            };
            let (job, way) = match next {
                Next::New(job) => (job, Way::New),
                Next::Undo => match self.undo.pop() {
                    Some(u) => {
                        self.taking = Some(u.clone());
                        (of(u), Way::Undo)
                    }
                    None => continue,
                },
                Next::Redo => match self.redo.pop() {
                    Some(u) => {
                        self.taking = Some(u.clone());
                        (of(u), Way::Redo)
                    }
                    None => continue,
                },
            };
            self.quick = !matches!(job, Job::Copy(..) | Job::Move(..) | Job::Unzip(..));
            self.quick_at = Instant::now();
            self.start_job(job, way);
        }
    }
    fn start_job(&self, job: Job, way: Way) {
        let link = self.link.clone();
        let j = job.clone();
        fileop::start(job, self.win, move |d| link.send(Msg::Done(j, d, way)));
    }
    fn done(&mut self, job: Job, d: Done, way: Way) {
        if let Some(e) = d.error {
            self.say(e);
        }
        // Whatever took the place of something else is better left alone.
        let clean: Vec<(String, String)> = d.made.iter().filter(|m| !m.1.is_empty() && !d.mixed.iter().any(|x| files::same(x, &m.1))).cloned().collect();
        let made: Vec<String> = d.made.iter().map(|m| m.1.clone()).filter(|m| !m.is_empty()).collect();
        let taking = if way == Way::New { None } else { self.taking.take() };
        let undo = match &job {
            Job::Copy(..) | Job::NewFolder(..) | Job::NewFile(..) | Job::Unzip(..) => Some(Undo::Remove(clean.iter().map(|c| c.1.clone()).collect())),
            Job::Move(..) | Job::Rename(..) | Job::Back(..) => Some(Undo::Move(clean.iter().map(|c| (c.1.clone(), c.0.clone())).collect())),
            Job::Delete(_, false) => Some(Undo::Restore(d.made.iter().filter(|m| !m.1.is_empty()).map(|m| (m.1.clone(), m.0.clone())).collect())),
            // They are where they were.
            Job::Restore(_) => match taking {
                Some(Undo::Restore(v)) => Some(Undo::Remove(v.into_iter().map(|x| x.1).collect())),
                _ => None,
            },
            _ => None,
        };
        let empty = |u: &Undo| match u {
            Undo::Move(v) | Undo::Restore(v) => v.is_empty(),
            Undo::Remove(v) => v.is_empty(),
        };
        if let Some(u) = undo.filter(|u| !empty(u)) {
            match way {
                Way::New => {
                    self.redo.clear();
                    self.undo.push(u);
                }
                Way::Undo => self.redo.push(u),
                Way::Redo => self.undo.push(u),
            }
        }
        if let Place::Folder(here) = self.trail.here().clone() {
            let shown = |p: &String| files::parent(p).is_some_and(|p| files::same(&p, &here));
            // From inside an archive one goes to what came out of it.
            if let (Job::Unzip(from, _), Some(to)) = (&job, made.first()) {
                if files::within(&here, from) {
                    return self.go(Place::Folder(to.clone()));
                }
            }
            let new: Vec<String> = made.into_iter().filter(shown).collect();
            if !new.is_empty() && !matches!(job, Job::Delete(..)) {
                self.want = new;
                self.rename = way == Way::New && matches!(job, Job::NewFolder(..) | Job::NewFile(..));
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
        if !matches!(job, Job::Copy(..) | Job::Move(..) | Job::Unzip(..)) {
            self.quick = false;
            self.next_job();
        }
    }
    fn taken(&self) -> Vec<String> {
        self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).map(|e| e.path.clone()).collect()
    }
    /// Nothing is listed until the next answer, and nothing has a place in the window either.
    fn forget(&mut self) {
        self.entries.clear();
        self.sheet = Sheet::default();
        self.heads.clear();
        self.tall.clear();
        self.chosen.clear();
    }
    /// The archive that is chosen, or the one we are in.
    fn archive(&self) -> Option<String> {
        if let [i] = self.chosen.on.iter().copied().collect::<Vec<_>>()[..] {
            return self.entries.get(i).filter(|e| files::packed(&e.ext())).map(|e| e.path.clone());
        }
        let Place::Folder(here) = self.trail.here() else { return None };
        // Only names that end like one are looked at, so this costs nothing in other folders.
        let mut at = Some(here.clone());
        while let Some(p) = at {
            if files::last(&p).rsplit_once('.').is_some_and(|(_, e)| files::packed(&e.to_lowercase())) && std::path::Path::new(&p).is_file() {
                return Some(p);
            }
            at = files::parent(&p);
        }
        None
    }
    pub fn can(&self) -> Can {
        let v: Vec<&Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).collect();
        let some = !v.is_empty();
        let here = self.trail.here();
        // A disk is no file, and what is pinned would be gone from where it really is.
        let away = matches!(here, Place::Folder(p) if places::archive(p));
        let fixed = away || self.found.is_none() && (matches!(here, Place::Pc | Place::Net) || *here == Place::Home && v.iter().any(|e| e.folder));
        let make = matches!(here, Place::Folder(_)) && !away && self.found.is_none() && self.trouble.is_none();
        Can {
            some,
            change: some && !fixed,
            copy: some && (self.found.is_some() || !matches!(here, Place::Pc | Place::Net)),
            share: some && !fixed && v.iter().all(|e| !e.folder),
            unpack: *here != Place::Bin && self.archive().is_some(),
            make,
            clip: clipboard::has_files(),
            count: self.entries.len(),
            on: self.chosen.on.clone(),
        }
    }
    /// Asks for what the pane shows, a moment after the last change.
    fn ask_about(&mut self) {
        if self.manner.preview && self.chosen.on.len() == 1 {
            let new = self.entries.get(self.chosen.at).filter(|e| !e.folder && self.sight.as_ref().is_none_or(|s| s.0 != e.path)).map(|e| e.path.clone());
            if let Some(p) = new {
                (self.sight, self.sight_at, self.sight_rows) = (None, 0.0, (0.0, vec![]));
                let link = self.link.clone();
                fileop::alone(move || {
                    let s = sight::sight(&p);
                    link.send(Msg::Sight(p, s));
                });
            }
        }
        if !self.manner.pane || self.chosen.on.len() != 1 {
            return;
        }
        let Some(p) = self.entries.get(self.chosen.at).map(|e| e.path.clone()).filter(|p| self.about.as_ref().is_none_or(|a| a.0 != *p)) else { return };
        let link = self.link.clone();
        fileop::alone(move || {
            let a = about::about(&p);
            link.send(Msg::About(p, a));
        });
    }
    fn open(&mut self) {
        if self.picker.is_some() {
            return self.open_chosen();
        }
        let bin = *self.trail.here() == Place::Bin;
        let v: Vec<Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).cloned().collect();
        if v.is_empty() {
            return;
        }
        if bin {
            return self.act(Act::Properties, None);
        }
        if let [e] = &v[..] {
            if e.folder || files::packed(&e.ext()) && !packed_away(&e.path) {
                return self.go(Place::Folder(e.path.clone()));
            }
        }
        if let [e] = &v[..] {
            if e.ext() == "search-ms" && self.open_search(&e.path.clone()) {
                return;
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
                let there = e.path.starts_with("::") || packed_away(&e.path);
                if let Err(e) = if there { fileop::open_there(&e.path, win) } else { fileop::open(&e.path, win) } {
                    if e.code() != windows::Win32::Foundation::ERROR_CANCELLED.to_hresult() {
                        link.send(Msg::Error(e.message()));
                    }
                }
            });
        }
    }

    fn act(&mut self, a: Act, at: Option<(i32, i32)>) {
        if self.choosing_act(&a, at) {
            return;
        }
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
            // Only there while a program waits, and done already.
            Act::Accept | Act::Name | Act::NameMenu | Act::Named(_) | Act::WhereMenu | Act::OfKindMenu | Act::OfKind(_) | Act::Organize | Act::ToolsMenu | Act::Help | Act::Fold | Act::Reply(_) => {}
            // Also when it was asked for with the keyboard.
            Act::Delete | Act::Cut | Act::Rename | Act::MoveTo if !bin && !self.can().change => {}
            Act::Copy if !self.can().copy => {}
            Act::NewFolder | Act::NewFile(_) | Act::Paste if !self.can().make => {}
            Act::Back => self.step(false),
            Act::Forward => self.step(true),
            Act::Up => self.up(),
            Act::Go(p) => {
                self.go(p);
            }
            Act::Path => {
                let mut t = TextBox::new(if let Place::Folder(p) = self.trail.here() { p } else { "" });
                t.select_all();
                self.start_edit(What::Path, t);
            }
            Act::CrumbMenu(v) => {
                let items = v.into_iter().map(|(name, path)| Item::row(g::FOLDER, &name, "", Act::Go(Place::Folder(path)))).collect();
                self.open_menu(items, at, false);
            }
            Act::Search => self.start_edit(What::Search, TextBox::new(self.found.as_deref().unwrap_or(""))),
            Act::ViewMenu => {
                let now = self.view();
                let mut m = vec![];
                if self.free() {
                    let all = [
                        (View::Largest, tr("Extra large icons")),
                        (View::Large, tr("Large icons")),
                        (View::Medium, tr("Medium icons")),
                        (View::Small, tr("Small icons")),
                        (View::List, tr("List")),
                        (View::Details, tr("Details")),
                        (View::Tiles, tr("Tiles")),
                        (View::Content, tr("Content")),
                    ];
                    m.extend(all.map(|(v, l)| Item::choice(v == now, l, Act::View(v))));
                    m.push(Item::Line);
                }
                m.push(Item::choice(self.manner.pane, tr("Details pane"), Act::Pane));
                m.push(Item::choice(self.manner.preview, tr("Preview pane"), Act::Preview));
                m.push(Item::Line);
                let h = folder::habits();
                let mut put = |on: bool, label: &str, to: Habits| m.push(Item::choice(on, label, Act::Habit(to)));
                put(h.compact, tr("Compact"), Habits { compact: !h.compact, ..h });
                put(h.boxes, tr("Check boxes"), Habits { boxes: !h.boxes, ..h });
                put(h.endings, tr("File name extensions"), Habits { endings: !h.endings, ..h });
                put(h.hidden, tr("Hidden files"), Habits { hidden: !h.hidden, ..h });
                if h.hidden {
                    put(h.system, tr("Protected system files"), Habits { system: !h.system, ..h });
                }
                self.open_menu(m, at, false);
            }
            Act::SortMenu => self.sort_menu(false, at),
            Act::SortAll => self.sort_menu(true, at),
            Act::GroupMenu => self.group_menu(at),
            Act::KinMenu | Act::WhenMenu | Act::BigMenu | Act::ReachMenu => self.sieve_menu(&a, at),
            Act::Kin(k) => self.sift(|s| s.kin = k),
            Act::When(w) => self.sift(|s| s.when = w),
            Act::Big(b) => self.sift(|s| s.big = b),
            // Taking it off takes off all that is in this menu.
            Act::Reach(Reach::Below) => self.sift(|s| (s.reach, s.contents, s.packed) = (Reach::Below, false, false)),
            Act::Reach(r) => self.sift(|s| s.reach = r),
            Act::Contents(on) => self.sift(|s| s.contents = on),
            Act::Packed(on) => self.sift(|s| s.packed = on),
            Act::Days(month, from) => self.days_menu(month, from),
            Act::Day(None, d) => self.days_menu(d, Some(d)),
            Act::Day(Some(a), b) => {
                let (a, b) = if a > b { (b, a) } else { (a, b) };
                self.sift(|s| s.when = Some(When::Between(a, b)));
            }
            Act::Recents => self.recent_menu(at),
            Act::Seek(q) => {
                self.start_edit(What::Search, TextBox::new(&q));
                self.look_for();
            }
            Act::SaveSeek => self.save_search(),
            Act::OpenSeek(p) => drop(self.open_search(&p)),
            Act::ForgetSeeks => {
                self.manner.searches.clear();
                self.relay();
                self.keep();
            }
            Act::Unseek => self.moved(),
            Act::PhotoMenu => {
                let now = self.manner.photos;
                let m = [(None, tr("Everything")), (Some(true), tr("Pictures")), (Some(false), tr("Videos"))].map(|(p, l)| Item::choice(now == p, l, Act::Photos(p)));
                self.open_menu(m.into(), at, false);
            }
            Act::Photos(p) => {
                self.manner.photos = p;
                self.keep();
                self.moved();
            }
            Act::AlbumMenu => self.album_menu(at),
            Act::Album(p) => {
                self.album = p;
                self.moved();
            }
            Act::AddAlbum => {
                let (link, from) = (self.link.clone(), folder::pictures());
                fileop::alone(move || {
                    if let Some(p) = fileop::choose_folder(win, &from) {
                        link.send(Msg::Album(p));
                    }
                });
            }
            Act::DropAlbum(p) => {
                let mut v = self.albums();
                v.retain(|a| !files::same(a, &p));
                self.set_albums(v);
            }
            Act::Size => {}
            Act::Bigger(on) => {
                self.set_photo(self.photo_part() + if on { 0.125 } else { -0.125 });
                self.keep();
            }
            Act::Shift(by, left) => self.change_columns(|m| m.shift_column(by, left)),
            Act::Fit(by) => self.fit(by),
            Act::Whole => {
                if self.chosen.on.len() == self.entries.len() {
                    self.chosen.clear();
                } else {
                    self.chosen.all(self.entries.len());
                }
                self.dirty = true;
            }
            Act::RestoreAll => self.restore_all(),
            Act::Map | Act::Unmap | Act::UnmapOne(_) => self.drives(a),
            Act::NewMenu => {
                let mut m = vec![Item::row(glyph::NEW_FOLDER, tr("Folder"), "Ctrl+Shift+N", Act::NewFolder), Item::Line];
                m.extend(self.kinds.iter().map(|(ext, name)| Item::row(g::FILE, name, "", Act::NewFile(ext.clone()))));
                self.open_menu(m, at, false);
            }
            Act::RestMenu => {
                let mut m = vec![];
                if !self.undo.is_empty() {
                    m.push(Item::row(glyph::UNDO, tr("Undo"), "Ctrl+Z", Act::Undo));
                }
                if !self.redo.is_empty() {
                    m.push(Item::row(glyph::REDO, tr("Redo"), "Ctrl+Y", Act::Redo));
                }
                if !m.is_empty() {
                    m.push(Item::Line);
                }
                if self.found.is_some() {
                    m.extend([Item::row(g::ADD, tr("Save this search"), "", Act::SaveSeek), Item::Line]);
                }
                if !self.entries.is_empty() {
                    m.extend([Item::row(glyph::SELECT, tr("Select all"), "Ctrl+A", Act::All), Item::row(glyph::SELECT, tr("Invert selection"), "", Act::TurnRound), Item::Line]);
                }
                if matches!(self.trail.here(), Place::Pc | Place::Net) {
                    m.extend(Self::drive_rows());
                    m.push(Item::Line);
                }
                m.push(Item::row(glyph::NEW_WINDOW, tr("New window"), "Ctrl+N", Act::NewWindow));
                if matches!(self.trail.here(), Place::Folder(_)) {
                    m.extend([
                        Item::row(glyph::TERMINAL, tr("Open in Terminal"), "", Act::Terminal),
                        Item::row(g::COPY, tr("Copy as path"), "Ctrl+Shift+C", Act::CopyPath),
                        Item::Line,
                        Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties),
                    ]);
                }
                self.open_menu(m, at, false);
            }
            Act::Tab(n) => self.switch(n),
            Act::NewTab => self.new_tab(Place::Home, true),
            Act::CloseTab(n) => self.close_tab(n),
            Act::CloseOthers(n) => self.close_others(n),
            Act::Beside(v) => {
                for p in v.into_iter().rev() {
                    self.new_tab(Place::of(&p), false);
                }
            }
            Act::Window(p) => new_window(p.path()),
            Act::Unfold(p) => self.unfold(p),
            Act::Edge(_) => {}
            Act::Column(by) => self.change_columns(|m| m.turn_column(by)),
            Act::Group(by) => self.group_by(by),
            Act::NewFile(ext) => {
                if let Place::Folder(to) = self.trail.here().clone() {
                    self.work(Job::NewFile(to, ext));
                }
            }
            Act::Pane => {
                self.manner.pane = !self.manner.pane;
                self.stale.pane = true;
                self.relay();
                self.ask_about();
                self.keep();
            }
            Act::Preview => {
                self.manner.preview = !self.manner.preview;
                self.stale.pane = true;
                self.relay();
                self.ask_about();
                self.keep();
            }
            Act::Pin(p, on) => {
                let link = self.link.clone();
                fileop::alone(move || match places::pin(&p, on) {
                    Ok(()) => link.send(Msg::Places(folder::places())),
                    Err(e) => link.send(Msg::Error(e.message())),
                });
            }
            Act::Zip => self.zip(v),
            Act::Unpack => {
                let Some(from) = self.archive() else { return };
                let Some(dir) = files::parent(&from) else { return };
                let name: String = files::last(&from).chars().take(files::stem(files::last(&from), false)).collect();
                let name = files::free_name(name.trim_end(), |n| std::path::Path::new(&files::join(&dir, n)).exists());
                self.work(Job::Unzip(from, files::join(&dir, &name)));
            }
            Act::Stop => self.stop.store(true, SeqCst),
            Act::Terminal => {
                let dir = match (&v[..], self.trail.here()) {
                    ([one], _) if std::path::Path::new(one).is_dir() => one.clone(),
                    (_, Place::Folder(p)) => p.clone(),
                    _ => folder::profile(),
                };
                // A path that ends with a backslash would swallow the quotation mark.
                let dir = if dir.ends_with('\\') { dir + "." } else { dir };
                fileop::alone(move || {
                    if !util::run("wt.exe", &format!("-d \"{dir}\""), false) {
                        util::run("powershell.exe", &format!("-NoExit -Command Set-Location -LiteralPath '{}'", dir.replace('\'', "''")), false);
                    }
                });
            }
            Act::Admin => {
                if let Some(p) = v.into_iter().next() {
                    later(move || tell(fileop::as_admin(&p, win)));
                }
            }
            Act::Eject(p) => later(move || tell(fileop::eject(&p, win))),
            Act::Reveal => {
                if let Some(p) = v.into_iter().next() {
                    if let Some(dir) = files::parent(&p) {
                        self.want = vec![p];
                        self.go(Place::Folder(dir));
                    }
                }
            }
            Act::Habit(h) => {
                if h.system && !self.habits.system {
                    self.say(tr("Windows needs these files. Without them it may not start.").into());
                }
                self.set_habits(h);
            }
            Act::All => {
                self.chosen.all(self.entries.len());
                self.dirty = true;
            }
            Act::TurnRound => {
                self.chosen.turn_round(self.entries.len());
                self.dirty = true;
            }
            Act::Minimize => unsafe {
                let _ = ShowWindow(util::hwnd(win), SW_MINIMIZE);
            },
            Act::Maximize => unsafe {
                let _ = ShowWindow(util::hwnd(win), if self.zoomed { SW_RESTORE } else { SW_MAXIMIZE });
            },
            Act::Close => self.quit = true,
            Act::View(_) if !self.free() => {}
            Act::View(v) => {
                if self.found.is_some() {
                    self.manner.sought = Some(v);
                } else {
                    (self.manner.view, self.manner.list) = (Some(v), v == View::Details);
                    self.keep_way();
                }
                self.relay();
                self.look_closer();
                if !self.chosen.on.is_empty() {
                    self.show(self.chosen.at);
                }
                self.keep();
            }
            Act::Sort(_) if !self.free() => {}
            Act::Sort(by) => self.sort_by(by),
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
                        if !wallpaper::set_all(&p) {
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
                if self.no_extras {
                    // Not for a pointer that only passes by.
                    if !self.nested {
                        self.windows_menu();
                    }
                } else if self.pages.is_empty() {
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
            Act::NewWindow => new_window(self.trail.here().path()),
            Act::Undo => {
                self.queue.push_back(Next::Undo);
                self.next_job();
            }
            Act::Redo => {
                self.queue.push_back(Next::Redo);
                self.next_job();
            }
            Act::Refresh => {
                self.pics.clear();
                self.asked.clear();
                self.find_places();
                if self.found.is_some() {
                    self.look_again();
                } else {
                    self.ask();
                }
            }
        }
    }

    /// These into an archive beside them. It takes the name of what is in it.
    fn zip(&mut self, v: Vec<String>) {
        let Some(first) = v.first().filter(|_| self.packing.is_none()) else { return };
        let Some(dir) = files::parent(first) else { return };
        let one = files::last(first);
        let base: String = one.chars().take(files::stem(one, std::path::Path::new(first).is_dir())).collect();
        let name = files::free_name(&base, |n| std::path::Path::new(&files::join(&dir, &format!("{n}.zip"))).exists()) + ".zip";
        let to = files::join(&dir, &name);
        self.packing = Some((name, 0.0));
        self.stop = Default::default();
        let (link, stop) = (self.link.clone(), self.stop.clone());
        util::thread("zip", move || {
            let mut said = Instant::now();
            let r = pack::pack(&v, &to, |part| {
                if said.elapsed() > Duration::from_millis(120) {
                    said = Instant::now();
                    link.send(Msg::Packing(part));
                }
                !stop.load(SeqCst)
            });
            // Whoever stopped it knows.
            link.send(Msg::Packed(r.map(|_| to).map_err(|e| if e.kind() == std::io::ErrorKind::Interrupted { String::new() } else { e.to_string() })));
        });
        self.relay();
    }

    // ---- Menus

    fn open_menu(&mut self, mut items: Vec<Item>, at: Option<(i32, i32)>, centred: bool) {
        if self.picker.is_some() {
            // It has no tabs, and there is only one of it.
            items.retain(|i| !matches!(i, Item::Row { act: Act::NewTab | Act::NewWindow | Act::Window(_) | Act::Beside(_), .. }));
        }
        let (x, y) = at.unwrap_or_else(dnd::pointer);
        let mut place = if centred { At::Middle(x, y) } else { At::Point(x, y) };
        match self.menu.take_if(|_| std::mem::take(&mut self.nested)) {
            Some(mut m) => {
                m.leads = m.leads.or(m.at);
                if let Some(n) = m.leads {
                    place = m.next_to(n);
                }
                self.under.push(m);
            }
            None => self.close_menu(),
        }
        self.menu = Menu::open(&self.gfx, self.win, items, place, &self.style, &self.pal, self.motion, self.k).ok();
        if self.menu.is_none() {
            self.close_menu();
        }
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
        self.cancel(Tick::Nest);
        self.nested = false;
        for m in self.menu.take().into_iter().chain(self.under.drain(..)) {
            m.close();
            self.dirty = true;
        }
    }
    /// Close what came out of the menu at `level`, which then is the last one again.
    fn close_above(&mut self, level: usize) {
        while self.under.len() > level {
            let last = self.under.pop();
            if let Some(m) = std::mem::replace(&mut self.menu, last) {
                m.close();
            }
            self.want_extras = false;
            self.dirty = true;
        }
        if let Some(m) = &mut self.menu {
            m.leads = None;
        }
    }
    fn menu_at(&mut self, level: usize) -> Option<&mut Menu> {
        if level < self.under.len() {
            self.under.get_mut(level)
        } else {
            self.menu.as_mut()
        }
    }
    /// The open menu under the pointer and what it points at there. The last one is in front.
    fn menu_under(&self, x: i32, y: i32) -> Option<(usize, Option<usize>)> {
        let all = self.under.iter().chain(&self.menu).enumerate();
        all.filter(|(_, m)| m.holds(x, y)).last().map(|(level, m)| (level, m.under(x, y)))
    }
    /// The pointer has rested on a row: its menu opens, and that of another row closes.
    fn follow_pointer(&mut self) {
        let (x, y) = self.rests;
        let Some((level, Some(n))) = self.menu_under(x, y) else { return };
        let Some(m) = self.menu_at(level) else { return };
        if m.leads == Some(n) {
            return;
        }
        let on = m.leads_on(n);
        self.close_above(level);
        if on {
            self.lead_on(n);
        }
    }
    /// Open the menu that a row of the last one leads to.
    fn lead_on(&mut self, n: usize) {
        self.cancel(Tick::Nest);
        let (motion, pal) = (self.motion, self.pal);
        let Some(m) = &mut self.menu else { return };
        let _ = m.point(Some(n), motion).and_then(|_| m.paint(&pal));
        let act = m.spots[n].1.clone();
        self.nested = true;
        self.act(act, Some(dnd::pointer()));
        self.nested = false;
    }
    fn windows_menu(&mut self) {
        self.close_menu();
        let ((x, y, v), win, link) = (self.extras_at.clone(), self.win, self.link.clone());
        // Better the menu of Windows than none.
        later(move || {
            if let Err(e) = fileop::everything(&v, win, x, y) {
                link.send(Msg::Error(e.message()));
            }
        });
    }
    fn item_menu(&mut self, at: Option<(i32, i32)>) {
        let v: Vec<&Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).collect();
        let Some(first) = v.first() else { return self.space_menu(at) };
        if *self.trail.here() == Place::Bin {
            let m = vec![
                Item::row(glyph::UNDO, tr("Restore"), "", Act::Restore),
                Item::Line,
                Item::row(g::DELETE, tr("Delete"), "Del", Act::Delete),
                Item::Line,
                Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties),
            ];
            return self.open_menu(m, at, false);
        }
        let one = v.len() == 1;
        let here = self.trail.here().clone();
        let folders: Vec<String> = v.iter().filter(|e| e.folder).map(|e| e.path.clone()).collect();
        let only_folders = folders.len() == v.len();
        let beside = Item::row(g::ADD, tr("Open in new tab"), "", Act::Beside(folders.clone()));
        let window = Item::row(glyph::NEW_WINDOW, tr("Open in new window"), "", Act::Window(Place::of(&first.path)));
        let pin = || {
            let on = self.places.home.iter().any(|p| files::same(&p.0, &first.path));
            if on {
                Item::row(g::UNPIN, tr("Unpin from Quick access"), "", Act::Pin(first.path.clone(), false))
            } else {
                Item::row(g::PIN, tr("Pin to Quick access"), "", Act::Pin(first.path.clone(), true))
            }
        };
        if matches!(here, Place::Pc | Place::Net) && self.found.is_none() {
            let mut m = vec![Item::row(glyph::OPEN, tr("Open"), "Enter", Act::Open)];
            if only_folders {
                m.push(beside);
                if one {
                    m.extend([window, pin()]);
                }
            }
            if one && folder::removable(&first.path) {
                m.push(Item::row(glyph::EJECT, tr("Eject"), "", Act::Eject(first.path.clone())));
            }
            if one && folder::mapped(&first.path) {
                m.push(Item::row(g::CLOSE, tr("Disconnect"), "", Act::UnmapOne(first.path.clone())));
            }
            // Formatting and the like are under the last one.
            m.extend([Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties), Item::Line, Item::row(g::MORE, tr("Show more options"), menu::MORE, Act::More)]);
            self.open_menu(m, at, false);
            return self.ask_extras(at);
        }
        let can = self.can();
        let program = one && matches!(first.ext().as_str(), "exe" | "bat" | "cmd" | "msi");
        let packed = one && files::packed(&first.ext());
        let elsewhere = one && (matches!(here, Place::Home | Place::Gallery) || self.found.is_some());
        let picture = v.iter().all(|e| matches!(e.ext().as_str(), "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tif" | "tiff" | "webp" | "heic"));
        let mut icons = vec![(g::COPY, tr("Copy"), Act::Copy)];
        if can.change {
            icons.insert(0, (glyph::CUT, tr("Cut"), Act::Cut));
            icons.push((glyph::RENAME, tr("Rename"), Act::Rename));
        }
        if v.iter().all(|e| !e.folder) {
            icons.push((glyph::SHARE, tr("Share"), Act::Share));
        }
        if can.change {
            icons.push((g::DELETE, tr("Delete"), Act::Delete));
        }
        let mut m = vec![Item::Icons(icons), Item::row(glyph::OPEN, tr("Open"), "Enter", Act::Open)];
        if only_folders {
            m.push(beside);
            if one {
                m.extend([window, pin()]);
            }
        }
        // The order is that of Windows, and what only I have comes after it.
        if program {
            m.push(Item::row(g::SHIELD, tr("Run as administrator"), "", Act::Admin));
        }
        if one && !first.folder && !packed_away(&first.path) {
            m.push(Item::row(glyph::OPEN_WITH, tr("Open with"), "", Act::OpenWith));
        }
        if elsewhere {
            m.push(Item::row(g::FOLDER, tr("Open file location"), "", Act::Reveal));
        }
        if picture && one {
            m.push(Item::row(g::BRUSH, tr("Set as desktop background"), "", Act::Wallpaper));
        }
        if packed {
            m.push(Item::row(glyph::ZIP, tr("Extract All"), "", Act::Unpack));
        } else if can.change {
            m.push(Item::row(glyph::ZIP, tr("Compress to ZIP file"), "", Act::Zip));
        }
        m.extend([Item::row(g::COPY, tr("Copy as path"), "Ctrl+Shift+C", Act::CopyPath), Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties), Item::Line]);
        if one && first.folder {
            m.push(Item::row(glyph::TERMINAL, tr("Open in Terminal"), "", Act::Terminal));
        }
        if picture {
            m.push(Item::row(g::EDIT, tr("Edit in Paint"), "", Act::Paint));
        }
        if can.change {
            m.push(Item::row(glyph::MOVE, tr("Move to folder"), "", Act::MoveTo));
        }
        if !matches!(m.last(), Some(Item::Line)) {
            m.push(Item::Line);
        }
        m.push(Item::row(g::MORE, tr("Show more options"), menu::MORE, Act::More));
        self.open_menu(m, at, false);
        self.ask_extras(at);
    }
    /// Before anybody asks for it, so that it is there by then.
    fn ask_extras(&mut self, at: Option<(i32, i32)>) {
        let mut v: Vec<String> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).map(|e| e.path.clone()).collect();
        let dir = match self.trail.here() {
            Place::Folder(dir) => dir.clone(),
            Place::Home | Place::Pc | Place::Net | Place::Gallery => String::new(),
            Place::Bin => return,
        };
        if v.is_empty() && dir.is_empty() {
            return;
        }
        let of = if v.is_empty() { Of::Space(dir.clone()) } else { Of::Things(v.clone()) };
        if v.is_empty() {
            v.push(dir);
        }
        let (x, y) = at.unwrap_or_else(dnd::pointer);
        self.extras_at = (x, y, v);
        self.pages.clear();
        (self.want_extras, self.no_extras) = (false, false);
        self.extras_no += 1;
        let (link, no) = (self.link.clone(), self.extras_no);
        self.extras = Some(extras::ask(of, move |p| link.send(Msg::Extras(no, p))));
    }
    fn extras_menu(&mut self, page: u16) {
        let Some(p) = self.pages.get(page as usize) else { return };
        let mut m: Vec<Item> = p
            .rows
            .iter()
            .map(|r| match r {
                None => Item::Line,
                Some(r) => Item::Row {
                    glyph: r.checked.then_some(g::CHECK),
                    pic: r.icon.as_ref().map(|(w, h, b)| Bitmap::new(*w, *h, b.clone())),
                    label: r.name.clone(),
                    key: if r.page.is_some() { menu::MORE } else { "" },
                    act: r.page.map_or(Act::Extra(r.id), Act::Extras),
                },
            })
            .collect();
        if m.is_empty() {
            m.push(Item::Row { glyph: None, pic: None, label: tr("Nothing found").into(), key: "", act: Act::None });
        }
        let at = (self.extras_at.0, self.extras_at.1);
        self.open_menu(m, Some(at), false);
    }
    /// How things are shown, at the top as in Windows.
    fn view_rows(&self) -> [Item; 3] {
        [
            Item::row(view::view_glyph(self.view()), tr("View"), menu::MORE, Act::ViewMenu),
            Item::row(glyph::SORT, tr("Sort by"), menu::MORE, Act::SortMenu),
            Item::row(glyph::GROUP, tr("Group by"), menu::MORE, Act::GroupMenu),
        ]
    }
    fn space_menu(&mut self, at: Option<(i32, i32)>) {
        let mut m = vec![];
        if *self.trail.here() == Place::Bin {
            m.extend(self.view_rows());
            m.push(Item::row(g::REFRESH, tr("Refresh"), "F5", Act::Refresh));
            if !self.entries.is_empty() {
                m.extend([Item::Line, Item::row(g::DELETE, tr("Empty Recycle Bin"), "", Act::EmptyBin), Item::row(glyph::UNDO, tr("Restore all"), "", Act::RestoreAll)]);
            }
            return self.open_menu(m, at, false);
        }
        if !matches!(self.trail.here(), Place::Folder(_)) {
            match self.trail.here() {
                Place::Gallery => m.extend([Item::row(g::ADD, tr("Add a folder"), "", Act::AddAlbum), Item::Line]),
                Place::Pc | Place::Net => {
                    m.extend(Self::drive_rows());
                    m.push(Item::Line);
                }
                _ => {}
            }
            m.push(Item::row(g::REFRESH, tr("Refresh"), "F5", Act::Refresh));
            m.push(Item::row(glyph::NEW_WINDOW, tr("New window"), "Ctrl+N", Act::NewWindow));
            return self.open_menu(m, at, false);
        }
        m.extend(self.view_rows());
        if !self.undo.is_empty() {
            m.push(Item::row(glyph::UNDO, tr("Undo"), "Ctrl+Z", Act::Undo));
        }
        m.extend([Item::row(g::REFRESH, tr("Refresh"), "F5", Act::Refresh), Item::Line]);
        if self.can().make {
            if clipboard::has_files() {
                m.push(Item::row(g::PASTE, tr("Paste"), "Ctrl+V", Act::Paste));
            }
            m.push(Item::row(glyph::NEW, tr("New"), menu::MORE, Act::NewMenu));
        }
        m.extend([
            Item::row(g::COPY, tr("Copy as path"), "Ctrl+Shift+C", Act::CopyPath),
            Item::row(g::INFO, tr("Properties"), "Alt+Enter", Act::Properties),
            Item::Line,
            Item::row(glyph::TERMINAL, tr("Open in Terminal"), "", Act::Terminal),
            Item::Line,
            Item::row(g::MORE, tr("Show more options"), menu::MORE, Act::More),
        ]);
        self.open_menu(m, at, false);
        self.ask_extras(at);
    }
    fn choose(&mut self, n: usize) {
        let Some(m) = &self.menu else { return };
        let act = m.spots.get(n).map(|s| s.1.clone());
        if m.leads_on(n) {
            if act == Some(Act::More) && self.no_extras {
                return self.windows_menu();
            }
            return self.lead_on(n);
        }
        let at = dnd::pointer();
        self.close_menu();
        if let Some(a) = act {
            self.act(a, Some(at));
        }
        // Nobody is choosing any more, so whoever waits for it can go.
        self.extras = None;
    }

    // ---- Typing

    fn start_edit(&mut self, what: What, t: TextBox) {
        self.stop_edit(true);
        self.dismiss_menu();
        if what == What::Search {
            self.kept = seek::any_kept();
        }
        self.edit = Some(Edit { what, t, from: 0.0 });
        self.focus = None;
        self.paints += matches!(what, What::Rename(_)) as u64;
        self.relay();
    }
    fn start_rename(&mut self) {
        let i = self.chosen.at;
        let i = if self.chosen.has(i) { i } else { self.chosen.on.first().copied().unwrap_or(0) };
        if !self.can().change || *self.trail.here() == Place::Bin {
            return;
        }
        self.chosen.at = i;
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
        if let Some(p) = self.picker.as_mut().filter(|_| e.what == What::Name) {
            p.name = e.t.text.clone();
        }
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
                if self.chosen.on.len() > 1 && self.chosen.has(i) {
                    // All of them get this name and a number, the one that was typed on first.
                    let mut order = vec![i];
                    order.extend(self.chosen.on.iter().filter(|n| **n != i));
                    let v: Vec<&Entry> = order.iter().filter_map(|n| self.entries.get(*n)).collect();
                    let names: Vec<(String, bool)> = v.iter().map(|e| (e.name.clone(), e.folder)).collect();
                    let new = files::numbered(&name, old.folder, &names, |n| std::path::Path::new(&files::join(&dir, n)).exists());
                    let pairs = v.iter().zip(new).filter_map(|(e, n)| Some((e.path.clone(), files::join(&files::parent(&e.path)?, &n)))).collect();
                    return self.work(Job::Back(pairs));
                }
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
    fn typing(&mut self) {
        self.stale.field = true;
        self.dirty = true;
        match self.edit.as_ref().map(|e| e.what) {
            Some(What::Search) => self.after(Tick::Search, 180),
            Some(What::Name) => self.typed_name(),
            _ => {}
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
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                if !s.is_empty() {
                    // What could not be copied stays where it is.
                    if clipboard::write(win, &clipboard::Clip::Text(s)) && k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V | VK_INSERT if ctrl || shift && k == VK_INSERT => {
                if let Some(s) = clipboard::read_text(win) {
                    t.insert(s.lines().next().unwrap_or(""));
                }
            }
            VK_ESCAPE if what == What::Name => {
                self.quit = true;
                return true;
            }
            VK_RETURN if what == What::Name => {
                self.accept();
                return true;
            }
            VK_TAB if what == What::Name => {
                self.leave_name(shift);
                return true;
            }
            VK_DOWN if what == What::Name => {
                let r = self.name_rect();
                let (ox, oy, ..) = frame::client(self.win);
                let at = (ox + (r.x * self.k) as i32, oy + ((r.bottom() + 6.0) * self.k) as i32);
                self.act(Act::NameMenu, Some(at));
                return true;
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
                        if let Some(q) = self.found.clone().filter(|q| !q.is_empty()) {
                            self.manner.remember(&q);
                            self.keep();
                        }
                        self.stop_edit(false);
                        if !self.entries.is_empty() {
                            self.chosen.only(0);
                        }
                    }
                    What::Rename(_) | What::Name => self.stop_edit(true),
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
        if !matches!(Place::of(&p), Place::Folder(_)) {
            return self.go(Place::of(&p));
        }
        // This can take a while on a network.
        let (link, win) = (self.link.clone(), self.win);
        fileop::alone(move || {
            let at = std::path::Path::new(&p);
            if at.is_dir() || places::archive(&p) || p.starts_with(r"\\") && !p.trim_end_matches('\\').trim_start_matches('\\').contains('\\') {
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
            Ev::Move(_, x, y) => self.moves(x, y),
            Ev::Leave(_) => {
                if self.grab == Grab::None && self.hover != Hover::None {
                    self.hover = Hover::None;
                    self.dirty = true;
                }
            }
            Ev::Press(_, b, x, y) => self.press(b, x, y),
            Ev::Release(_, b, x, y) => self.release(b, x, y),
            Ev::Lost => {
                if matches!(self.grab, Grab::Band(..) | Grab::Bar(_) | Grab::Text | Grab::Tab(_) | Grab::Edge(..) | Grab::Size) && !win::captured() {
                    self.let_go();
                }
            }
            Ev::Wheel(_, turn, x, y) => {
                if self.questioned() {
                    return;
                }
                let d = turn.delta;
                if let Some((level, _)) = self.menu_under(x, y) {
                    let (motion, k) = (self.motion, self.k);
                    if self.menu_at(level).is_some_and(|m| m.scroll(-d as f32 * 0.9 * k, motion) == Ok(true)) {
                        // What was open next to a row has lost it.
                        self.close_above(level);
                        self.moves(x, y);
                        self.dirty = true;
                    }
                    return;
                }
                self.dismiss_menu();
                if win::held(VK_CONTROL) && self.in_gallery() {
                    return self.act(Act::Bigger(d > 0), None);
                }
                if win::held(VK_CONTROL) {
                    return self.act(Act::View(self.view().next(d > 0)), None);
                }
                let (x, y) = self.unit_at(x, y);
                let by = -d as f32 * 0.9;
                if x < self.area().x {
                    let to = (self.side_scroll + by).clamp(0.0, (self.side_total - self.side_high()).max(0.0));
                    if to != self.side_scroll {
                        self.side_scroll = to;
                        self.relay();
                    }
                    return;
                }
                if self.manner.preview && x > self.area().right() {
                    let to = (self.sight_at + by).clamp(0.0, self.sight_most());
                    if to != self.sight_at {
                        self.sight_at = to;
                        self.stale.pane = true;
                        self.dirty = true;
                    }
                    return;
                }
                self.scroll_to(self.scroll.target() + by, d.abs() >= 60);
                self.hover = self.hover_at(x, y);
            }
            Ev::Active(_, on) => {
                let now = folder::habits();
                if on && now != self.habits {
                    // Changed in another window, or in one of Windows.
                    self.habits = now;
                    self.tree.clear();
                    if self.found.is_none() {
                        self.ask();
                    }
                    self.paints += 1;
                    self.relay();
                }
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
            let deep = self.under.len();
            let on = m.at.filter(|n| m.leads_on(*n));
            let step = match k {
                VK_UP => (0, -1),
                VK_DOWN | VK_TAB => (0, 1),
                VK_LEFT | VK_ESCAPE if deep > 0 => return self.close_above(deep - 1),
                VK_RIGHT | VK_RETURN | VK_SPACE if on.is_some() => {
                    self.choose(on.unwrap_or_default());
                    // Whoever uses the keys goes on with them.
                    if let Some(m) = self.menu.as_mut().filter(|_| self.under.len() > deep) {
                        let _ = m.point(Some(0), self.motion).and_then(|_| m.paint(&self.pal));
                    }
                    return;
                }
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
            let _ = m.point(Some(to), self.motion).and_then(|_| m.reveal(to, self.motion)).and_then(|_| m.paint(&self.pal));
            self.dirty = true;
            return;
        }
        if self.choosing_key(k, ctrl, alt) {
            return;
        }
        if self.edit.is_some() && !alt && self.edit_key(k, ctrl, shift) {
            return;
        }
        let named = matches!(k, VK_F3 | VK_F4) && self.edit.as_ref().is_some_and(|e| e.what == What::Name);
        if self.edit.is_some() && !ctrl && !alt && !named && !matches!(k, VK_F2 | VK_F5 | VK_ESCAPE) {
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
            VK_W if ctrl => Act::CloseTab(self.tab),
            VK_T if ctrl => Act::NewTab,
            VK_TAB if ctrl => Act::Tab((self.tab + if shift { self.tabs.len() - 1 } else { 1 }) % self.tabs.len()),
            VIRTUAL_KEY(0x31..=0x38) if ctrl && shift => {
                let all = [View::Largest, View::Large, View::Medium, View::Small, View::List, View::Details, View::Tiles, View::Content];
                Act::View(all[(k.0 - VK_1.0) as usize])
            }
            // The last one, however many there are.
            VK_9 if ctrl => Act::Tab(self.tabs.len() - 1),
            VIRTUAL_KEY(0x31..=0x38) if ctrl => Act::Tab((k.0 - VK_1.0) as usize),
            VK_Y if ctrl => Act::Redo,
            VK_P if alt && shift => Act::Pane,
            VK_P if alt => Act::Preview,
            VK_C if ctrl && shift => Act::CopyPath,
            VK_C | VK_INSERT if ctrl => Act::Copy,
            VK_X if ctrl => Act::Cut,
            VK_V if ctrl => Act::Paste,
            VK_INSERT if shift => Act::Paste,
            VK_Z if ctrl => Act::Undo,
            VK_R if ctrl => Act::Refresh,
            VK_F5 => Act::Refresh,
            VK_F2 => Act::Rename,
            VK_DELETE if shift && *self.trail.here() != Place::Bin => {
                let v = self.taken();
                if self.can().change {
                    self.work(Job::Delete(v, true));
                }
                return;
            }
            VK_DELETE => Act::Delete,
            VK_D if ctrl => Act::Delete,
            _ => Act::None,
        };
        if act != Act::None {
            let at = self.focus_point();
            return self.act(act, Some(at));
        }
        let n = self.entries.len();
        let at = self.chosen.at.min(n.saturating_sub(1));
        let cols = self.sheet.cols.max(1);
        let page = (self.area().h / self.sheet.rows.first().map_or(40.0, |r| r.1 + 2.0)).max(1.0) as isize;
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
                if self.picker.is_some() {
                    self.quit = true;
                    return;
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
                if self.focus.and_then(|f| self.spots.get(f)).is_some_and(|s| s.act == Act::Name) {
                    return self.edit_name();
                }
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
            VK_RETURN if self.picker.is_some() && self.chosen.on.is_empty() => return self.accept(),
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
            VK_UP => self.sheet.step(at, -1),
            VK_DOWN => self.sheet.step(at, 1),
            VK_HOME => 0,
            VK_END => n - 1,
            VK_PRIOR => self.sheet.step(at, -page),
            VK_NEXT => self.sheet.step(at, page),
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
        if self.questioned() {
            return self.spots.iter().take(2).position(|s| s.r.contains(x, y)).map_or(Hover::None, Hover::Spot);
        }
        let side = self.side_top()..self.side_top() + self.side_high();
        match self.spots.iter().enumerate().position(|(n, s)| s.r.contains(x, y) && !self.area().contains(x, y) && (side.contains(&y) || n < self.side_from)) {
            Some(n) => Hover::Spot(n),
            None => self.item_at(x, y).map_or(Hover::None, Hover::Item),
        }
    }
    fn on_field(&self, x: f32, y: f32) -> bool {
        let Some(e) = &self.edit else { return false };
        let r = self.field_rect();
        let a = self.area();
        let r = if matches!(e.what, What::Rename(_)) { r.offset(a.x, a.y - self.scroll.value(Instant::now())) } else { r };
        // The cross at its end is a button.
        r.contains(x, y) && !self.spots.iter().any(|s| s.act == Act::Unseek && s.r.contains(x, y))
    }
    fn caret_to(&mut self, x: f32, select: bool) {
        let r = self.field_rect();
        let left = if matches!(self.edit.as_ref().map(|e| e.what), Some(What::Rename(_))) { self.area().x } else { 0.0 };
        let sh = self.gfx.shared.clone();
        if let Some(e) = &mut self.edit {
            let at = sh.char_at(&e.t.text, 13.0, 400, x - left - r.x - 12.0 + e.from, false);
            e.t.place(at, select);
        }
        self.stale.field = true;
        self.dirty = true;
    }

    fn moves(&mut self, x: i32, y: i32) {
        if self.menu.is_some() {
            self.rests = (x, y);
            let here = self.menu_under(x, y);
            let (motion, pal) = (self.motion, self.pal);
            let mut news = false;
            for (level, m) in self.under.iter_mut().chain(&mut self.menu).enumerate() {
                // Where the pointer is not, the row whose menu is open stays marked.
                let at = here.filter(|h| h.0 == level).and_then(|h| h.1).or(m.leads);
                if m.point(at, motion) == Ok(true) {
                    let _ = m.paint(&pal);
                    news |= here.is_some_and(|h| h.0 == level);
                }
            }
            // On the way to a menu the pointer may pass other rows, so nothing opens or closes at once.
            if news {
                self.after(Tick::Nest, 220);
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
            Grab::Size => self.set_photo((ux - self.slide.x - 7.0) / (self.slide.w - 14.0)),
            Grab::Spot(_) => {}
            Grab::Tab(n) => {
                let to = self.spots.iter().find_map(|s| match s.act {
                    Act::Tab(m) if m != n && ux >= s.r.x && ux < s.r.right() => Some((m, s.r)),
                    _ => None,
                });
                let mine = self.spots.iter().find(|s| s.act == Act::Tab(n)).map_or(0.0, |s| s.r.w);
                // Not before it would stay there, or two of different widths would change places forever.
                if let Some((m, _)) = to.filter(|(m, r)| if *m > n { ux > r.right() - mine } else { ux < r.x + mine }) {
                    self.swap_tabs(n, m);
                    self.grab = Grab::Tab(m);
                }
            }
            Grab::Edge(by, from) => {
                let w = self.columns(self.area().w - 30.0).0;
                let all = self.columns(self.area().w - 30.0).1.iter().map(|c| c.1).sum::<f32>() + w;
                self.with_table(|m| m.pull(all, by, ux - from));
                self.grab = Grab::Edge(by, ux);
                self.relay();
            }
            Grab::None => {
                win::text_cursor(self.on_field(ux, uy));
                let h = self.hover_at(ux, uy);
                if h != self.hover {
                    self.hover = h;
                    self.dirty = true;
                    self.cancel(Tick::Tip);
                    if self.tip.take().is_some() {
                        self.stale.tip = true;
                    }
                    if matches!(h, Hover::Spot(n) if self.spots[n].quiet()) {
                        self.after(Tick::Tip, 450);
                    }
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
        if matches!(self.grab, Grab::Edge(..) | Grab::Size) {
            self.keep();
        }
        self.grab = Grab::None;
        self.dirty = true;
    }
    fn press(&mut self, b: Button, x: i32, y: i32) {
        if self.menu.is_some() {
            if self.menu_under(x, y).is_some() {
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
        if self.questioned() {
            if let (Button::Left, Hover::Spot(n)) = (b, self.hover_at(ux, uy)) {
                self.grab = Grab::Spot(n);
            }
            return;
        }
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
        let keep = matches!(hit, Hover::Spot(n) if self.spots[n].act == Act::Search || self.seeking() && (HEAD..HEAD + 40.0).contains(&self.spots[n].r.y) && n < self.side_from);
        if self.edit.is_some() && !keep {
            let search = self.edit.as_ref().is_some_and(|e| e.what == What::Search);
            if search && self.edit.as_ref().is_some_and(|e| e.t.text.trim() != self.found.as_deref().unwrap_or("")) {
                self.look_for();
            }
            self.stop_edit(true);
        }
        self.focus = None;
        self.dirty = true;
        self.cancel(Tick::Tip);
        self.stale.tip |= self.tip.take().is_some();
        if let Hover::Spot(n) = hit {
            let act = self.spots[n].act.clone();
            match (b, act) {
                (Button::Left, Act::Tab(n)) => {
                    self.switch(n);
                    self.grab = Grab::Tab(n);
                    win::capture(Some(self.win));
                }
                (Button::Left, Act::Size) => {
                    self.grab = Grab::Size;
                    win::capture(Some(self.win));
                    return self.moves(x, y);
                }
                (Button::Left, Act::Edge(by)) if self.twice(x, y, None) => self.fit(Some(by)),
                (Button::Left, Act::Edge(by)) => {
                    self.grab = Grab::Edge(by, ux);
                    win::capture(Some(self.win));
                }
                (Button::Left, _) if self.spots[n].alive => self.grab = Grab::Spot(n),
                (Button::Middle, Act::Tab(n)) => self.close_tab(n),
                (Button::Middle, Act::Go(p)) => self.new_tab(p, false),
                _ => {}
            }
            return;
        }
        let a = self.area();
        if b == Button::Left && self.most() > 0.0 && ux > a.right() - 15.0 && a.contains(ux, uy) {
            let bar = self.bar();
            let by = if uy >= bar.y && uy <= bar.bottom() { uy - bar.y } else { bar.h / 2.0 };
            self.grab = Grab::Bar(by);
            win::capture(Some(self.win));
            return self.moves(x, y);
        }
        let item = match hit {
            Hover::Item(i) => Some(i),
            _ => None,
        };
        match (b, item) {
            (Button::Left, Some(i)) if self.on_tick(i, ux, uy) => self.chosen.click(i, true, false),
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
            (Button::Middle, Some(i)) if self.entries[i].folder => self.new_tab(Place::Folder(self.entries[i].path.clone()), false),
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
    fn release(&mut self, b: Button, x: i32, y: i32) {
        if self.menu.is_some() {
            if let Some((level, Some(n))) = self.menu_under(x, y) {
                // Its menu is open already.
                if self.menu_at(level).is_some_and(|m| m.leads == Some(n)) {
                    return;
                }
                self.close_above(level);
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
            (Button::Right, _) if self.questioned() => {}
            (Button::Right, _) => match self.hover_at(ux, uy) {
                Hover::Item(_) => self.item_menu(Some((x, y))),
                Hover::Spot(n) => {
                    let m = match &self.spots[n].act {
                        Act::Go(Place::Bin) => vec![Item::row(glyph::OPEN, tr("Open"), "", Act::Go(Place::Bin)), Item::row(g::DELETE, tr("Empty Recycle Bin"), "", Act::EmptyBin)],
                        Act::Tab(n) => return self.tab_menu(*n, (x, y)),
                        // Which columns there are.
                        Act::Sort(b) | Act::Edge(b) => return self.column_menu(Some(*b), (x, y)),
                        Act::Go(p) if n >= self.side_from => {
                            let mut m = vec![
                                Item::row(glyph::OPEN, tr("Open"), "", Act::Go(p.clone())),
                                Item::row(g::ADD, tr("Open in new tab"), "", Act::Beside(vec![p.path().into()])),
                                Item::row(glyph::NEW_WINDOW, tr("Open in new window"), "", Act::Window(p.clone())),
                            ];
                            if let Place::Folder(f) = p {
                                let on = self.places.home.iter().any(|h| files::same(&h.0, f));
                                m.push(if on {
                                    Item::row(g::UNPIN, tr("Unpin from Quick access"), "", Act::Pin(f.clone(), false))
                                } else {
                                    Item::row(g::PIN, tr("Pin to Quick access"), "", Act::Pin(f.clone(), true))
                                });
                                if folder::mapped(f) {
                                    m.push(Item::row(g::CLOSE, tr("Disconnect"), "", Act::UnmapOne(f.clone())));
                                }
                                if folder::removable(f) {
                                    m.push(Item::row(glyph::EJECT, tr("Eject"), "", Act::Eject(f.clone())));
                                }
                            }
                            if matches!(p, Place::Pc | Place::Net) {
                                m.push(Item::Line);
                                m.extend(Self::drive_rows());
                            }
                            m
                        }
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

/// Is this in an archive, where only the shell can reach it?
fn packed_away(path: &str) -> bool {
    files::parent(path).is_some_and(|p| places::archive(&p))
}
fn new_window(path: &str) {
    if let Ok(exe) = std::env::current_exe() {
        // A path that ends with a backslash would swallow the quotation mark.
        let _ = std::process::Command::new(exe).arg("--files").arg(path).spawn();
    }
}
