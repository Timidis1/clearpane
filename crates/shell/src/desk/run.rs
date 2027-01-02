//! What makes these windows live: one program for each, which waits, hears what happened, and shows what that changed.
mod ours;
use super::tasks::Ask as TaskAsk;
use super::tasks::Leaf;
use super::*;
use crate::files::frame::{self, More};
use crate::files::{changed_at, config_file, motion, palette, strength, style};
use crate::input::nearest;
use crate::jobs::{self, Link, Loader, Msg};
use crate::surface::{px, Cx, Place, Surface};
use crate::uia::{Ask, Node, Snap};
use crate::win::{self, Button, Ev, Ime};
use smooth_compose::parts::Lens;
use smooth_compose::{Bitmap, Gfx, GlassStyle, Shape};
use smooth_core::color::Color;
use smooth_core::edit::{Move, TextBox};
use smooth_core::procs::Proc;
use smooth_core::store;
use smooth_platform::dials::Dial;
use smooth_platform::{
    admin, audio, cameras, chimes, clipboard, clock, dials, gear, knobs, net, pair, power, printers, program, region, screens, sessions, space, taskbar, themes, updates, util, wallpaper, wins,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::ContainerVisual;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq)]
enum Tick {
    Toast,
    Sure,
    /// Look again for networks and devices.
    Rescan,
    Stats,
    /// The same for what plays and listens.
    Gear,
    /// See what became of a change, once Windows is done telling everybody.
    Look,
    /// The mixed colour, once nobody moves it any more.
    Mix,
    /// The same for how warm the light at night is.
    Warmth,
    /// A second less for what is being tried.
    Trial,
    /// Something of the look is different; the transition may need another turn.
    Settle,
    /// Everything gets another size, once the slider for it rests.
    Size,
    Towns,
    Teams,
}
enum Grab {
    None,
    /// With the name of what was pressed.
    Press(Place, Act, String),
    Slide(Slide, Rect, bool),
    Text(Field),
    /// One of the screens, and where it was taken.
    Screen(usize, f32, f32),
}
/// Seconds until a change to a screen is taken back.
const TRIAL: u32 = 15;
type Work = Box<dyn FnOnce() + Send>;

/// Only for the settings.
struct To {
    net: Sender<net::Cmd>,
    audio: Sender<audio::Cmd>,
    light: Sender<power::Cmd>,
    power: Sender<power::Pick>,
    stats: Sender<Option<smooth_platform::stats::Ask>>,
}

struct App {
    gfx: Rc<Gfx>,
    st: State,
    motion: smooth_motion::Motion,
    win: isize,
    k: f32,
    /// In pixels.
    size: (i32, i32),
    /// Width and height while it does not fill the screen.
    kept: (f32, f32),
    room: Room,
    surface: Option<Surface>,
    root: ContainerVisual,
    _target: DesktopWindowTarget,
    shade: frame::Shade,
    style: GlassStyle,
    lens: Lens,
    link: Link,
    rx: Receiver<Msg>,
    loader: Loader,
    /// What takes a moment, one after another.
    work: Sender<Work>,
    meter: Option<Sender<TaskAsk>>,
    to: Option<To>,
    wall: Option<Color>,
    cfg_at: Option<SystemTime>,
    pointer: Option<(f32, f32)>,
    hover: Option<Place>,
    focus: Option<Place>,
    focus_name: String,
    grab: Grab,
    timers: Vec<(Tick, Instant)>,
    /// How often colours were changed from here.
    changes: u32,
    /// How often our own settings were.
    seq: u32,
    /// What is being measured: what plays, what listens, and whether the microphone is open for it.
    /// Minimized, as of the last time what to measure was settled.
    away: bool,
    meters: Option<(String, String, bool)>,
    /// Show the chosen row when it has been painted.
    see: bool,
    dirty: bool,
    quit: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
/// Take care of everything that has happened. Does nothing if we are at it already.
fn pump() -> Option<Instant> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().and_then(|a| a.turn())))
}
fn class(r: Room) -> PCWSTR {
    match r {
        Room::Tasks => TASKS,
        Room::Prefs(_) => PREFS,
    }
}
/// The ids Windows knows the two by.
pub const IDS: [&str; 2] = ["Clearpane.Tasks", "Clearpane.Settings"];

pub fn run(r: Room) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash-desk.txt"), text);
        before(p);
    }));
    // There is one of each.
    if let Some(h) = there(class(r)) {
        let n = match r {
            Room::Tasks => 0,
            Room::Prefs(t) => 1 + Topic::ALL.iter().position(|x| *x == t).unwrap_or(0),
        };
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(h), frame::SHOW, WPARAM(n), LPARAM(0));
        }
        return;
    }
    if let Err(e) = start(r) {
        crate::install::failed(&e);
        std::process::exit(1);
    }
}

/// Its shadow is a window of the same kind, but without a name.
fn there(class: PCWSTR) -> Option<HWND> {
    let mut last = None;
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, class, None) {
            if h.is_invalid() {
                break;
            }
            if GetWindowTextLengthW(h) > 0 {
                return Some(h);
            }
            last = Some(h);
        }
    }
    None
}

fn start(r: Room) -> Result<()> {
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(IDS[(r != Room::Tasks) as usize]));
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = CreateDispatcherQueueController(options)?;
        let app = App::new(r)?;
        let h = app.win;
        APP.set(Some(app));
        pump();
        // While something is being tried out, the keyboard stays where it is.
        let quiet = std::env::var_os("SMOOTH_TEST").is_some();
        let _ = ShowWindow(util::hwnd(h), if quiet { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
        if !quiet {
            util::foreground(util::hwnd(h));
        }
        loop {
            let next = pump();
            if APP.with_borrow(|a| a.as_ref().is_none_or(|a| a.quit)) {
                break;
            }
            match next {
                Some(t) => SetTimer(Some(util::hwnd(h)), 1, t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1, None),
                None => KillTimer(Some(util::hwnd(h)), 1).is_ok() as usize,
            };
            let mut m = MSG::default();
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                break;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        win::visible(h, false);
        // Whoever closes the window has not said yes.
        screens::undo();
        if let Some(mut a) = APP.take() {
            // What was typed last counts too.
            a.set_field(None);
            a.settle_size();
            a.keep();
        }
        win::destroy(h);
    }
    Ok(())
}
fn kept_file() -> std::path::PathBuf {
    util::data_dir().join("desk.json")
}

fn facts() -> Facts {
    use win_prefs::Aid;
    let battery = power::battery().is_some();
    Facts {
        about: win_prefs::about(),
        mouse: win_prefs::mouse(),
        sticky: win_prefs::aid(Aid::Sticky),
        toggle: win_prefs::aid(Aid::Toggle),
        filter: win_prefs::aid(Aid::Filter),
        waits: win_prefs::waits(false),
        on_battery: win_prefs::waits(true).filter(|_| battery),
        starters: win_prefs::starters(),
        face: win_prefs::face(),
        dark: win_prefs::dark(),
        paper: match wallpaper::current(0, 0) {
            wallpaper::Picture::File(p) => Some(p),
            _ => None,
        },
        knobs: Knob::ALL.into_iter().filter(|k| k.is_on()).collect(),
        night: knobs::night(),
        rights: Right::ALL.into_iter().filter(|r| r.there()).map(|r| (r, knobs::consent(r))).collect(),
        sense: (knobs::sense_every(), knobs::sense_bin()),
        clock: clock::clock(),
        proxy: knobs::proxy(),
        touchpad: knobs::touchpad(),
        precise: win_prefs::precise(),
        keyboard: win_prefs::keyboard(),
        pointer: win_prefs::pointer(),
        contrast: win_prefs::contrast(),
        dials: Dial::ALL.into_iter().filter_map(|d| Some((d, d.now()?))).collect(),
        cards: dials::cards(),
        region: region::region(),
        saver: region::saver(),
    }
}

impl App {
    fn new(room: Room) -> Result<App> {
        let cfg = Config::load(&config_file());
        let look = util::system_look();
        smooth_core::i18n::set_language(smooth_core::i18n::resolve(&cfg.general.language, look.language));
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        gfx.shared.set_locale(smooth_core::i18n::tag(), smooth_core::i18n::zero());
        let kept: store::Sizes = store::load(&kept_file());
        let first = size(room);
        let (manager, unfolded) = (kept.manager.clone(), kept.unfolded);
        let (least, kept) = match room {
            Room::Tasks => ((640.0, 420.0), kept.tasks),
            Room::Prefs(_) => ((660.0, 440.0), kept.prefs),
        };
        let kept = if kept.0 < least.0 || kept.1 < least.1 { first } else { kept };
        let icon = match room {
            Room::Tasks => frame::icon_from(&system32("Taskmgr.exe"), 0),
            Room::Prefs(_) => frame::icon_from(&system32("shell32.dll"), -16826),
        };
        let pump = || {
            pump();
        };
        frame::register(frame::Who { class: class(room), least, app: IDS[(room != Room::Tasks) as usize], pump }, icon)?;
        let (win, k) = frame::window(title(room), kept.0, kept.1, cfg.general.size / 100.0)?;
        let (link, rx) = Link::new(win);
        let screen = frame::client(win);
        // The colours come from the wallpaper. It is worth a moment, so that nothing changes colour on the way in.
        jobs::wallpaper(&link, crate::desk::screen_of(win).into_iter().collect(), false);
        let mut early = vec![];
        let mut wall = None;
        let until = Instant::now() + Duration::from_millis(250);
        while let Ok(m) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            let done = matches!(m, Msg::Wallpaper(..));
            if let Msg::Wallpaper(_, c, _) = &m {
                wall = *c;
            }
            early.push(m);
            if done {
                break;
            }
        }
        let pal = palette(&cfg, &look, wall);
        let motion = motion(&cfg, &look);
        let style = style(&gfx, &cfg, &look, &pal, k)?;
        let shade = frame::Shade::new(&gfx)?;
        shade.style(&gfx, k, CORNER * k, strength(&pal))?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let target = frame::target(&gfx, win, &root)?;
        let mut st = State::new(cfg, look);
        (st.pal, st.user) = (pal, util::user_name());
        st.desk.facts.dark = win_prefs::dark();
        st.desk.leaf = Leaf::ALL.get(manager.first).copied().unwrap_or_default();
        st.desk.manager = manager;
        st.desk.unfolded = unfolded;
        let (pace, leaf) = (st.desk.manager.pace, st.desk.leaf);
        let (work, jobs) = channel::<Work>();
        util::thread("settings", move || jobs.into_iter().for_each(|f| f()));
        let prefs = matches!(room, Room::Prefs(_));
        let to = prefs.then(|| To {
            net: net::start(link.post(Msg::Net), link.post(|()| Msg::Device)),
            audio: audio::start(link.post(Msg::Sound)),
            light: power::brightness(link.post(Msg::Screens)),
            power: power::schemes(link.post(Msg::Schemes)),
            stats: jobs::stats(&link),
        });
        let mut a = App {
            lens: Lens::new(&gfx)?,
            loader: Loader::new(&link),
            meter: (!prefs).then(|| super::tasks::start(&link, pace, leaf)),
            cfg_at: changed_at(),
            size: (screen.2, screen.3),
            surface: None,
            _target: target,
            pointer: None,
            hover: None,
            focus: None,
            focus_name: String::new(),
            grab: Grab::None,
            timers: vec![],
            changes: 0,
            seq: 0,
            meters: None,
            away: false,
            see: false,
            dirty: true,
            quit: false,
            gfx,
            st,
            motion,
            win,
            k,
            kept,
            room,
            root,
            shade,
            style,
            link,
            rx,
            work,
            to,
            wall,
        };
        if let Room::Prefs(t) = room {
            a.room = Room::Prefs(a.page_for(t));
        }
        jobs::apps(&a.link, false);
        if prefs {
            jobs::wallpapers(&a.link);
            a.st.displays = Display::list(&util::monitors(), &util::monitor_names());
            a.st.adapters = smooth_platform::stats::adapters();
            a.st.fonts = a.gfx.shared.families();
            a.look_at_us();
            a.call();
            a.look_again();
            a.st.battery = power::battery();
        } else {
            a.on_top();
            a.look_at_leaf();
        }
        early.into_iter().for_each(|m| a.message(m));
        a.demand();
        a.paint()?;
        Ok(a)
    }
    fn keep(&self) {
        let mut k: store::Sizes = store::load(&kept_file());
        match self.room {
            Room::Tasks => (k.tasks, k.manager) = (self.kept, self.st.desk.manager.clone()),
            Room::Prefs(_) => (k.prefs, k.unfolded) = (self.kept, self.st.desk.unfolded),
        }
        let _ = store::save(&kept_file(), &k);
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
            self.link.awake();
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
        let more = self.surface.as_mut().and_then(|s| s.tick(Instant::now()));
        match more {
            Some(t) if !self.timers.iter().any(|x| x.0 == Tick::Settle && x.1 <= t) => {
                self.cancel(Tick::Settle);
                self.timers.push((Tick::Settle, t));
            }
            _ => {}
        }
        self.timers.iter().map(|t| t.1).min()
    }

    // ---- Showing it

    fn units(&self) -> (f32, f32) {
        (self.size.0 as f32 / self.k, self.size.1 as f32 / self.k)
    }
    /// Do something with the glass and what painting needs.
    fn with<T>(&mut self, f: impl FnOnce(&Cx, &mut Surface) -> T) -> Option<T> {
        let (w, h) = self.units();
        let mut s = self.surface.take()?;
        let cx = Cx { gfx: &self.gfx, st: &self.st, motion: self.motion, ctx: Ctx { apps: 0, monitor: 0, w, h }, scale: self.k, lens: &self.lens };
        let v = f(&cx, &mut s);
        self.surface = Some(s);
        Some(v)
    }
    fn paint(&mut self) -> Result<()> {
        let what = What::Desk(self.room);
        let (w, h) = self.units();
        let (pw, ph) = (self.size.0 as f32, self.size.1 as f32);
        let r = rect(0.0, 0.0, w, h);
        if self.surface.is_none() {
            let cx = Cx { gfx: &self.gfx, st: &self.st, motion: self.motion, ctx: Ctx { apps: 0, monitor: 0, w, h }, scale: self.k, lens: &self.lens };
            let s = Surface::new(&cx, &self.style, (pw, ph), &what, r, (0.5, 0.5))?;
            // Its shadow is the other window's business.
            s.glass.flat()?;
            s.glass.show()?;
            self.root.Children()?.InsertAtTop(&s.glass.root)?;
            self.surface = Some(s);
        }
        let radius = radius(&self.st) * self.k;
        self.with(|cx, s| {
            s.glass.resize_overlay(pw, ph)?;
            s.update(cx, &what, r, crate::views::topic::ALL, None)?;
            s.glass.move_to(Shape { rect: rect(0.0, 0.0, pw, ph), radius }, None)
        })
        .unwrap_or(Ok(()))?;
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                self.loader.load(k, None);
            }
        }
        self.keep_places();
        self.publish();
        Ok(())
    }
    /// After repainting: places have new numbers or are gone.
    fn keep_places(&mut self) {
        let Some(s) = &mut self.surface else { return };
        let swapped = std::mem::take(&mut s.swapped);
        if let Some(p) = self.focus {
            if s.page.spot(p).is_none_or(|x| x.label != self.focus_name) || swapped && matches!(p, Place::Body(_)) {
                // It may only have moved.
                let again = s.page.order().into_iter().find(|p| s.page.spot(*p).is_some_and(|x| x.label == self.focus_name));
                self.show_focus(again);
            } else {
                self.with(|cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
            }
        }
        let see = std::mem::take(&mut self.see);
        if let (true, Room::Tasks, Some(on)) = (see, self.room, self.st.desk.on.clone()) {
            if let Some((_, r)) = self.rows().into_iter().find(|p| p.0 == on) {
                self.with(|cx, s| s.page.see(cx, &s.what.clone(), r));
            }
        }
        // What is under the pointer may be something else now.
        self.point();
        self.map();
        let caret = self.surface.as_ref().filter(|_| self.st.field.is_some()).and_then(|s| s.page.caret());
        if let Some(r) = caret {
            let r = px(r, self.k);
            win::caret(self.win, r.x as i32, r.y as i32, r.h as i32);
        }
    }
    /// Tell the window what in its top row is not for moving it.
    fn map(&self) {
        let Some(s) = &self.surface else { return };
        let mut m = frame::Map { scale: self.k, main: self.win, ..Default::default() };
        for x in s.page.out.spots.iter().filter(|x| x.r.y < frame::TOP) {
            let r = px(x.r, self.k);
            if matches!(x.act, Act::Desk(Do::Maximize)) {
                m.maximize = r;
            }
            m.solid.push(r);
        }
        frame::MAP.set(m);
    }
    fn publish(&self) {
        if !crate::uia::listening() {
            return;
        }
        let Some(s) = &self.surface else { return };
        let (ox, oy, ..) = frame::client(self.win);
        let mut out = Snap { origin: (ox, oy), ..Default::default() };
        out.nodes.push(Node { id: 1, name: title(self.room).into(), r: rect(0.0, 0.0, self.size.0 as f32, self.size.1 as f32), ..Default::default() });
        for p in s.page.order() {
            let (Some(spot), Some(r)) = (s.page.spot(p), s.page.place(p)) else { continue };
            let field = match spot.act {
                Act::Field(x) => Some(x),
                _ => None,
            };
            if field.is_some() && field == self.st.field || self.focus == Some(p) {
                out.focus = number(p);
            }
            out.nodes.push(Node {
                id: number(p),
                parent: 1,
                name: if spot.detail.is_empty() { spot.label.clone() } else { format!("{}, {}", spot.label, spot.detail) },
                role: Some(spot.role),
                r: px(r, self.k),
                value: spot.value,
                text: field.map(|x| if x == Field::WifiPassword { String::new() } else { self.st.draft(x).to_string() }),
                secret: field == Some(Field::WifiPassword),
                hidden: matches!(p, Place::Body(_)) && !s.page.in_view(p, r),
            });
        }
        crate::uia::show(self.win, out);
    }
    fn restyle(&mut self) {
        self.st.pal = palette(&self.st.cfg, &self.st.look, self.wall);
        self.motion = motion(&self.st.cfg, &self.st.look);
        self.k = frame::scale_of(self.win) * self.st.cfg.general.size / 100.0;
        self.gfx.shared.set_family(&self.st.cfg.look.font);
        let made = (|| -> Result<()> {
            self.style = style(&self.gfx, &self.st.cfg, &self.st.look, &self.st.pal, self.k)?;
            self.shade.style(&self.gfx, self.k, CORNER * self.k, strength(&self.st.pal))
        })();
        let (w, h) = self.units();
        let cx = Cx { gfx: &self.gfx, st: &self.st, motion: self.motion, ctx: Ctx { apps: 0, monitor: 0, w, h }, scale: self.k, lens: &self.lens };
        let done = self.surface.as_mut().map(|s| {
            s.rect = rect(0.0, 0.0, w, h);
            s.redo(&cx, &self.style)?;
            s.glass.flat()
        });
        if made.is_err() || matches!(done, Some(Err(_))) {
            self.say(tr("Something went wrong"));
        }
        frame::follow(util::hwnd(self.win));
        self.dirty = true;
    }
    fn say(&mut self, s: &str) {
        self.st.desk.toast = Some(s.into());
        self.after(Tick::Toast, 5000);
        self.dirty = true;
    }
    fn sure(&mut self, key: String) -> bool {
        if self.st.desk.sure.as_ref() == Some(&key) {
            self.st.desk.sure = None;
            return true;
        }
        self.st.desk.sure = Some(key);
        self.after(Tick::Sure, 5000);
        self.dirty = true;
        false
    }

    // ---- What comes in

    fn message(&mut self, m: Msg) {
        self.dirty = true;
        let st = &mut self.st;
        match m {
            Msg::Desk(n) => self.news(n),
            Msg::Icon(k, p) => {
                // Whatever is still in use will be asked for again.
                if st.icons.borrow().len() > 600 {
                    st.icons.borrow_mut().clear();
                }
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
            }
            Msg::Apps(v) => st.apps = v,
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}. {e}", tr("That did not work"))),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                self.say(&tr("Uninstalled {}").replace("{}", &name));
            }
            Msg::Wallpaper(small, accent, _) => {
                st.desktops = small.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                if accent != self.wall && accent.is_some() {
                    self.wall = accent;
                    if self.surface.is_some() {
                        self.restyle();
                    }
                }
            }
            Msg::Wallpapers(v) => st.wallpapers = v,
            Msg::Net(n) => st.net = n,
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                if !matches!(self.grab, Grab::Slide(Slide::Volume | Slide::App(_), ..)) {
                    for x in s.sessions.iter().filter(|x| !x.exe.is_empty() && !st.names.contains_key(&x.exe)).map(|x| x.exe.clone()).collect::<Vec<_>>() {
                        st.names.insert(x.clone(), util::file_stem(&x));
                        jobs::describe(&self.link, x);
                    }
                    st.sound = s;
                }
            }
            Msg::Screens(v) => {
                if !matches!(self.grab, Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                }
            }
            Msg::Schemes((mode, plans)) => (st.mode, st.plans) = (mode, plans),
            Msg::Stats(s, _) => {
                st.stats = s;
                st.battery = power::battery();
            }
            m => self.found(m),
        }
    }
    fn news(&mut self, n: News) {
        let st = &mut self.st;
        match n {
            News::Load(load, groups, titles) => super::tasks::arrive(st, *load, groups, titles),
            News::Names(v) => st.names.extend(v),
            News::Machine(m) => st.desk.machine = *m,
            News::Owners(who, sessions) => {
                let first = st.desk.owners.is_empty();
                (st.desk.owners, st.desk.sessions) = (who, sessions);
                // Whoever is alone wants to see what runs.
                if let ([one], true) = (&st.desk.sessions[..], first) {
                    let key = format!("session:{}", one.id);
                    st.desk.open.insert(key);
                }
            }
            News::Services(v) => st.desk.services = v,
            News::Used(v, all) => (st.desk.used, st.desk.counting) = (Some(v), !all),
            News::Starters(v) => st.desk.facts.starters = v,
            News::Makers(v) => st.desk.makers = v,
            News::About(a) => st.desk.about = Some(*a),
            News::Tell(s) => self.say(&s),
            News::Changed(name, who, c, how) => match how {
                win_tasks::End::Done => self.ask_meter(TaskAsk::Now),
                // Windows asks whether we may.
                win_tasks::End::Refused => self.as_admin(Task::Program(who, c)),
                win_tasks::End::Needed => self.say(&tr("Windows cannot run without {}").replace("{}", &name)),
            },
            News::Facts(f) => st.desk.facts = *f,
            News::Screens(all) => {
                // While one is in the hand the picture stays as it is.
                if st.desk.carry.is_none() {
                    st.desk.screens = all;
                }
            }
            // Asked before the last change, it would only bring back what was.
            News::Colours(n, c) if n == self.changes => st.desk.colours = *c,
            News::Colours(..) => {}
            News::Trying => {
                st.desk.trial = Some(TRIAL);
                self.after(Tick::Trial, 1000);
            }
            News::Space(s) => st.desk.space = Some(*s),
            News::Updates(u) => {
                st.desk.busy = None;
                match u {
                    Some(u) => st.desk.updates = Some(*u),
                    None => {
                        st.desk.updates.get_or_insert_default();
                        self.say(tr("Windows Update does not answer"));
                    }
                }
            }
            News::Zones(v) => st.desk.zones = v,
            News::Talkers(v) => st.desk.talkers = v,
            News::Savers(v) => st.desk.savers = v,
            News::Places(countries, formats) => (st.desk.countries, st.desk.formats) = (countries, formats),
            News::Cameras(v) => st.desk.cameras = v,
            News::Printers(v) => st.desk.printers = v,
            News::Mics(m) => {
                if !matches!(self.grab, Grab::Slide(Slide::Mic, ..)) {
                    st.desk.mics = m;
                }
            }
            News::Gear(g, r) => {
                (st.desk.gear, st.desk.routes) = (*g, r);
                // Unplugged for good while somebody was looking at it.
                if st.desk.device.as_ref().is_some_and(|id| st.desk.piece(id).is_none()) {
                    st.desk.device = None;
                }
                for x in st.desk.routes.keys().filter(|x| !st.names.contains_key(*x)).cloned().collect::<Vec<_>>() {
                    st.names.insert(x.clone(), util::file_stem(&x));
                    jobs::describe(&self.link, x);
                }
                self.measure();
            }
            News::Detail(d) => {
                if !matches!(self.grab, Grab::Slide(Slide::Piece | Slide::Side(_) | Slide::Gain(_), ..)) {
                    st.desk.detail = d.map(|d| *d);
                }
            }
            News::Chimes(c) => st.desk.chimes = Some(*c),
            News::Meters(v) => st.desk.meters = v,
            News::Hotspot(h) => st.desk.hotspot = h,
            News::Pair(h) => self.heard(h),
            News::Worked(t, ok) => self.worked(t, ok),
            News::Refused => {
                self.say(tr("Windows did not allow it"));
                self.look_again();
                if self.room == Room::Prefs(Topic::Sound) {
                    self.look_at_gear();
                }
            }
        }
    }
    /// Read everything again, once what was asked for has been done.
    fn look_again(&self) {
        let link = self.link.clone();
        let _ = self.work.send(Box::new(move || link.send(Msg::Desk(News::Facts(Box::new(facts()))))));
    }
    /// What there is to see, and how bright it is.
    fn look_at_screens(&self) {
        let link = self.link.clone();
        let _ = self.work.send(Box::new(move || link.send(Msg::Desk(News::Screens(screens::all())))));
        if let Some(to) = &self.to {
            let _ = to.light.send(power::Cmd::Refresh);
        }
    }
    fn look_at_colours(&self) {
        let link = self.link.clone();
        let n = self.changes;
        let _ = self.work.send(Box::new(move || link.send(Msg::Desk(News::Colours(n, Box::new(themes::colours()))))));
    }
    /// Our own things have the accent of Windows from now on, or that of the wallpaper.
    fn follow(&mut self, windows: bool) {
        if Part::Accent.is(&self.st.cfg) != windows || !windows && !self.st.cfg.look.accent.is_empty() {
            self.part(Part::Accent, windows as u8);
            self.restyle();
        }
    }
    /// Whoever chooses light or dark does not want it to change with the sun, and wants to see it here, too.
    fn stop_the_sun(&mut self) {
        let l = &self.st.cfg.look;
        if l.sun || l.theme != smooth_core::config::Theme::Auto {
            self.part(Part::Theme, self.st.desk.facts.dark as u8);
        }
    }
    fn recolour(&mut self, f: impl FnOnce() -> bool + Send + 'static) {
        self.changes += 1;
        self.change(f);
        self.after(Tick::Look, 700);
    }
    fn paint_with(&mut self, c: u32) {
        (self.st.desk.colours.accent, self.st.desk.colours.auto) = (c, false);
        self.st.look.accent = Some(c);
        self.follow(true);
        self.restyle();
        self.recolour(move || themes::set_accent(c));
    }
    /// Change something about the screens, and see what came of it. What is only tried asks whether to stay.
    fn change_screens(&mut self, tried: bool, f: impl FnOnce() -> bool + Send + 'static) {
        let link = self.link.clone();
        let _ = self.work.send(Box::new(move || {
            let ok = f();
            link.send(Msg::Desk(match (ok, tried) {
                (false, _) => News::Refused,
                (true, true) => News::Trying,
                (true, false) => News::Screens(screens::all()),
            }));
        }));
        self.look_at_screens();
    }
    fn screen(&self) -> Option<screens::Shown> {
        let d = &self.st.desk;
        d.screens.screens.get(display::chosen(d)).cloned()
    }
    /// The same screen, but larger, faster or turned.
    fn try_mode(&mut self, w: u32, h: u32, hz: u32, turn: u32) {
        let Some(s) = self.screen() else { return };
        if (w as i32, h as i32, hz, turn) != (s.at.w, s.at.h, s.hz, s.turn) {
            self.change_screens(true, move || screens::try_mode(&s.name, w, h, hz, turn));
        }
    }
    fn end_trial(&mut self, keep: bool) {
        if self.st.desk.trial.take().is_some() {
            self.cancel(Tick::Trial);
            self.change_screens(false, if keep { screens::keep } else { screens::undo });
        }
    }
    /// They stand somewhere else now.
    fn arrange(&mut self, to: Vec<smooth_core::screens::Spot>) {
        let all = &mut self.st.desk.screens.screens;
        if all.iter().map(|s| s.at).eq(to.iter().copied()) {
            return;
        }
        for (s, at) in all.iter_mut().zip(&to) {
            (s.at, s.main) = (*at, (at.x, at.y) == (0, 0));
        }
        let v: Vec<_> = all.iter().map(|s| (s.name.clone(), s.at.x, s.at.y)).collect();
        self.change_screens(false, move || screens::arrange(&v));
    }
    /// Let go of a screen in the picture.
    /// Every device for sound, and more about the one that is looked at.
    fn look_at_gear(&self) {
        self.ask(|| News::Gear(Box::new(gear::gear()), gear::routes()));
        if let Some(id) = self.st.desk.device.clone() {
            self.ask(move || News::Detail(gear::detail(&id).map(Box::new)));
        }
    }
    /// Show how loud it is, for as long as somebody looks.
    fn measure(&mut self) {
        let hidden = unsafe { IsIconic(util::hwnd(self.win)).as_bool() };
        let d = &self.st.desk;
        let want = (self.room == Room::Prefs(Topic::Sound) && !hidden && self.to.is_some()).then(|| {
            let one = d.device.as_ref().and_then(|id| d.piece(id));
            let of = |input: bool, usual: &String| one.filter(|p| p.input == input).map_or(usual.clone(), |p| p.id.clone());
            (of(false, &self.st.sound.device), of(true, &d.mics.device), d.testing)
        });
        if want == self.meters {
            return;
        }
        match want.clone() {
            Some((play, hear, open)) => {
                let link = self.link.clone();
                gear::watch(play, hear, open, std::sync::Arc::new(move |v| link.send(Msg::Desk(News::Meters(v)))));
            }
            None => gear::stop_watching(),
        }
        self.meters = want;
    }
    fn fix(&mut self, id: String, f: Fix) {
        // The page shows it at once; Windows says later whether it is so.
        let d = &mut self.st.desk;
        let input = d.piece(&id).is_some_and(|p| p.input) as usize;
        if let Some(p) = d.gear.all.iter_mut().find(|p| p.id == id) {
            match &f {
                Fix::Rename(n) => p.name.clone_from(n),
                Fix::On(on) => p.there = if *on { gear::There::Ready } else { gear::There::Off },
                _ => {}
            }
        }
        match &f {
            Fix::Use => (d.gear.usual[input], d.gear.calls[input]) = (id.clone(), id.clone()),
            Fix::UseForCalls => d.gear.calls[input].clone_from(&id),
            _ => {}
        }
        if let Some(x) = d.detail.as_mut().filter(|x| x.id == id) {
            match &f {
                Fix::Mute(on) => x.muted = *on,
                Fix::Quality(q) => x.quality = *q,
                Fix::Setup(m) => x.setup = *m,
                Fix::FullRange(on) => x.full_range = Some(*on),
                Fix::Alone(on) => x.alone = (*on, *on && x.alone.1),
                Fix::AloneFirst(on) => x.alone.1 = *on,
                Fix::Effects(on) => x.effects = Some(*on),
                Fix::Space(s) => x.space.clone_from(s),
                Fix::Listen(l) => x.listen = Some(l.clone()),
                Fix::LevelsItself(on) => x.levels_itself = Some(*on),
                _ => {}
            }
        }
        self.change(move || gear::fix(&id, f));
        self.look_at_gear();
        self.ask(|| News::Mics(audio::mics()));
    }
    fn drop_screen(&mut self) {
        let Some((i, dx, dy)) = self.st.desk.carry.take() else { return };
        self.dirty = true;
        let Some(k) = self.stage_scale() else { return };
        let mut v = display::spots(&self.st.desk);
        let main = self.st.desk.screens.screens.iter().position(|s| s.main).unwrap_or(0);
        if let Some(s) = v.get_mut(i) {
            (s.x, s.y) = (s.x + (dx / k) as i32, s.y + (dy / k) as i32);
            self.arrange(smooth_core::screens::settle(&v, i, main));
        }
    }
    /// How much smaller the screens are in the picture than they are.
    fn stage_scale(&self) -> Option<f32> {
        let d = &self.st.desk;
        let s = d.screens.screens.first()?;
        let page = &self.surface.as_ref()?.page;
        let shown = page.order().into_iter().filter(|p| matches!(page.spot(*p).map(|s| &s.act), Some(Act::Desk(Do::Screen(0))))).find_map(|p| page.place(p))?;
        // The gap between two of them is not a part of either.
        Some((shown.w + 4.0) / s.at.w.max(1) as f32)
    }
    /// Something that Windows may refuse.
    fn change(&self, f: impl FnOnce() -> bool + Send + 'static) {
        let link = self.link.clone();
        let _ = self.work.send(Box::new(move || {
            if !f() {
                link.send(Msg::Desk(News::Refused));
            }
        }));
    }
    fn tick(&mut self, t: Tick) {
        self.dirty |= t != Tick::Settle;
        match t {
            Tick::Toast => self.st.desk.toast = None,
            Tick::Sure => self.st.desk.sure = None,
            Tick::Rescan | Tick::Stats => self.demand(),
            // Somebody plugs something in, or a program starts to play.
            Tick::Gear => {
                self.look_at_gear();
                self.ask(|| News::Mics(audio::mics()));
                self.after(Tick::Gear, 2000);
            }
            Tick::Trial => match self.st.desk.trial {
                Some(n) if n > 1 => {
                    self.st.desk.trial = Some(n - 1);
                    self.after(Tick::Trial, 1000);
                }
                _ => self.end_trial(false),
            },
            Tick::Look => {
                self.look_again();
                if matches!(self.room, Room::Prefs(Topic::Themes | Topic::Colors | Topic::Personal | Topic::Access)) {
                    self.look_at_colours();
                }
            }
            Tick::Mix => {
                if matches!(self.grab, Grab::Slide(..)) {
                    self.after(Tick::Mix, 200);
                } else if let Some(m) = self.st.desk.mix {
                    self.paint_with(super::themes::mixed(m));
                }
            }
            Tick::Warmth => {
                if let Some((_, n)) = self.st.desk.facts.night {
                    self.change(move || knobs::set_night(&n));
                }
            }
            Tick::Settle => {}
            Tick::Size => self.settle_size(),
            Tick::Towns => self.seek_towns(),
            Tick::Teams => self.seek_teams(),
        }
    }
    /// Only what somebody looks at is kept fresh.
    fn demand(&mut self) {
        let hidden = unsafe { IsIconic(util::hwnd(self.win)).as_bool() };
        self.away = hidden;
        if let Some(m) = &self.meter {
            let _ = m.send(TaskAsk::Rest(hidden));
        }
        self.cancel(Tick::Rescan);
        self.cancel(Tick::Stats);
        let Room::Prefs(t) = self.room else { return };
        self.cancel(Tick::Gear);
        if t != Topic::Sound || hidden {
            self.st.desk.testing = false;
        }
        if t != Topic::Sound {
            self.st.desk.device = None;
        }
        self.measure();
        let Some(to) = &self.to else { return };
        let _ = to.audio.send(audio::Cmd::Watch(t == Topic::Sound && !hidden));
        let _ = to.net.send(net::Cmd::Watch(net::Watch { vpn: t == Topic::Internet && !hidden, ..Default::default() }));
        if t != Topic::Bluetooth && self.st.desk.seeking {
            self.st.desk.seeking = false;
            pair::stop();
        }
        if hidden {
            return;
        }
        match t {
            Topic::Sound => {
                self.ask(|| News::Mics(audio::mics()));
                self.look_at_gear();
                self.ask(|| News::Chimes(Box::new(chimes::chimes())));
                self.after(Tick::Gear, 2000);
            }
            Topic::Graphics => {
                self.ask(|| News::Names(dials::cards().into_iter().filter(|c| c.0.contains('\\')).map(|c| (c.0.clone(), wins::describe(&c.0))).collect()));
            }
            Topic::Internet => {
                let _ = to.net.send(net::Cmd::Scan);
                self.ask(|| News::Hotspot(net::hotspot()));
                self.after(Tick::Rescan, 10_000);
            }
            Topic::Bluetooth => {
                let _ = to.net.send(net::Cmd::Devices);
                self.ask(|| News::Printers(printers::printers()));
                self.after(Tick::Rescan, 10_000);
            }
            Topic::Display => self.look_at_screens(),
            Topic::Themes | Topic::Colors | Topic::Personal | Topic::Access => self.look_at_colours(),
            Topic::Lock if self.st.desk.savers.is_empty() => self.ask(|| News::Savers(region::savers())),
            Topic::Region if self.st.desk.countries.is_empty() => self.ask(|| News::Places(region::countries(), region::formats())),
            Topic::Alerts => self.ask(|| News::Talkers(smooth_platform::notify::talkers())),
            Topic::Cameras => self.ask(|| News::Cameras(cameras::cameras())),
            Topic::Updates if self.st.desk.updates.is_none() => self.look_for_updates(false),
            Topic::Storage => {
                let _ = to.stats.send(Some(smooth_platform::stats::Ask { disks: true, ..Default::default() }));
                self.after(Tick::Stats, 10_000);
                if self.st.desk.space.is_none() {
                    self.look_at_space();
                }
            }
            Topic::Time if self.st.desk.zones.is_empty() => self.ask(|| News::Zones(clock::zones())),
            // The disks and graphics cards are named there.
            Topic::Islands => {
                let _ = to.stats.send(Some(smooth_platform::stats::Ask { disks: true, gpu: true, ..Default::default() }));
                self.after(Tick::Stats, 10_000);
            }
            Topic::Power | Topic::About => {
                let _ = to.stats.send(Some(smooth_platform::stats::Ask { disks: true, ..Default::default() }));
                self.after(Tick::Stats, 3000);
            }
            _ => {}
        }
    }
    fn more(&mut self, m: More) {
        match m {
            More::Placed => {
                let h = util::hwnd(self.win);
                let (_, _, w, hh) = frame::client(self.win);
                let (zoomed, hidden) = unsafe { (IsZoomed(h).as_bool(), IsIconic(h).as_bool()) };
                // This comes with every step while the window is pulled about, and nothing else is to be seen then.
                if hidden != self.away {
                    self.demand();
                }
                if hidden || w == 0 {
                    return;
                }
                if (w, hh) != self.size || zoomed != self.st.desk.zoomed {
                    (self.size, self.st.desk.zoomed) = ((w, hh), zoomed);
                    if !zoomed {
                        self.kept = self.units();
                    }
                    self.dirty = true;
                }
            }
            More::Scale => self.restyle(),
            More::Close => self.quit = true,
            More::Maximize => self.act(Act::Desk(Do::Maximize)),
            More::Step(false) => self.up(),
            More::Heard(b) => self.hear(&b),
            More::Show(n) => {
                unsafe {
                    let h = util::hwnd(self.win);
                    if IsIconic(h).as_bool() {
                        let _ = ShowWindow(h, SW_RESTORE);
                    }
                    util::foreground(h);
                }
                if let Some(t) = n.checked_sub(1).and_then(|n| Topic::ALL.get(n)) {
                    self.st.desk.own = None;
                    self.act(Act::Desk(Do::Go(*t)));
                }
            }
            _ => {}
        }
    }
    fn event(&mut self, e: Ev) {
        match e {
            Ev::Key(k) => self.key(VIRTUAL_KEY(k)),
            Ev::Char(c) => self.typed(c),
            Ev::Ime(i) => {
                let Some(f) = self.st.field else { return };
                let t = self.st.drafts.entry(f).or_default();
                match i {
                    Ime::Preedit(s, at) => t.set_preedit(&s, at),
                    Ime::Commit(s) => t.commit_preedit(&s),
                    Ime::End => t.preedit = None,
                }
                self.dirty = true;
            }
            Ev::Move(_, x, y) => {
                self.pointer = Some(self.unit_at(x, y));
                self.moved();
            }
            Ev::Leave(_) => {
                if matches!(self.grab, Grab::None) {
                    self.pointer = None;
                    self.moved();
                }
            }
            Ev::Press(_, b, x, y) => self.press(b, x, y),
            Ev::Release(_, b, x, y) => self.release(b, x, y),
            Ev::Lost => {
                if !win::captured() {
                    // Something came in between. A screen in the hand goes back to its place.
                    self.st.desk.carry = None;
                    self.let_go();
                }
            }
            Ev::Wheel(_, turn, _, _) => {
                self.with(|cx, s| s.page.scroll(cx, &s.what.clone(), None, turn));
                self.point();
            }
            Ev::Active(_, on) => {
                if !on {
                    return;
                }
                let at = changed_at();
                // The shell knows better than what it has written down so far.
                let told = self.to.is_some() && self.call();
                if at != self.cfg_at && !told {
                    self.cfg_at = at;
                    let cfg = Config::load(&config_file());
                    let was = std::mem::replace(&mut self.st.cfg, cfg);
                    self.follow_cfg(&was);
                }
                if self.to.is_some() {
                    self.look_at_us();
                    self.look_again();
                }
            }
            Ev::Settings(what) => {
                if self.to.is_some() {
                    // There are several of these for every change.
                    self.after(Tick::Look, 400);
                }
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    jobs::wallpaper(&self.link, crate::desk::screen_of(self.win).into_iter().collect(), false);
                }
                self.new_look();
            }
            Ev::Display => {
                self.new_look();
                if self.to.is_some() {
                    self.st.displays = Display::list(&util::monitors(), &util::monitor_names());
                    self.dirty = true;
                }
                if self.room == Room::Prefs(Topic::Display) {
                    self.look_at_screens();
                }
            }
            Ev::Ask(_, id, a) => self.asked(id, a),
            _ => {}
        }
    }
    fn new_look(&mut self) {
        let look = util::system_look();
        if look != self.st.look || self.gfx.recover() {
            self.st.look = look;
            self.restyle();
        }
    }
    fn asked(&mut self, id: usize, a: Ask) {
        let Some(p) = place(id) else { return };
        let Some(spot) = self.surface.as_ref().and_then(|s| s.page.spot(p)) else { return };
        let act = spot.act.clone();
        match (a, act) {
            (Ask::Press, act) => self.act(act),
            (Ask::Focus, _) => self.focus_on(p),
            (Ask::Value(v), Act::Slide(s)) => self.slide_to(&s, v.clamp(0.0, 1.0)),
            (Ask::Text(t), Act::Field(f)) => {
                self.st.drafts.insert(f, TextBox::new(&t));
                self.set_field(Some(f));
                self.wrote();
                self.dirty = true;
            }
            _ => {}
        }
    }

    // ---- The mouse

    fn unit_at(&self, x: i32, y: i32) -> (f32, f32) {
        let (ox, oy, ..) = frame::client(self.win);
        ((x - ox) as f32 / self.k, (y - oy) as f32 / self.k)
    }
    fn hit(&self) -> Option<Place> {
        let (x, y) = self.pointer?;
        self.surface.as_ref()?.page.hit(x, y)
    }
    /// Light up what the pointer is on, and remember the row.
    fn point(&mut self) {
        let p = if matches!(self.grab, Grab::None) { self.hit() } else { self.hover };
        self.hover = p;
        self.with(|cx, s| s.page.hover(cx, p));
        if self.room == Room::Tasks && matches!(self.grab, Grab::None) {
            let over = self.pointer.and_then(|(x, y)| self.row_at(x, y));
            if over != self.st.desk.over {
                self.st.desk.over = over;
                self.dirty = true;
            }
        }
    }
    /// The rows that can be chosen, and where they are in the list.
    fn rows(&self) -> Vec<(String, Rect)> {
        let Some(s) = &self.surface else { return vec![] };
        let one = |p: Place| match &s.page.spot(p)?.act {
            Act::Desk(Do::Pick(k)) => Some((k.clone(), s.page.spot(p)?.r)),
            _ => None,
        };
        let mut v: Vec<(String, Rect)> = s.page.order().into_iter().filter(|p| matches!(p, Place::Body(_))).filter_map(one).collect();
        v.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
        v
    }
    fn ask_meter(&self, a: TaskAsk) {
        if let Some(m) = &self.meter {
            let _ = m.send(a);
        }
    }
    /// Only while somebody wants to know more about what is chosen.
    fn look_closer(&self) {
        let d = &self.st.desk;
        let pid = d.on.as_ref().filter(|_| d.more).and_then(|k| super::tasks::main_of(&self.st, k)).map(|p| p.pid);
        self.ask_meter(TaskAsk::About(pid));
    }
    /// What the open page needs beside the measurements.
    fn look_at_leaf(&self) {
        let l = self.st.desk.leaf;
        self.ask_meter(TaskAsk::Leaf(l));
        if l == Leaf::Startup {
            // Only this, and not all that the settings want to know.
            self.ask(|| News::Starters(win_prefs::starters()));
            self.ask(|| News::Names(win_prefs::starters().into_iter().filter(|s| !s.exe.is_empty()).map(|s| (s.exe.clone(), wins::describe(&s.exe))).collect()));
            self.ask(|| {
                let v = win_prefs::starters().into_iter().filter(|s| !s.exe.is_empty());
                News::Makers(v.map(|s| (s.exe.clone(), wins::says(&s.exe, "CompanyName").unwrap_or_default())).collect())
            });
        }
    }
    fn turn_to(&mut self, l: Leaf) {
        let d = &mut self.st.desk;
        (d.leaf, d.on, d.sure, d.over) = (l, None, None, None);
        self.with(|cx, s| s.page.scroll_by(cx, &s.what.clone(), -1e6));
        self.look_at_leaf();
        self.look_closer();
    }
    fn on_top(&self) {
        let on = self.st.desk.manager.on_top;
        unsafe {
            let _ = SetWindowPos(util::hwnd(self.win), Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    /// The same change for all that are meant by what is chosen.
    fn turn_chosen(&mut self, c: Change) {
        if let Some((name, who)) = self.st.desk.on.as_ref().and_then(|k| super::tasks::meant(&self.st, k)) {
            self.ask_meter(TaskAsk::Change(name, who, c));
        }
    }
    /// What a press in the Task Manager does.
    fn manage(&mut self, d: Do) {
        match d {
            Do::Big(b) => self.st.desk.big = b,
            Do::ByCore(on) => self.st.desk.manager.by_core = on,
            Do::CopyFacts => {
                if let Some((b, n)) = self.st.desk.big {
                    let mut text = super::meters::model(&self.st, b, n);
                    super::meters::facts(&self.st, b, n).iter().for_each(|(k, v)| text += &format!("\r\n{k}: {v}"));
                    if smooth_platform::clipboard::write(self.win, &smooth_platform::clipboard::Clip::Text(text)) {
                        self.say(tr("Copied"));
                    }
                }
            }
            Do::Leaf(l) => self.turn_to(l),
            Do::Order(n) => {
                super::tasks::reorder(&mut self.st.desk, n);
                let mut v = std::mem::take(&mut self.st.desk.groups);
                super::tasks::sort(&self.st, &mut v);
                self.st.desk.groups = v;
                super::tasks::flatten(&mut self.st);
            }
            Do::More => {
                self.st.desk.more ^= true;
                self.look_closer();
            }
            Do::Eco(on) => self.turn_chosen(Change::Eco(on)),
            Do::Rank(n) => self.turn_chosen(Change::Rank(n)),
            Do::Cores(m) => self.turn_chosen(Change::Cores(m)),
            Do::Pretend(on) => self.turn_chosen(Change::Pretend(on)),
            Do::EndTree(pid) => {
                if self.sure("tree".into()) {
                    let all: Vec<&Proc> = self.st.desk.groups.iter().flat_map(|g| &g.procs).collect();
                    let who: Who = smooth_core::procs::tree(&all, pid).into_iter().filter_map(|p| all.iter().find(|a| a.pid == p).map(|a| (a.pid, a.created))).collect();
                    let name = all.iter().find(|a| a.pid == pid).map_or(String::new(), |a| a.image.clone());
                    self.ask_meter(TaskAsk::Change(name, who, Change::End));
                }
            }
            Do::Dump(pid) => {
                self.say(tr("Saving…"));
                let ours = self.st.cfg.general.replace_files;
                self.ask(move || match program::dump(pid) {
                    Some(f) => {
                        if !ours || !crate::folders::open(&f) {
                            util::reveal(&f);
                        }
                        News::Tell(tr("Saved as {}").replace("{}", &f))
                    }
                    None => News::Refused,
                });
            }
            Do::Waits(pid) => self.ask(move || {
                let (who, stuck) = program::waits_for(pid);
                let names: Vec<String> = who.iter().map(|p| format!("{} ({p})", util::process_path(*p).map(|e| util::file_stem(&e)).unwrap_or_default())).collect();
                News::Tell(match (names.is_empty(), stuck) {
                    (_, true) => tr("It is stuck: it waits for something that waits for it").into(),
                    (true, _) => tr("It does not wait for another program").into(),
                    _ => tr("It waits for {}").replace("{}", &names.join(", ")),
                })
            }),
            Do::Properties(f) => {
                if smooth_platform::fileop::properties(&[f], self.win).is_err() {
                    self.say(tr("That did not work"));
                }
            }
            Do::Online(q) => {
                let u = self.st.cfg.search.web(&q).1;
                util::thread("open", move || {
                    util::open(&u);
                });
            }
            Do::ToDetails(pid) => {
                self.turn_to(Leaf::Details);
                let d = &self.st.desk;
                self.st.desk.on = d.groups.iter().find_map(|g| g.procs.iter().find(|p| p.pid == pid).map(|p| super::tasks::key_of(g, p)));
                self.look_closer();
                self.see = true;
            }
            Do::ToServices(pid) => {
                self.turn_to(Leaf::Services);
                self.find(true);
                self.st.drafts.insert(Field::Desk, TextBox::new(&pid.to_string()));
            }
            Do::Service(name, how) => {
                // What stops may be missed.
                if how == Turn::Start || how == Turn::Restart || self.sure(format!("service:{name}")) {
                    self.as_admin(Task::Service(name, how));
                }
            }
            Do::Leave(id) => {
                if self.sure("leave".into()) {
                    self.change(move || sessions::leave(id));
                }
            }
            Do::SignOut(id) => {
                if self.sure(format!("session:{id}")) {
                    self.change(move || sessions::sign_out(id));
                }
            }
            Do::Tell => {
                let text = self.st.draft(Field::Note).trim().to_string();
                let to = self.st.desk.on.as_deref().and_then(|k| k.strip_prefix("session:")?.parse().ok());
                self.set_field(None);
                if let (Some(id), false) = (to, text.is_empty()) {
                    self.st.drafts.remove(&Field::Note);
                    let from = self.st.user.clone();
                    self.ask(move || if sessions::tell(id, &from, &text) { News::Tell(tr("Sent").into()) } else { News::Refused });
                }
            }
            Do::OnTop(on) => {
                self.st.desk.manager.on_top = on;
                self.on_top();
            }
            Do::Pace(p) => {
                self.st.desk.manager.pace = p;
                self.ask_meter(TaskAsk::Pace(p));
            }
            Do::First(n) => self.st.desk.manager.first = n,
            _ => {}
        }
    }
    fn row_at(&self, x: f32, y: f32) -> Option<String> {
        let page = &self.surface.as_ref()?.page;
        // A button may lie in a row.
        page.order().into_iter().filter(|p| matches!(p, Place::Body(_))).find_map(|p| {
            let (s, r) = (page.spot(p)?, page.place(p)?);
            match &s.act {
                Act::Desk(Do::Pick(k)) if r.contains(x, y) && page.in_view(p, r) => Some(k.clone()),
                _ => None,
            }
        })
    }
    fn moved(&mut self) {
        let Some((x, y)) = self.pointer else { return self.point() };
        match &self.grab {
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f) => {
                let f = *f;
                self.caret_to(f, x, true);
            }
            Grab::Press(..) => {}
            Grab::Screen(i, x0, y0) => {
                let (dx, dy) = (x - x0, y - y0);
                // A hand is never quite still.
                if self.st.desk.carry.is_some() || dx.hypot(dy) > 5.0 {
                    self.st.desk.carry = Some((*i, dx, dy));
                    self.dirty = true;
                }
            }
            Grab::None => {
                self.point();
                let text = self.hover.and_then(|p| self.surface.as_ref()?.page.spot(p)).is_some_and(|s| matches!(s.act, Act::Field(_)));
                win::text_cursor(text);
            }
        }
    }
    fn press(&mut self, b: Button, x: i32, y: i32) {
        let at = self.unit_at(x, y);
        self.pointer = Some(at);
        self.grab = Grab::None;
        self.point();
        self.show_focus(None);
        let Some(p) = self.hover else {
            if b == Button::Left {
                self.set_field(None);
            }
            return;
        };
        let Some((act, label, r)) = self.surface.as_ref().and_then(|s| Some((s.page.spot(p)?.act.clone(), s.page.spot(p)?.label.clone(), s.page.place(p)?))) else { return };
        if b == Button::Right {
            if let Act::Desk(Do::Pick(k)) = act {
                self.st.desk.on = Some(k);
                self.st.desk.more = true;
                self.look_closer();
                self.dirty = true;
            }
            return;
        }
        if b != Button::Left {
            return;
        }
        win::capture(Some(self.win));
        self.grab = match act {
            Act::Slide(s) => {
                let thick = r.h > 26.0;
                self.slide(&s, r, thick, at.0);
                Grab::Slide(s, r, thick)
            }
            Act::Field(f) => {
                self.set_field(Some(f));
                self.caret_to(f, at.0, win::held(VK_SHIFT));
                Grab::Text(f)
            }
            Act::Desk(Do::Screen(i)) => {
                self.act(Act::Desk(Do::Screen(i)));
                let d = &self.st.desk.screens;
                // Those that show the same cannot stand somewhere else.
                if d.screens.len() < 2 || d.together != screens::Together::Extend {
                    return;
                }
                Grab::Screen(i, at.0, at.1)
            }
            act => {
                let from = self.surface.as_ref().map_or((0.0, 0.0), |s| (at.0 - s.rect.x, at.1 - s.rect.y));
                self.with(|cx, s| s.page.press(cx, p, Some(from)));
                Grab::Press(p, act, label)
            }
        };
    }
    fn let_go(&mut self) {
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::Press(p, ..) => {
                self.with(|cx, s| s.page.press(cx, p, None));
            }
            Grab::Screen(..) => self.drop_screen(),
            // From now on Windows knows better again.
            Grab::Slide(Slide::Volume | Slide::App(_), ..) => {
                if let Some(to) = &self.to {
                    let _ = to.audio.send(audio::Cmd::Refresh);
                }
            }
            _ => {}
        }
    }
    fn release(&mut self, b: Button, x: i32, y: i32) {
        if b != Button::Left {
            return;
        }
        self.pointer = Some(self.unit_at(x, y));
        let was = match &self.grab {
            Grab::Press(_, act, label) => Some((act.clone(), label.clone())),
            _ => None,
        };
        self.let_go();
        if win::captured() {
            win::capture(None);
        }
        self.point();
        // Released on the same thing, wherever it is by now.
        let now = self.hover.and_then(|p| self.surface.as_ref()?.page.spot(p)).map(|s| (&s.act, &s.label));
        let same = |a: &(Act, String)| match (&a.0, now) {
            (Act::Desk(a), Some((Act::Desk(b), _))) => a == b,
            (_, Some((_, label))) => a.1 == *label,
            _ => false,
        };
        if let Some((act, _)) = was.filter(same) {
            self.act(act);
        }
    }
    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    fn slide_to(&mut self, s: &Slide, v: f32) {
        self.dirty = true;
        if self.slide_ours(s, v) {
            return;
        }
        if *s == Slide::Mouse {
            let speed = 1 + (v * (win_prefs::SPEEDS - 1) as f32).round() as u32;
            if speed != self.st.desk.facts.mouse.speed {
                self.st.desk.facts.mouse.speed = speed;
                self.change(move || win_prefs::set_mouse_speed(speed));
            }
            return;
        }
        if let Slide::Mix(n) = s {
            let d = &mut self.st.desk;
            let m = d.mix.get_or_insert(super::themes::start(d.colours.accent));
            match n {
                0 => m.0 = v * 360.0,
                1 => m.1 = v,
                _ => m.2 = v,
            }
            return self.after(Tick::Mix, 200);
        }
        match s {
            Slide::Warmth => {
                if let Some((_, n)) = &mut self.st.desk.facts.night {
                    n.warmth = v;
                    self.after(Tick::Warmth, 250);
                }
                return;
            }
            Slide::Double => {
                let ms = *dials::DOUBLE.end() - (v * (dials::DOUBLE.end() - dials::DOUBLE.start()) as f32 / 10.0).round() as u32 * 10;
                if self.st.desk.facts.dials.insert(Dial::Double, ms) != Some(ms) {
                    self.change(move || Dial::Double.set(ms));
                }
                return;
            }
            Slide::Repeat => {
                let k = &mut self.st.desk.facts.keyboard;
                let speed = (v * win_prefs::REPEATS as f32).round() as u32;
                if k.speed != speed {
                    k.speed = speed;
                    let k = *k;
                    self.change(move || win_prefs::set_keyboard(k));
                }
                return;
            }
            Slide::Piece | Slide::Side(_) | Slide::Gain(_) => {
                let Some(d) = &mut self.st.desk.detail else { return };
                let id = d.id.clone();
                let f = match s {
                    Slide::Side(n) => {
                        if let Some(x) = d.sides.get_mut(*n as usize) {
                            *x = v;
                        }
                        Fix::Side(*n, v)
                    }
                    Slide::Gain(n) => {
                        let Some(x) = d.gains.get_mut(*n) else { return };
                        x.now = x.from + (x.to - x.from) * v;
                        Fix::Gain(*n, x.now)
                    }
                    _ => {
                        if std::mem::replace(&mut d.muted, false) {
                            let id = id.clone();
                            self.change(move || gear::fix(&id, Fix::Mute(false)));
                        }
                        if let Some(d) = &mut self.st.desk.detail {
                            d.volume = v;
                        }
                        Fix::Volume(v)
                    }
                };
                return self.change(move || gear::fix(&id, f));
            }
            Slide::Mic => {
                let m = &mut self.st.desk.mics;
                let muted = std::mem::replace(&mut m.muted, false);
                m.volume = v;
                return self.change(move || (!muted || audio::mute_mic(false)) && audio::set_mic_volume(v));
            }
            _ => {}
        }
        let Some(to) = &self.to else { return };
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = to.audio.send(audio::Cmd::Volume(v));
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = to.audio.send(audio::Cmd::Session(exe.clone(), v));
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = to.light.send(power::Cmd::Set(*m, v));
            }
            _ => {}
        }
    }

    // ---- The keyboard

    fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        win::cancel_ime(self.win);
        if self.st.field == Some(Field::WifiPassword) {
            self.st.wifi_ask = None;
            self.st.drafts.remove(&Field::WifiPassword);
        }
        if let Some(f) = self.st.field {
            self.commit(f);
        }
        // An empty search is in nobody's interest.
        if self.st.field == Some(Field::Desk) && self.st.draft(Field::Desk).is_empty() {
            self.st.desk.find = false;
        }
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty = true;
    }
    /// Where one looks for something: among the settings that is always there.
    fn search(&self) -> Field {
        if self.room == Room::Tasks {
            Field::Desk
        } else {
            Field::Find
        }
    }
    fn find(&mut self, on: bool) {
        let f = self.search();
        self.st.desk.find = on && f == Field::Desk;
        self.st.drafts.insert(f, TextBox::default());
        self.show_focus(None);
        self.set_field(on.then_some(f));
        self.dirty = true;
    }
    /// Back to the page that led here.
    fn up(&mut self) {
        let Room::Prefs(t) = self.room else { return };
        if !self.st.draft(Field::Find).is_empty() {
            self.find(false);
        } else if self.st.desk.device.is_some() {
            self.act(Act::Desk(Do::Device(None)));
        } else if let Some(t) = t.over(super::prefs::alone(&self.st)) {
            self.act(Act::Desk(Do::Go(t)));
        } else if super::prefs::returns(&self.st) {
            self.act(Act::Desk(Do::Return));
        }
    }
    /// Which page it is when one goes to this. With ours the list at the side becomes ours.
    fn page_for(&mut self, t: Topic) -> Topic {
        if self.st.desk.own.is_none() && t.head(false) == Topic::Own {
            self.st.desk.own = Some(match self.room {
                Room::Prefs(n) if n.head(false) != Topic::Own => n,
                _ => Topic::System,
            });
        }
        t.fit(super::prefs::alone(&self.st))
    }
    fn caret_to(&mut self, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.surface.as_ref().and_then(|s| s.page.edit(f)).map(|(r, q)| (r.x, q)) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left, self.st.rtl), select);
        self.dirty = true;
    }
    fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.st.field.is_none() {
            // Whoever just types is looking for something.
            if c == ' ' || self.focus.is_some() {
                return;
            }
            self.find(true);
        }
        let Some(f) = self.st.field else { return };
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.edited();
    }
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let win = self.win;
        let t = self.st.drafts.entry(f).or_default();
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
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    // What could not be copied stays where it is.
                    if clipboard::write(win, &clipboard::Clip::Text(s)) && k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(s) = clipboard::read_text(win) {
                    t.insert(s.lines().next().unwrap_or(""));
                }
            }
            _ => return false,
        }
        self.edited();
        true
    }
    fn edited(&mut self) {
        self.dirty = true;
        self.wrote();
        // Other things are found now, and the best of them is on top.
        if self.st.field == Some(Field::Find) {
            self.with(|cx, s| s.page.scroll_by(cx, &s.what.clone(), -1e6));
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.st.field.and_then(|f| self.st.drafts.get(&f)).is_some_and(TextBox::composing) {
            return;
        }
        match k {
            VK_F if ctrl => return self.find(true),
            VK_F3 => return self.find(true),
            VK_W if ctrl => {
                self.quit = true;
                return;
            }
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_ESCAPE if self.st.desk.trial.is_some() => return self.end_trial(false),
            VK_RETURN if self.st.desk.trial.is_some() && self.focus.is_none() => return self.end_trial(true),
            VK_ESCAPE => {
                // Whatever is in the hand goes back to its place.
                if self.st.desk.carry.take().is_some() {
                    self.grab = Grab::None;
                    self.dirty = true;
                    return;
                }
                if matches!(self.st.field, Some(Field::WifiPassword | Field::Computer | Field::Device | Field::Chimes | Field::Proxy | Field::Note)) {
                    return self.set_field(None);
                }
                if self.st.desk.find || self.st.field == Some(Field::Find) || !self.st.draft(Field::Find).is_empty() {
                    return self.find(false);
                }
                if let Some(f) = self.st.field {
                    if f == Field::Desk {
                        self.st.drafts.remove(&f);
                    }
                    return self.set_field(None);
                }
                (self.st.desk.on, self.st.desk.sure) = (None, None);
                self.show_focus(None);
                self.dirty = true;
                return;
            }
            VK_BACK if self.st.field.is_none() && self.room != Room::Tasks => return self.up(),
            VK_LEFT if win::held(VK_MENU) => return self.up(),
            VK_RETURN if self.focus.is_none() && self.st.field.is_some_and(|f| self.enter(f)) => return,
            VK_RETURN if matches!(self.st.field, Some(Field::WifiPassword | Field::Computer | Field::Device | Field::Chimes | Field::Proxy | Field::Note)) => return self.submit(),
            VK_RETURN | VK_SPACE if self.focus.is_some() => {
                let act = self.focus.and_then(|p| self.surface.as_ref()?.page.spot(p)).map(|s| s.act.clone());
                return act.into_iter().for_each(|a| self.act(a));
            }
            _ => {}
        }
        if let Some(f) = self.st.field {
            if self.edit_key(f, k, ctrl, shift) {
                return;
            }
        }
        if self.room == Room::Tasks && self.focus.is_none() {
            return self.row_key(k);
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            VK_PRIOR | VK_NEXT => {
                let by = self.units().1 * 0.7 * if k == VK_PRIOR { -1.0 } else { 1.0 };
                self.with(|cx, s| s.page.scroll_by(cx, &s.what.clone(), by));
            }
            _ => {}
        }
    }
    /// Up and down through what runs, and what can be done with it.
    fn row_key(&mut self, k: VIRTUAL_KEY) {
        let (_, h) = self.units();
        let all: Vec<String> = self.rows().into_iter().map(|p| p.0).collect();
        let at = self.st.desk.on.as_ref().and_then(|on| all.iter().position(|k| k == on));
        let page = (h / 60.0) as usize;
        let last = all.len().saturating_sub(1);
        let to = match k {
            VK_DOWN => at.map_or(0, |i| i + 1),
            VK_UP => at.map_or(last, |i| i.saturating_sub(1)),
            VK_NEXT => at.map_or(0, |i| i + page),
            VK_PRIOR => at.map_or(0, |i| i.saturating_sub(page)),
            VK_HOME => 0,
            VK_END => last,
            VK_F5 => return self.ask_meter(TaskAsk::Now),
            VK_DELETE => return self.st.desk.on.clone().into_iter().for_each(|k| self.act(Act::Desk(Do::End(k)))),
            VK_RETURN | VK_LEFT | VK_RIGHT => {
                let Some(on) = self.st.desk.on.clone() else { return };
                let open = self.st.desk.open.contains(&on);
                let many = on.starts_with("session:") || super::tasks::find(&self.st, &on).is_some_and(|(g, one)| one.is_none() && g.procs.len() > 1);
                if many && (k == VK_RETURN || open == (k == VK_LEFT)) {
                    self.act(Act::Desk(Do::Unfold(on)));
                }
                return;
            }
            _ => return,
        };
        if let Some(k) = all.get(to.min(last)) {
            self.st.desk.on = Some(k.clone());
            self.look_closer();
            (self.see, self.dirty) = (true, true);
        }
    }
    fn step(&mut self, by: isize) {
        let Some(s) = &self.surface else { return };
        // The rows have the arrow keys.
        let all: Vec<Place> = s.page.order().into_iter().filter(|p| !matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Desk(Do::Pick(_))))).collect();
        if all.is_empty() {
            return;
        }
        let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
        let now = self.focus.and_then(|f| all.iter().position(|p| *p == f)).or(field);
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            None => 0,
        };
        self.focus_on(all[next]);
    }
    fn go(&mut self, dx: f32, dy: f32) {
        let Some(s) = &self.surface else { return };
        let Some(here) = self.focus.and_then(|p| s.page.place(p)).or_else(|| self.st.field.and_then(|f| s.page.edit(f)).map(|e| e.0)) else { return self.step(1) };
        let all = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?)));
        if let Some(p) = nearest(all, here, dx, dy) {
            self.focus_on(p);
        }
    }
    fn focus_on(&mut self, p: Place) {
        let act = self.surface.as_ref().and_then(|s| s.page.spot(p)).map(|s| s.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            return self.set_field(Some(f));
        }
        if let Some(f @ (Field::Desk | Field::Find)) = self.st.field {
            if self.st.draft(f).is_empty() {
                self.set_field(None);
            } else {
                self.st.field = None;
                self.dirty = true;
            }
        } else if self.st.field.is_some_and(ours::kept) {
            self.set_field(None);
        }
        self.show_focus(Some(p));
    }
    fn show_focus(&mut self, p: Option<Place>) {
        if p.is_none() && self.focus.is_none() {
            return;
        }
        self.focus = p;
        self.focus_name = p.and_then(|p| self.surface.as_ref()?.page.spot(p)).map(|s| s.label.clone()).unwrap_or_default();
        self.with(|cx, s| s.page.focus(cx, &s.what.clone(), p));
        self.publish();
    }
    fn nudge(&mut self, by: f32) -> bool {
        let Some((Act::Slide(s), v)) = self.focus.and_then(|p| self.surface.as_ref()?.page.spot(p)).map(|s| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        true
    }

    // ---- What it does

    fn submit(&mut self) {
        match self.st.field {
            Some(Field::Computer) => {
                let name = self.st.draft(Field::Computer).trim().to_string();
                if !admin::good_name(&name) {
                    return self.say(tr("Only letters, digits and hyphens, at most 15"));
                }
                self.set_field(None);
                if name != self.st.desk.facts.about.name {
                    self.as_admin(Task::Rename(name));
                }
                return;
            }
            Some(Field::Device) => {
                let name = self.st.draft(Field::Device).trim().to_string();
                self.set_field(None);
                if let Some(id) = self.st.desk.device.clone().filter(|_| !name.is_empty()) {
                    self.fix(id, Fix::Rename(name));
                }
                return;
            }
            Some(Field::Chimes) => {
                let name = self.st.draft(Field::Chimes).trim().to_string();
                self.set_field(None);
                if !name.is_empty() {
                    self.change(move || chimes::save(&name));
                    self.ask(|| News::Chimes(Box::new(chimes::chimes())));
                }
                return;
            }
            Some(Field::Note) => return self.manage(Do::Tell),
            Some(Field::Proxy) => {
                let to = self.st.draft(Field::Proxy).trim().to_string();
                self.set_field(None);
                self.change(move || knobs::set_proxy(&to));
                return self.look_again();
            }
            _ => {}
        }
        let word = self.st.draft(Field::WifiPassword).to_string();
        if let (Some(ssid), Some(to)) = (self.st.wifi_ask.take(), &self.to) {
            let _ = to.net.send(net::Cmd::Connect(ssid, Some(word)));
        }
        self.set_field(None);
    }
    fn act(&mut self, act: Act) {
        self.dirty = true;
        let Some(act) = self.ours(act) else { return };
        match act {
            Act::Desk(d) => self.do_it(d),
            Act::Close => {
                self.quit = true;
                gear::stop_watching();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => {
                if !self.enter(f) {
                    self.submit()
                }
            }
            // What is asked for here is always the window of Windows.
            Act::Url(u) => {
                util::thread("open", move || {
                    util::open(&u);
                });
            }
            Act::Session(s) => match s {
                Session::Lock => util::session::lock(),
                Session::SignOut => util::session::sign_out(),
                _ => {}
            },
            Act::Connect(ssid, true) => {
                self.set_field(None);
                self.st.wifi_ask = Some(ssid);
                self.set_field(Some(Field::WifiPassword));
            }
            act => self.device(act),
        }
    }
    /// Acts of the shell's own views that make sense here too.
    fn device(&mut self, act: Act) {
        let Some(to) = &self.to else { return };
        let st = &mut self.st;
        match act {
            Act::Wifi(on) => {
                st.net.wifi = Some(on);
                let _ = to.net.send(net::Cmd::WifiPower(on));
                self.after(Tick::Rescan, 1500);
            }
            Act::Bluetooth(on) => {
                st.net.bluetooth = Some(on);
                let _ = to.net.send(net::Cmd::BluetoothPower(on));
            }
            Act::Connect(ssid, _) => {
                let _ = to.net.send(net::Cmd::Connect(ssid, None));
            }
            Act::Disconnect => {
                let _ = to.net.send(net::Cmd::Disconnect);
            }
            Act::Vpn(name, on) => {
                let _ = to.net.send(net::Cmd::Vpn(name, on));
            }
            Act::Output(id) => {
                st.sound.device.clone_from(&id);
                let _ = to.audio.send(audio::Cmd::Device(id));
            }
            Act::Mute => {
                st.sound.muted ^= true;
                let _ = to.audio.send(audio::Cmd::ToggleMute);
            }
            Act::MuteApp(exe, on) => {
                st.sound.sessions.iter_mut().filter(|s| s.exe == exe).for_each(|s| s.muted = on);
                let _ = to.audio.send(audio::Cmd::SessionMute(exe, on));
            }
            Act::Mode(m) => {
                st.mode = Some(m);
                let _ = to.power.send(power::Pick::Mode(m));
            }
            Act::Plan(id) => {
                st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = to.power.send(power::Pick::Plan(id));
            }
            _ => {}
        }
    }
    fn do_it(&mut self, d: Do) {
        let h = util::hwnd(self.win);
        match d {
            Do::Minimize => unsafe {
                let _ = ShowWindow(h, SW_MINIMIZE);
            },
            Do::Maximize => unsafe {
                let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            },
            Do::Find => self.find(!self.st.desk.find),
            Do::NewTask => {
                util::thread("run", || {
                    taskbar::run_dialog();
                });
            }
            Do::Program(exe) => {
                util::thread("open", move || {
                    util::run(&system32(exe), "", false);
                });
            }

            Do::Screen(i) => {
                if let Some(s) = self.st.desk.screens.screens.get(i) {
                    self.st.desk.screen = s.name.clone();
                }
            }
            Do::Identify => screens::identify(self.st.desk.screens.screens.iter().map(|s| s.name.clone()).collect()),
            Do::Main => {
                let v = display::spots(&self.st.desk);
                self.arrange(smooth_core::screens::from(&v, display::chosen(&self.st.desk)));
            }
            Do::Size(w, h) => {
                let Some(s) = self.screen() else { return };
                // As fast as it is now, or else as fast as it can.
                let v = display::rates(&s, w, h);
                let Some(hz) = v.iter().find(|r| **r == s.hz).or(v.first()) else { return };
                self.try_mode(w, h, *hz, s.turn);
            }
            Do::Rate(hz) => {
                let Some(s) = self.screen() else { return };
                self.try_mode(s.at.w as u32, s.at.h as u32, hz, s.turn);
            }
            Do::Turn(t) => {
                let Some(s) = self.screen() else { return };
                let (w, h) = (s.at.w as u32, s.at.h as u32);
                let (w, h) = if t % 2 == s.turn % 2 { (w, h) } else { (h, w) };
                self.try_mode(w, h, s.hz, t);
            }
            Do::Scale(p) => {
                let Some(s) = self.screen().filter(|s| s.scale != p) else { return };
                self.change_screens(false, move || screens::set_scale(&s.name, p));
            }
            Do::Hdr(on) => {
                let Some(s) = self.screen() else { return };
                self.change_screens(false, move || screens::set_hdr(&s.name, on));
            }
            Do::Together(t) => {
                let Some(s) = self.screen() else { return };
                if t != self.st.desk.screens.together {
                    self.change_screens(true, move || screens::try_together(t, &s.name));
                }
            }
            Do::Keep => self.end_trial(true),
            Do::Undo => self.end_trial(false),

            Do::Theme(i) => {
                let Some(t) = self.st.desk.colours.themes.get(i).cloned() else { return };
                self.stop_the_sun();
                self.st.desk.mix = None;
                for (n, t) in self.st.desk.colours.themes.iter_mut().enumerate() {
                    t.on = n == i;
                }
                self.follow(t.looks.is_none_or(|l| l.colour.is_some()));
                self.recolour(move || themes::choose(t.n, t.name));
            }
            Do::Accent(c) => {
                self.st.desk.mix = None;
                self.paint_with(c);
            }
            Do::AutoAccent => {
                (self.st.desk.mix, self.st.desk.colours.auto) = (None, true);
                self.follow(false);
                self.recolour(themes::set_auto);
            }
            Do::ShowAccent(titles, on) => {
                let c = &mut self.st.desk.colours;
                *(if titles { &mut c.on_titles } else { &mut c.on_taskbar }) = on;
                self.recolour(move || themes::show_accent(titles, on));
            }
            Do::Dark(apps, on) => {
                self.stop_the_sun();
                let c = &mut self.st.desk.colours;
                *(if apps { &mut c.apps_dark } else { &mut c.windows_dark }) = on;
                self.recolour(move || win_prefs::set_dark_for(apps, on));
            }

            Do::Pick(k) => {
                self.set_field(None);
                self.st.desk.on = Some(k);
                self.look_closer();
            }
            Do::Unfold(k) => {
                if !self.st.desk.open.remove(&k) {
                    self.st.desk.open.insert(k);
                }
            }
            Do::Fold(input) => {
                self.st.desk.unfolded[input as usize] ^= true;
                self.keep();
            }
            Do::End(k) => self.end(k),
            Do::Place(exe) => {
                let ours = self.st.cfg.general.replace_files;
                util::thread("open", move || {
                    if !ours || !crate::folders::open(&exe) {
                        util::reveal(&exe);
                    }
                });
            }

            Do::Go(t) => {
                let t = self.page_for(t);
                self.find(false);
                self.st.drafts.remove(&Field::Desk);
                self.st.desk.sure = None;
                self.room = Room::Prefs(t);
                self.look_at_us();
                self.demand();
                self.call();
            }
            Do::Return => {
                let t = self.st.desk.own.take().unwrap_or(Topic::System);
                self.act(Act::Desk(Do::Go(t)));
            }
            Do::Reset(p) => {
                if self.sure(reset_key(p)) {
                    self.set(|c| *c = c.reset(&crate::views::settings::reset(p).1));
                }
            }
            Do::Part(p, v) => self.part(p, v),
            Do::Paper(p) => {
                self.st.desk.facts.paper = Some(p.clone());
                self.change(move || wallpaper::set_all(&p));
            }
            Do::Browse => {
                let link = self.link.clone();
                util::thread("picture", move || {
                    let Some(p) = crate::pick::picture() else { return };
                    if !wallpaper::set_all(&p) {
                        return link.send(Msg::Desk(News::Refused));
                    }
                    link.send(Msg::Desk(News::Facts(Box::new(facts()))));
                    link.send(Msg::Wallpapers(wallpaper::choices(60)));
                });
            }
            Do::Transparency(on) => {
                self.st.look.transparency = on;
                self.change(move || win_prefs::set_transparency(on));
                self.restyle();
            }
            Do::Animations(on) => {
                self.st.look.animations = on;
                self.change(move || win_prefs::set_animations(on));
                self.restyle();
            }
            Do::Wheel(n) => {
                self.st.desk.facts.mouse.lines = n;
                self.change(move || win_prefs::set_wheel(n));
            }
            Do::Swap(on) => {
                self.st.desk.facts.mouse.swapped = on;
                self.change(move || win_prefs::swap_buttons(on));
            }
            Do::Aid(a, on) => {
                let f = &mut self.st.desk.facts;
                match a {
                    win_prefs::Aid::Sticky => f.sticky = on,
                    win_prefs::Aid::Toggle => f.toggle = on,
                    win_prefs::Aid::Filter => f.filter = on,
                }
                self.change(move || win_prefs::set_aid(a, on));
            }
            Do::Wait(battery, screen, secs) => {
                let f = &mut self.st.desk.facts;
                let Some(w) = (if battery { &mut f.on_battery } else { &mut f.waits }) else { return };
                *(if screen { &mut w.screen } else { &mut w.sleep }) = secs;
                let w = *w;
                self.change(move || win_prefs::set_waits(battery, w));
            }
            Do::Starting(on) => (self.st.desk.starting, self.st.desk.sure) = (on, None),
            Do::Start(n, on) => {
                if let Some(s) = self.st.desk.facts.starters.get_mut(n) {
                    s.on = on;
                    let s = s.clone();
                    if s.shared {
                        return self.as_admin(Task::Start(s.key(), on));
                    }
                    self.change(move || win_prefs::let_start(&s, on));
                }
            }
            Do::Remove(id) => {
                if self.sure(id.clone()) {
                    if let Some(a) = self.st.app(&id).cloned() {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name));
                        jobs::uninstall(&self.link, a);
                    }
                }
            }
            d if self.room == Room::Tasks => self.manage(d),
            d => self.adjust(d),
        }
    }
    /// What the pages with one switch after another ask for.
    fn adjust(&mut self, d: Do) {
        let f = &mut self.st.desk.facts;
        match d {
            Do::Knob(k, on) => {
                if on {
                    f.knobs.insert(k);
                } else {
                    f.knobs.remove(&k);
                }
                self.change(move || k.set(on));
            }
            Do::Lets(id, what, on) => {
                let at = smooth_platform::notify::Leave::ALL.iter().position(|l| *l == what);
                if let (Some(t), Some(at)) = (self.st.desk.talkers.iter_mut().find(|t| t.aumid == id), at) {
                    t.leave[at] = on;
                }
                self.change(move || what.set(&id, on));
            }
            Do::Night(on) => {
                if let Some(n) = &mut f.night {
                    n.0 = on;
                }
                self.change(move || knobs::turn_night(on));
            }
            Do::NightPlan(n) => {
                if let Some(x) = &mut f.night {
                    x.1 = n;
                }
                self.change(move || knobs::set_night(&n));
                // It may begin or end with that.
                self.after(Tick::Look, 1500);
            }
            Do::Right(r, app, on) => {
                if let Some((_, c)) = f.rights.iter_mut().find(|x| x.0 == r) {
                    match &app {
                        None => c.on = on,
                        Some(a) => c.apps.iter_mut().filter(|x| x.0 == *a).for_each(|x| x.1 = on),
                    }
                }
                self.change(move || knobs::set_consent(r, app.as_deref(), on));
            }
            Do::SenseEvery(n) => {
                f.sense.0 = n;
                self.change(move || knobs::set_sense_every(n));
            }
            Do::SenseBin(n) => {
                f.sense.1 = n;
                self.change(move || knobs::set_sense_bin(n));
            }
            Do::CleanTemp | Do::EmptyBin => {
                let temp = d == Do::CleanTemp;
                if self.sure(if temp { "temp" } else { "bin" }.into()) {
                    self.st.desk.space = None;
                    let link = self.link.clone();
                    util::thread("clean", move || {
                        if !(if temp { space::clean_temp() } else { space::empty_bin() }) {
                            link.send(Msg::Desk(News::Refused));
                        }
                        link.send(Msg::Desk(News::Space(Box::new(space::look()))));
                    });
                }
            }
            Do::Folder(p) => {
                let ours = self.st.cfg.general.replace_files;
                util::thread("open", move || {
                    if !ours || !crate::folders::open(&p) {
                        util::open(&p);
                    }
                });
            }
            Do::LookForUpdates => self.look_for_updates(true),
            Do::Admin(t) => {
                match t {
                    Task::InstallUpdates => self.st.desk.busy = Some(Busy::Install),
                    Task::AutoTime(on) => f.clock.auto = on,
                    Task::AutoZone(on) => f.clock.auto_zone = on,
                    Task::Dial(d, v) => drop(f.dials.insert(d, v)),
                    Task::Camera(ref id, on) => self.st.desk.cameras.iter_mut().filter(|c| c.id == *id).for_each(|c| c.on = on),
                    _ => {}
                }
                self.as_admin(t);
            }
            Do::Restart => {
                if self.sure("restart".into()) {
                    util::session::restart(false);
                }
            }
            Do::Zone(z) => {
                f.clock.zone.clone_from(&z);
                self.change(move || clock::set_zone(&z));
            }
            Do::Panel(p) => {
                let (exe, args) = p.split_once(' ').unwrap_or((p, ""));
                util::thread("open", move || {
                    util::run(&system32(exe), args, false);
                });
            }
            Do::Precise(on) => {
                f.precise = on;
                self.change(move || win_prefs::set_precise(on));
            }
            Do::Keyboard(k) => {
                f.keyboard = k;
                self.change(move || win_prefs::set_keyboard(k));
            }
            Do::Pointer(n) => {
                f.pointer = n;
                self.change(move || win_prefs::set_pointer(n));
            }
            Do::Contrast(on) => {
                f.contrast = on;
                self.change(move || win_prefs::set_contrast(on));
            }
            Do::Nearby(on) => {
                self.st.desk.seeking = on;
                if !on {
                    return pair::stop();
                }
                self.st.desk.nearby = Some(vec![]);
                let post = self.link.post(|h| Msg::Desk(News::Pair(h)));
                util::thread("nearby", move || pair::look(post));
            }
            Do::Join(id, name) => {
                pair::stop();
                (self.st.desk.seeking, self.st.desk.joining) = (false, Some(id.clone()));
                let post = self.link.post(|h| Msg::Desk(News::Pair(h)));
                util::thread("join", move || pair::join(&id, name, post));
            }
            Do::Same(yes) => {
                self.st.desk.pin = None;
                pair::answer(yes);
            }
            Do::Forget(name) => {
                if self.sure(name.clone()) {
                    let ids = self.st.net.devices.iter().find(|d| d.name == name).map(|d| d.ids.clone()).unwrap_or_default();
                    self.st.net.devices.retain(|d| d.name != name);
                    self.change(move || pair::part(&ids));
                }
            }
            Do::Printer(name) => {
                self.st.desk.printers.iter_mut().for_each(|p| p.usual = p.name == name);
                self.change(move || printers::set_usual(&name));
            }
            Do::Queue(name) => {
                util::thread("open", move || {
                    printers::queue(&name);
                });
            }
            Do::AddPrinter => util::thread("open", || {
                printers::add();
            }),
            Do::Hotspot(on) => {
                if let Some(h) = &mut self.st.desk.hotspot {
                    h.0 = on;
                }
                self.change(move || net::set_hotspot(on));
                self.ask(|| News::Hotspot(net::hotspot()));
            }
            Do::Flight(on) => {
                for (there, act) in [(self.st.net.wifi, Act::Wifi(!on)), (self.st.net.bluetooth, Act::Bluetooth(!on))] {
                    if there.is_some() {
                        self.device(act);
                    }
                }
            }
            Do::Mic(id) => {
                self.st.desk.mics.device.clone_from(&id);
                self.change(move || audio::listen_with(&id));
                self.ask(|| News::Mics(audio::mics()));
            }
            Do::Output(id) => {
                self.st.sound.device.clone_from(&id);
                self.fix(id, Fix::Use);
            }
            Do::Device(id) => {
                self.set_field(None);
                (self.st.desk.device, self.st.desk.testing) = (id, false);
                self.with(|cx, s| s.page.scroll_by(cx, &s.what.clone(), -1e6));
                self.look_at_gear();
                self.measure();
            }
            Do::Fix(id, f) => self.fix(id, f),
            Do::Ring(id) => {
                let link = self.link.clone();
                util::thread("bell", move || {
                    if !gear::ring(&id) {
                        link.send(Msg::Desk(News::Refused));
                    }
                });
            }
            Do::TestMic(on) => {
                self.st.desk.testing = on;
                self.measure();
            }
            Do::Route(exe, input, id) => {
                if let Some(r) = self.st.desk.routes.get_mut(&exe) {
                    r.to[input as usize].clone_from(&id);
                    let pids = r.pids.clone();
                    self.change(move || gear::send(&pids, input, &id));
                    self.look_at_gear();
                }
            }
            Do::ResetMix => {
                self.change(gear::reset);
                self.look_at_gear();
                if let Some(to) = &self.to {
                    let _ = to.audio.send(audio::Cmd::Refresh);
                }
            }
            Do::InCalls(how) => {
                if let Some(c) = &mut self.st.desk.chimes {
                    c.in_calls = how;
                }
                self.change(move || chimes::set_in_calls(how));
            }
            Do::StartupSound(on) => {
                if let Some(c) = &mut self.st.desk.chimes {
                    c.startup = on;
                }
                self.change(move || chimes::set_startup(on));
            }
            Do::ChimeSet(set) => {
                self.change(move || chimes::choose(&set));
                self.ask(|| News::Chimes(Box::new(chimes::chimes())));
            }
            Do::DeleteChimes(set) => {
                if self.sure(format!("chimes:{set}")) {
                    self.change(move || chimes::delete(&set));
                    self.ask(|| News::Chimes(Box::new(chimes::chimes())));
                }
            }
            Do::Chime(app, key, file) => {
                if !file.is_empty() {
                    chimes::play(&file);
                }
                self.change(move || chimes::change(&app, &key, &file));
                self.ask(|| News::Chimes(Box::new(chimes::chimes())));
            }
            Do::FindChime(app, key) => {
                let link = self.link.clone();
                util::thread("sound", move || {
                    let Some(file) = crate::pick::sound() else { return };
                    link.send(Msg::Desk(if chimes::change(&app, &key, &file) { News::Chimes(Box::new(chimes::chimes())) } else { News::Refused }));
                });
            }
            Do::PlayChime(file) => {
                chimes::play(&file);
            }
            Do::Driver(instance) => {
                util::run(&super::system32("rundll32.exe"), &format!("devmgr.dll,DeviceProperties_RunDLL /DeviceID \"{instance}\""), false);
            }
            Do::MuteMic(on) => {
                self.st.desk.mics.muted = on;
                self.change(move || audio::mute_mic(on));
            }
            Do::LockPaper => {
                let link = self.link.clone();
                util::thread("picture", move || {
                    let Some(p) = crate::pick::picture() else { return };
                    if !wallpaper::set_lock(&p) {
                        link.send(Msg::Desk(News::Refused));
                    }
                });
            }
            Do::Dial(d, v) => {
                f.dials.insert(d, v);
                self.change(move || d.set(v));
            }
            Do::Card(app, v) => {
                match v {
                    Some(v) => f.cards.iter_mut().filter(|c| c.0 == app).for_each(|c| c.1 = v),
                    None => f.cards.retain(|c| c.0 != app),
                }
                self.change(move || dials::set_card(&app, v));
            }
            Do::AddCard => {
                let link = self.link.clone();
                util::thread("card", move || {
                    let Some(app) = crate::pick::program() else { return };
                    // One that is there already keeps what it has.
                    if dials::cards().iter().all(|c| !c.0.eq_ignore_ascii_case(&app)) && !dials::set_card(&app, Some(0)) {
                        return link.send(Msg::Desk(News::Refused));
                    }
                    link.send(Msg::Desk(News::Names(vec![(app.clone(), wins::describe(&app))])));
                    link.send(Msg::Desk(News::Facts(Box::new(facts()))));
                });
            }
            Do::Contrasts(which) => {
                f.contrast = which.is_some();
                for (n, t) in self.st.desk.colours.contrasts.iter_mut().enumerate() {
                    t.on = which == Some(n);
                }
                match which.and_then(|n| self.st.desk.colours.contrasts.get(n)).cloned() {
                    Some(t) => self.recolour(move || themes::choose(t.n, t.name)),
                    None => self.recolour(|| win_prefs::set_contrast(false)),
                }
            }
            Do::Saver(p) => {
                f.saver.clone_from(&p);
                self.change(move || region::set_saver(p.as_deref()));
            }
            Do::ShowSaver(p) => {
                util::thread("saver", move || {
                    util::run(&if p.contains('\\') { p } else { system32(&p) }, "/s", false);
                });
            }
            Do::Local(x) => {
                use region as r;
                let now = &mut f.region;
                match x.clone() {
                    // The next time somebody signs in.
                    Local::Display(_) => {}
                    Local::Prefer(t) => now.languages.sort_by_key(|l| l.0 != t),
                    Local::Forget(t) => now.languages.retain(|l| l.0 != t),
                    Local::Country(c) => now.country = c,
                    Local::Format(t) => now.format = t,
                    Local::FirstDay(d) => now.first_day = d,
                    Local::Date(p) => now.date = p,
                    Local::Time(p) => now.time = p,
                }
                self.change(move || match &x {
                    Local::Display(t) => r::set_display(t),
                    Local::Prefer(t) => r::prefer(t),
                    Local::Forget(t) => r::forget(t),
                    Local::Country(c) => r::set_country(c),
                    Local::Format(t) => r::set_format(t),
                    Local::FirstDay(d) => r::set_first_day(*d),
                    Local::Date(p) => r::set_date(p),
                    Local::Time(p) => r::set_time(p),
                });
                // One of them changes what the others can be.
                self.look_again();
            }
            Do::Renew => {
                util::thread("open", || {
                    // Newer versions of Windows only do it from their own page.
                    let exe = system32("systemreset.exe");
                    if std::path::Path::new(&exe).exists() {
                        util::run(&exe, "-factoryreset", false);
                    } else {
                        util::open("ms-settings:recovery");
                    }
                });
            }
            Do::Repair => {
                if self.sure("repair".into()) {
                    util::session::restart(true);
                }
            }
            Do::Write(field) => {
                let d = &self.st.desk;
                let now = match field {
                    Field::Proxy => d.facts.proxy.clone(),
                    Field::Device => d.device.as_ref().and_then(|id| d.piece(id)).map(|p| p.name.clone()).unwrap_or_default(),
                    Field::Chimes => String::new(),
                    _ => d.facts.about.name.clone(),
                };
                self.st.drafts.insert(field, TextBox::new(&now));
                self.set_field(Some(field));
            }
            _ => {}
        }
    }
    /// Ask Windows something that may take a moment.
    fn ask(&self, f: impl FnOnce() -> News + Send + 'static) {
        let link = self.link.clone();
        let _ = self.work.send(Box::new(move || link.send(Msg::Desk(f()))));
    }
    /// Beside everything else: installing takes as long as it takes.
    fn as_admin(&mut self, t: Task) {
        let link = self.link.clone();
        util::thread("admin", move || {
            let ok = t.ask();
            link.send(Msg::Desk(News::Worked(t, ok)));
        });
    }
    fn worked(&mut self, t: Task, ok: bool) {
        if !ok {
            self.say(tr("That did not work"));
        }
        match t {
            Task::InstallUpdates | Task::PauseUpdates(_) => self.look_for_updates(false),
            Task::Rename(_) if ok => self.say(tr("The new name takes effect after a restart")),
            Task::SetClock if ok => self.say(tr("The clock is synced")),
            Task::Camera(..) => self.ask(|| News::Cameras(cameras::cameras())),
            _ => {}
        }
        self.look_again();
        self.ask_meter(TaskAsk::Now);
    }
    fn look_for_updates(&mut self, online: bool) {
        self.st.desk.busy = Some(Busy::Look);
        let link = self.link.clone();
        util::thread("updates", move || link.send(Msg::Desk(News::Updates(updates::look(online).ok().map(Box::new)))));
    }
    fn look_at_space(&self) {
        let link = self.link.clone();
        util::thread("space", move || link.send(Msg::Desk(News::Space(Box::new(space::look())))));
    }
    fn heard(&mut self, h: Heard) {
        let d = &mut self.st.desk;
        match h {
            Heard::Found(id, name) => {
                let v = d.nearby.get_or_insert_default();
                if !v.iter().any(|x| x.0 == id || x.1 == name) {
                    v.push((id, name));
                }
            }
            Heard::Over => d.seeking = false,
            Heard::Same(pin) => d.pin = Some((pin, true)),
            Heard::Type(pin) => d.pin = Some((pin, false)),
            Heard::Joined(name, ok) => {
                (d.pin, d.joining) = (None, None);
                if ok {
                    d.nearby = None;
                }
                self.say(&format!("{name}: {}", if ok { tr("Connected") } else { tr("Could not connect") }));
                self.demand();
            }
        }
    }
    fn end(&mut self, key: String) {
        use smooth_core::procs::Kind;
        let Some((g, one)) = super::tasks::find(&self.st, &key) else { return };
        if one.is_none() && super::tools::is_explorer(g) {
            return crate::acts::restart_explorer();
        }
        let Some((name, mut who)) = super::tasks::meant(&self.st, &key) else { return };
        if one.is_none() && g.kind == Kind::App {
            let all: HashMap<u32, &Proc> = self.st.desk.groups.iter().flat_map(|g| &g.procs).map(|p| (p.pid, p)).collect();
            let first = who.iter().flat_map(|w| smooth_core::tasks::starters(w.0, |p| all.get(&p).map(|p| (p.parent, p.exe.clone())))).collect::<Vec<_>>();
            for p in first.iter().rev().filter_map(|p| all.get(p)) {
                who.retain(|w| w.0 != p.pid);
                who.insert(0, (p.pid, p.created));
            }
        }
        // Without some of them Windows does not work as it should.
        let risky = g.kind == Kind::Windows;
        if risky && one.is_none() && who.len() > 1 || risky && !self.sure(key) {
            return;
        }
        self.ask_meter(TaskAsk::Change(name, who, Change::End));
    }
    /// The shell changes itself. If it does not run, it finds the new settings when it starts.
    fn part(&mut self, p: Part, v: u8) {
        self.set(|c| p.apply(c, v));
        if p == Part::Theme {
            let dark = match v {
                2 => crate::app::night(&self.st.cfg),
                v => v == 1,
            };
            self.st.desk.facts.dark = dark;
            self.change(move || win_prefs::set_dark(dark));
        }
    }
}

// Numbers for places, as screen readers know them.
const BODY: usize = 1 << 20;
fn number(p: Place) -> usize {
    match p {
        Place::Chrome(n) => 16 + n,
        Place::Body(n) | Place::Day(n) => BODY + n,
    }
}
fn place(id: usize) -> Option<Place> {
    match id {
        BODY.. => Some(Place::Body(id - BODY)),
        _ => id.checked_sub(16).map(Place::Chrome),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_number_stands_for_one_place() {
        for p in [Place::Chrome(0), Place::Chrome(40), Place::Body(0), Place::Body(900)] {
            assert_eq!(place(number(p)), Some(p));
        }
        assert_eq!(place(1), None);
    }
}
