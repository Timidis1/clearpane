//! The Task Manager and the settings of Windows, as windows of their own. Both are programs beside the shell: they
//! draw with its views and its surface, and end when their window is closed.
mod display;
mod meters;
mod pages;
mod prefs;
mod run;
mod sound;
mod tasks;
mod themes;
mod tools;

pub use meters::Big;
pub use prefs::demo_prefs;
pub use run::{run, IDS};
pub use tasks::{demo_tasks, Leaf};

use crate::files::frame::TOP;
use crate::state::*;
use crate::ui::*;

use smooth_core::config::{Config, Theme};
use smooth_core::i18n::tr;
use smooth_core::night::Night;
use smooth_core::procs::{By, Group};
use smooth_core::store::Manager;
use smooth_core::{rect, Rect};
use smooth_platform::admin::Task;
use smooth_platform::audio::Mics;
use smooth_platform::cameras::Camera;
use smooth_platform::chimes::Chimes;
use smooth_platform::clock::Clock;
use smooth_platform::dials::Dial;
use smooth_platform::gear::{Detail, Fix, Gear, Route};
use smooth_platform::knobs::{Consent, Knob, Right};
use smooth_platform::machine::Machine;
use smooth_platform::pair::Heard;
use smooth_platform::printers::Printer;
use smooth_platform::program::{About, Change, Who};
use smooth_platform::region::Region;
use smooth_platform::services::{Service, Turn};
use smooth_platform::sessions::Session as Seat;
use smooth_platform::space::Space;
use smooth_platform::updates::Updates;
use smooth_platform::usage::Used;
use smooth_platform::{prefs as win_prefs, screens as win_screens, tasks as win_tasks, themes as win_themes};
use std::collections::{HashMap, HashSet, VecDeque};

use windows::core::{w, PCWSTR};

pub const TASKS: PCWSTR = w!("ClearpaneTasks");
pub const PREFS: PCWSTR = w!("ClearpaneSettings");
pub const CORNER: f32 = 22.0;
/// Between the edge of the window and what is in it.
const MARGIN: f32 = 13.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    Tasks,
    Prefs(Topic),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    // The list at the side, in the order of Windows.
    System,
    Bluetooth,
    Internet,
    Personal,
    Apps,
    Account,
    Time,
    Gaming,
    Access,
    Privacy,
    Updates,
    /// What only we have.
    Own,
    // Under the system.
    Display,
    Sound,
    Alerts,
    Power,
    Storage,
    Tasking,
    Clips,
    Recover,
    About,
    // Under one of the others.
    Graphics,
    Mouse,
    Cameras,
    Region,
    Options,
    // Under personalization.
    Paper,
    Colors,
    Themes,
    Lock,
    Start,
    Bar,
    Islands,
    Icons,
    Fonts,
    Glass,
    Motion,
    Home,
    Quick,
    // Under our own.
    General,
    Keys,
    Feeds,
    Sports,
    Discord,
    Ai,
    Version,
}
impl Topic {
    pub const ALL: [Topic; 46] = [
        Topic::System,
        Topic::Bluetooth,
        Topic::Internet,
        Topic::Personal,
        Topic::Apps,
        Topic::Account,
        Topic::Time,
        Topic::Gaming,
        Topic::Access,
        Topic::Privacy,
        Topic::Updates,
        Topic::Own,
        Topic::Display,
        Topic::Sound,
        Topic::Alerts,
        Topic::Power,
        Topic::Storage,
        Topic::Tasking,
        Topic::Clips,
        Topic::Recover,
        Topic::About,
        Topic::Graphics,
        Topic::Mouse,
        Topic::Cameras,
        Topic::Region,
        Topic::Options,
        Topic::Paper,
        Topic::Colors,
        Topic::Themes,
        Topic::Lock,
        Topic::Start,
        Topic::Bar,
        Topic::Islands,
        Topic::Icons,
        Topic::Fonts,
        Topic::Glass,
        Topic::Motion,
        Topic::Home,
        Topic::Quick,
        Topic::General,
        Topic::Keys,
        Topic::Feeds,
        Topic::Sports,
        Topic::Discord,
        Topic::Ai,
        Topic::Version,
    ];
    /// Those in the list at the side.
    pub fn main() -> &'static [Topic] {
        &Topic::ALL[..12]
    }
    /// The pages one gets to from here.
    pub fn parts(self) -> &'static [Topic] {
        match self {
            Topic::System => &[Topic::Display, Topic::Sound, Topic::Alerts, Topic::Power, Topic::Storage, Topic::Tasking, Topic::Clips, Topic::Recover, Topic::About],
            Topic::Bluetooth => &[Topic::Mouse, Topic::Cameras],
            Topic::Time => &[Topic::Region],
            Topic::Display => &[Topic::Graphics],
            Topic::Updates => &[Topic::Options],
            // The three about the taskbar lead to each other.
            Topic::Personal => &[Topic::Paper, Topic::Colors, Topic::Themes, Topic::Lock, Topic::Start, Topic::Bar, Topic::Fonts, Topic::Glass, Topic::Motion, Topic::Home, Topic::Quick],
            Topic::Own => &[Topic::General, Topic::Keys, Topic::Feeds, Topic::Sports, Topic::Discord, Topic::Ai, Topic::Version],
            _ => &[],
        }
    }
    /// Where a page is found, unless it is in the list at the side.
    pub fn under(self) -> Option<Topic> {
        match self {
            Topic::Islands | Topic::Icons => Some(Topic::Personal),
            t => Topic::ALL.into_iter().find(|g| g.parts().contains(&t)),
        }
    }
    /// The one in the list at the side that leads there.
    pub fn head(self, alone: bool) -> Topic {
        self.over(alone).map_or(self, |t| t.head(alone))
    }
    /// The list at the side for those who keep the settings of Windows: only what Clearpane has.
    pub const ALONE: [Topic; 14] = [
        Topic::General,
        Topic::Personal,
        Topic::Alerts,
        Topic::Tasking,
        Topic::Clips,
        Topic::Time,
        Topic::Gaming,
        Topic::Privacy,
        Topic::Keys,
        Topic::Feeds,
        Topic::Sports,
        Topic::Discord,
        Topic::Ai,
        Topic::Version,
    ];
    pub fn list(alone: bool) -> &'static [Topic] {
        if alone {
            &Topic::ALONE
        } else {
            Topic::main()
        }
    }
    /// This page, or the first one if there is only ours and it is none of them.
    pub fn fit(self, alone: bool) -> Topic {
        if alone && self != Topic::Personal && self.ours().is_none() {
            Topic::General
        } else {
            self
        }
    }
    /// The page above it in that list.
    pub fn over(self, alone: bool) -> Option<Topic> {
        self.under().filter(|u| !alone || *u == Topic::Personal)
    }
    /// What Clearpane itself has to set there.
    pub fn ours(self) -> Option<Page> {
        Some(match self {
            Topic::Alerts => Page::Alerts,
            Topic::Tasking => Page::Switcher,
            Topic::Clips => Page::Clips,
            Topic::Time => Page::Time,
            Topic::Gaming => Page::Games,
            Topic::Privacy => Page::Privacy,
            Topic::Start => Page::Search,
            Topic::Bar => Page::Bar,
            Topic::Islands => Page::Islands,
            Topic::Icons => Page::Apps,
            Topic::Fonts => Page::Fonts,
            Topic::Glass => Page::Look,
            Topic::Colors => Page::Colours,
            Topic::Motion => Page::Motion,
            Topic::Home => Page::Home,
            Topic::Quick => Page::Quick,
            Topic::General => Page::General,
            Topic::Keys => Page::Keys,
            Topic::Feeds => Page::Feeds,
            Topic::Sports => Page::Sports,
            Topic::Discord => Page::Discord,
            Topic::Ai => Page::Ai,
            Topic::Version => Page::About,
            _ => return None,
        })
    }
    pub fn of(p: Page) -> Topic {
        Topic::ALL.into_iter().find(|t| t.ours() == Some(p)).unwrap_or(Topic::Own)
    }
    pub fn word(self) -> &'static str {
        match self {
            Topic::System => "system",
            Topic::Bluetooth => "bluetooth",
            Topic::Internet => "internet",
            Topic::Personal => "personalization",
            Topic::Apps => "apps",
            Topic::Account => "account",
            Topic::Time => "time",
            Topic::Gaming => "gaming",
            Topic::Access => "accessibility",
            Topic::Privacy => "privacy",
            Topic::Updates => "updates",
            Topic::Own => "clearpane",
            Topic::Display => "display",
            Topic::Sound => "sound",
            Topic::Alerts => "notifications",
            Topic::Power => "power",
            Topic::Storage => "storage",
            Topic::Tasking => "multitasking",
            Topic::Clips => "clipboard",
            Topic::Recover => "recovery",
            Topic::Graphics => "graphics",
            Topic::Mouse => "mouse",
            Topic::Cameras => "cameras",
            Topic::Region => "region",
            Topic::Options => "update-options",
            Topic::About => "about",
            Topic::Paper => "background",
            Topic::Colors => "colors",
            Topic::Themes => "themes",
            Topic::Lock => "lockscreen",
            Topic::Start => "start",
            Topic::Bar => "taskbar",
            Topic::Islands => "islands",
            Topic::Icons => "icons",
            Topic::Fonts => "fonts",
            Topic::Glass => "glass",
            Topic::Motion => "animations",
            Topic::Home => "home",
            Topic::Quick => "quick",
            Topic::General => "general",
            Topic::Keys => "shortcuts",
            Topic::Feeds => "weather",
            Topic::Sports => "sports",
            Topic::Discord => "discord",
            Topic::Ai => "limits",
            Topic::Version => "version",
        }
    }
    pub fn from_word(s: &str) -> Option<Topic> {
        Topic::ALL.into_iter().find(|t| t.word() == s)
    }
}

/// What follows from a choice about Windows for our own look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 0 light, 1 dark, 2 with the sun.
    Theme,
    /// 0 from the wallpaper, 1 the one of Windows.
    Accent,
}
impl Part {
    pub fn is(self, c: &Config) -> bool {
        match self {
            Part::Theme => c.look.sun,
            Part::Accent => c.look.accent == "windows",
        }
    }
    pub fn apply(self, c: &mut Config, v: u8) {
        match self {
            Part::Accent => c.look.accent = if v != 0 { "windows".into() } else { String::new() },
            // The shell goes along with whatever Windows does.
            Part::Theme => (c.look.sun, c.look.theme) = (v == 2, Theme::Auto),
        }
    }
}

/// What the page is called that has these settings.
pub fn name_of(p: Page) -> &'static str {
    prefs::topic(Topic::of(p)).1
}
/// By this it is known whether somebody was asked about starting over.
pub fn reset_key(p: Page) -> String {
    format!("reset:{p:?}")
}

/// What a press in one of these windows does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Minimize,
    Maximize,
    Find,
    /// Open the big one of a part, or close it.
    Big(Option<(Big, usize)>),
    ByCore(bool),
    CopyFacts,
    Leaf(Leaf),
    /// By which column.
    Order(usize),
    More,
    Eco(bool),
    Rank(usize),
    Cores(u64),
    Pretend(bool),
    EndTree(u32),
    Dump(u32),
    Waits(u32),
    Properties(String),
    Online(String),
    ToDetails(u32),
    ToServices(u32),
    Service(String, Turn),
    Leave(u32),
    SignOut(u32),
    Tell,
    OnTop(bool),
    Pace(u32),
    First(usize),
    Pick(String),
    Unfold(String),
    /// Fold the output, or the input, or open it again.
    Fold(bool),
    End(String),
    Place(String),
    NewTask,
    Go(Topic),
    /// From our own pages to where one was among those of Windows.
    Return,
    /// Our own settings of a page start over.
    Reset(Page),
    Part(Part, u8),
    Paper(String),
    Browse,
    Transparency(bool),
    Animations(bool),
    Wheel(u32),
    Swap(bool),
    Aid(win_prefs::Aid, bool),
    /// On battery, the screen rather than sleep, and seconds.
    Wait(bool, bool, u32),
    Starting(bool),
    Start(usize, bool),
    Remove(String),
    Program(&'static str),
    /// One of the screens, by its place in the list; what follows is about the chosen one.
    Screen(usize),
    Identify,
    Main,
    Size(u32, u32),
    Rate(u32),
    Turn(u32),
    Scale(u32),
    Hdr(bool),
    Together(win_screens::Together),
    Keep,
    Undo,
    /// One of the themes, by its place in the list.
    Theme(usize),
    Accent(u32),
    AutoAccent,
    /// On title bars rather than Start and the taskbar.
    ShowAccent(bool, bool),
    /// Apps rather than Windows itself.
    Dark(bool, bool),

    Knob(Knob, bool),
    Night(bool),
    NightPlan(Night),
    /// What an app may do with its notifications.
    Lets(String, smooth_platform::notify::Leave, bool),
    /// What apps may use, for all of them or only one.
    Right(Right, Option<String>, bool),
    /// In days.
    SenseEvery(u32),
    SenseBin(u32),
    CleanTemp,
    EmptyBin,
    Folder(String),
    LookForUpdates,
    /// Windows asks first whether it may.
    Admin(Task),
    Restart,
    Zone(String),
    /// A window of the old control panel or another program of Windows, with what it is told.
    Panel(&'static str),
    Precise(bool),
    Keyboard(win_prefs::Keyboard),
    Pointer(u32),
    Contrast(bool),
    /// Look for Bluetooth devices, or stop.
    Nearby(bool),
    /// Id and name.
    Join(String, String),
    /// Whether the numbers on both devices are the same.
    Same(bool),
    Forget(String),
    Printer(String),
    Queue(String),
    AddPrinter,
    Hotspot(bool),
    Flight(bool),
    /// The microphone, or what plays, for everything.
    Mic(String),
    Output(String),
    MuteMic(bool),
    /// Everything about one of the devices for sound, or all of them again.
    Device(Option<String>),
    Fix(String, Fix),
    /// Hear whether it works.
    Ring(String),
    TestMic(bool),
    /// What a program listens with, rather than plays through. Nothing is whatever is in use.
    Route(String, bool, String),
    ResetMix,
    InCalls(u32),
    ChimeSet(String),
    DeleteChimes(String),
    /// Of which program, for what, and the file.
    Chime(String, String, String),
    FindChime(String, String),
    PlayChime(String),
    StartupSound(bool),
    /// By what the device manager calls it.
    Driver(String),
    LockPaper,
    Dial(Dial, u32),
    /// Which graphics card an app gets, or nothing to take it off the list.
    Card(String, Option<u32>),
    AddCard,
    Contrasts(Option<usize>),
    /// Nothing for none.
    Saver(Option<String>),
    ShowSaver(String),
    Local(Local),
    /// Install Windows again.
    Renew,
    /// Restart into the repairs of Windows.
    Repair,
    /// Begin to change a text.
    Write(Field),
}

/// What is known about Windows' settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub about: win_prefs::About,
    pub mouse: win_prefs::Mouse,
    pub sticky: bool,
    pub toggle: bool,
    pub filter: bool,
    pub waits: Option<win_prefs::Waits>,
    pub on_battery: Option<win_prefs::Waits>,
    pub starters: Vec<win_prefs::Starter>,
    pub face: Option<String>,
    pub dark: bool,
    pub paper: Option<String>,

    /// Those that are on.
    pub knobs: HashSet<Knob>,
    pub night: Option<(bool, Night)>,
    pub rights: Vec<(Right, Consent)>,
    /// How often Windows cleans up, and when the recycle bin is emptied, in days.
    pub sense: (u32, u32),
    pub clock: Clock,
    pub proxy: String,
    pub touchpad: bool,
    pub precise: bool,
    pub keyboard: win_prefs::Keyboard,
    pub pointer: u32,
    pub contrast: bool,
    /// Those that this computer has.
    pub dials: HashMap<Dial, u32>,
    pub cards: Vec<(String, u32)>,
    pub region: Region,
    pub saver: Option<String>,
}
/// What Windows Update is doing for us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Look,
    Install,
}

/// Comes from other threads.
/// What can be changed about languages and the region.
#[derive(Clone, Debug, PartialEq)]
pub enum Local {
    Display(String),
    Prefer(String),
    Forget(String),
    Country(String),
    Format(String),
    FirstDay(usize),
    Date(String),
    Time(String),
}

pub enum News {
    Load(Box<win_tasks::Load>, Vec<Group>, HashMap<u32, String>),
    Names(Vec<(String, String)>),
    Talkers(Vec<smooth_platform::notify::Talker>),
    Machine(Box<Machine>),
    /// Whose process each is, and who is signed in.
    Owners(HashMap<u32, String>, Vec<Seat>),
    Services(Vec<Service>),
    /// What is known so far, and whether that is all.
    Used(Vec<Used>, bool),
    Starters(Vec<win_prefs::Starter>),
    Makers(HashMap<String, String>),
    About(Box<About>),
    /// What was done to whom, and what came of it.
    Changed(String, Who, Change, win_tasks::End),
    Tell(String),
    Facts(Box<Facts>),
    Screens(win_screens::All),
    /// With the number of changes made when they were asked for.
    Colours(u32, Box<win_themes::Colours>),
    /// A change to a screen that waits for a yes.
    Trying,
    /// Something was not allowed.
    Refused,
    Space(Box<Space>),
    /// Nothing if Windows Update did not answer.
    Updates(Option<Box<Updates>>),
    Zones(Vec<(String, String)>),
    Savers(Vec<(String, String)>),
    /// Every country and every format.
    Places(Vec<(String, String)>, Vec<(String, String)>),
    Cameras(Vec<Camera>),
    Printers(Vec<Printer>),
    Mics(Mics),
    Gear(Box<Gear>, HashMap<String, Route>),
    Detail(Option<Box<Detail>>),
    Chimes(Box<Chimes>),
    Meters([f32; 2]),
    Hotspot(Option<(bool, String, String)>),
    Pair(Heard),
    /// What an administrator was asked for is done, or not.
    Worked(Task, bool),
}

pub const HISTORY: usize = 60;

/// What these windows need to remember.
#[derive(Default)]
pub struct Desk {
    pub zoomed: bool,
    /// The search stands where the title was.
    pub find: bool,
    pub toast: Option<String>,
    /// Asked once whether it is meant.
    pub sure: Option<String>,
    /// Our own pages have the list at the side for themselves, and this is the one of Windows to return to.
    pub own: Option<Topic>,

    pub load: win_tasks::Load,
    /// The last minute of everything that has a graph.
    pub past: HashMap<String, VecDeque<f32>>,
    pub machine: Machine,
    pub big: Option<(Big, usize)>,
    pub leaf: Leaf,
    pub order: HashMap<Leaf, (usize, bool)>,
    /// All processes in the order of the page with the details: which program, and which of its own.
    pub flat: Vec<(usize, usize)>,
    pub owners: HashMap<u32, String>,
    pub sessions: Vec<Seat>,
    pub services: Vec<Service>,
    pub used: Option<Vec<Used>>,
    /// More of it may come.
    pub counting: bool,
    /// Who made what starts with Windows.
    pub makers: HashMap<String, String>,
    pub about: Option<About>,
    /// More about what is chosen.
    pub more: bool,
    pub manager: Manager,
    pub groups: Vec<Group>,
    pub titles: HashMap<u32, String>,
    pub on: Option<String>,
    pub over: Option<String>,
    pub open: HashSet<String>,
    /// The output and the input on the page about sound.
    pub unfolded: [bool; 2],

    pub facts: Facts,
    /// The islands that find no room, by screen, as the shell says.
    pub lost: Vec<(isize, Vec<smooth_core::config::Island>)>,
    /// The apps that start with Windows instead of all of them.
    pub starting: bool,

    pub screens: win_screens::All,
    /// The name of the chosen one.
    pub screen: String,
    /// One is being carried: which, and how far.
    pub carry: Option<(usize, f32, f32)>,
    /// Seconds until a change is taken back.
    pub trial: Option<u32>,

    pub colours: win_themes::Colours,
    /// Hue, saturation and brightness while a colour is being mixed.
    pub mix: Option<(f32, f32, f32)>,

    pub space: Option<Space>,
    pub updates: Option<Updates>,
    pub busy: Option<Busy>,
    pub zones: Vec<(String, String)>,
    pub savers: Vec<(String, String)>,
    /// Whoever ever sent a notification.
    pub talkers: Vec<smooth_platform::notify::Talker>,
    pub countries: Vec<(String, String)>,
    pub formats: Vec<(String, String)>,
    pub cameras: Vec<Camera>,
    pub printers: Vec<Printer>,
    pub mics: Mics,
    pub gear: Gear,
    pub routes: HashMap<String, Route>,
    /// The one that is looked at, and what is known about it.
    pub device: Option<String>,
    pub detail: Option<Detail>,
    pub chimes: Option<Chimes>,
    /// How loud it is right now, what plays and what listens.
    pub meters: [f32; 2],
    /// The microphone is open so that its level shows.
    pub testing: bool,
    pub hotspot: Option<(bool, String, String)>,
    /// Bluetooth devices around here, once somebody has looked: id and name.
    pub nearby: Option<Vec<(String, String)>>,
    pub seeking: bool,
    pub joining: Option<String>,
    /// A number for joining, and whether to ask if it is the right one.
    pub pin: Option<(String, bool)>,
}

pub mod glyph {
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const SMALLER: char = '\u{E923}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const LAPTOP: char = '\u{E7F8}';
    pub const MOUSE: char = '\u{E962}';
    pub const PRINT: char = '\u{E749}';
    pub const SWAP: char = '\u{E8AB}';
    pub const TITLE_BAR: char = '\u{E737}';
    pub const POINTER: char = '\u{E8B0}';
    pub const HELP: char = '\u{E897}';
    pub const GAME: char = '\u{E7FC}';
}

pub fn title(r: Room) -> &'static str {
    match r {
        Room::Tasks => tr("Task Manager"),
        Room::Prefs(_) => tr("Settings"),
    }
}
/// The size of a new window.
pub fn size(r: Room) -> (f32, f32) {
    match r {
        Room::Tasks => (900.0, 700.0),
        Room::Prefs(_) => (960.0, 720.0),
    }
}
pub fn radius(st: &State) -> f32 {
    if st.desk.zoomed {
        0.0
    } else {
        CORNER
    }
}
/// The screen a window is on, the way the wallpaper is asked for.
fn screen_of(win: isize) -> Option<(isize, i32, i32, i32, i32)> {
    let c = crate::files::frame::client(win);
    let on = smooth_platform::util::monitor_at(c.0 + c.2 / 2, c.1 + c.3 / 2);
    smooth_platform::util::monitors().into_iter().find(|m| m.id == on).map(|m| (m.id, m.x, m.y, m.w, m.h))
}
pub fn system32(file: &str) -> String {
    format!(r"{}\System32\{file}", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()))
}
fn picture(r: Room) -> IconRef {
    match r {
        Room::Tasks => IconRef::App(system32("Taskmgr.exe")),
        Room::Prefs(_) => IconRef::App("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into()),
    }
}

/// The row that moves the window: its name in the middle, its buttons on the right.
fn bar(ui: &mut Ui, room: Room) {
    let (w, c) = (ui.p.area().w, ui.c);
    let mut x = w - 12.0 - 32.0;
    let zoomed = ui.st.desk.zoomed;
    for (gl, label, act) in [
        (glyph::CLOSE, tr("Close"), Act::Close),
        (if zoomed { glyph::SMALLER } else { glyph::MAXIMIZE }, if zoomed { tr("Restore") } else { tr("Maximize") }, Act::Desk(Do::Maximize)),
        (glyph::MINIMIZE, tr("Minimize"), Act::Desk(Do::Minimize)),
    ] {
        let r = rect(x, 10.0, 32.0, 32.0);
        ui.p.icon(gl, r, 10.0, c.text);
        ui.spot(r, label, 9.0, act);
        x -= 32.0;
    }
    x -= 12.0;
    let r = rect(x, 10.0, 32.0, 32.0);
    let find = ui.st.desk.find;
    // The settings have theirs at the side.
    if room == Room::Tasks {
        ui.p.icon(g::SEARCH, r, 14.0, if find { c.accent } else { c.text });
        ui.spot(r, if find { tr("Close") } else { tr("Search") }, 9.0, Act::Desk(Do::Find));
    }
    if find {
        let wide = (x - 150.0).clamp(120.0, 320.0);
        let at = ((w - wide) / 2.0).min(x - wide - 10.0);
        ui.field(rect(at, 10.0, wide, 32.0), Field::Desk, tr("Search"), Some(g::SEARCH), 13.0);
    } else {
        let alone = room != Room::Tasks && prefs::alone(ui.st);
        let name = if alone { smooth_core::APP } else { title(room) };
        let tw = ui.p.measure(name, 13.5, 600).ceil();
        let at = (w - tw - 30.0) / 2.0;
        if alone {
            crate::views::welcome::mark(ui, rect(at, 15.0, 22.0, 22.0));
        } else {
            ui.picture(&picture(room), rect(at, 15.0, 22.0, 22.0));
        }
        ui.text(name, rect(at + 30.0, 9.0, tw + 2.0, 34.0), 13.5, 600, c.text);
    }
}
/// What has just happened, along the bottom. Takes its room from `a`.
fn toast(ui: &mut Ui, a: &mut Rect) {
    let Some(t) = &ui.st.desk.toast else { return };
    let r = a.cut_bottom(46.0);
    let w = (ui.p.measure(t, 13.0, 600).ceil() + 34.0).min(r.w);
    let r = rect(r.cx() - w / 2.0, r.y + 6.0, w, 34.0);
    ui.p.fill(r, 12.0, ui.c.raised);
    ui.center(t, r.inset(8.0, 0.0), 13.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, r: Room) {
    bar(ui, r);
    match r {
        Room::Tasks => tasks::draw(ui),
        Room::Prefs(t) => prefs::draw(ui, t),
    }
}
pub fn body(ui: &mut Ui, r: Room) {
    match r {
        Room::Tasks => tasks::body(ui),
        Room::Prefs(t) => prefs::body(ui, t),
    }
}
/// What is typed into the search, in small letters.
fn wanted(st: &State) -> Option<String> {
    let t = st.draft(Field::Desk).trim();
    (st.desk.find && !t.is_empty()).then(|| flat(t))
}
fn flat(s: &str) -> String {
    s.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect()
}

/// Which of our windows stands for a page or a program of Windows, if that is wanted.
pub fn instead(c: &Config, url: &str) -> Option<Room> {
    if url.eq_ignore_ascii_case("taskmgr.exe") {
        return c.general.replace_tasks.then_some(Room::Tasks);
    }
    let page = url.strip_prefix("ms-settings:").filter(|_| c.general.replace_settings)?;
    // Not those that are about something else, or one thing in particular.
    let t = match page {
        "" => Topic::System,
        "personalization" => Topic::Personal,
        "personalization-background" => Topic::Paper,
        "personalization-colors" | "colors" => Topic::Colors,
        "themes" => Topic::Themes,
        "lockscreen" => Topic::Lock,
        "personalization-start" => Topic::Start,
        "taskbar" => Topic::Bar,
        "display" | "display-advanced" | "nightlight" | "screenrotation" => Topic::Display,
        "sound" | "apps-volume" | "sound-devices" => Topic::Sound,
        "notifications" => Topic::Alerts,
        "multitasking" => Topic::Tasking,
        "clipboard" => Topic::Clips,
        "mousetouchpad" => Topic::Mouse,
        "camera" => Topic::Cameras,
        "regionlanguage" | "regionformatting" => Topic::Region,
        "display-advancedgraphics" => Topic::Graphics,
        "recovery" => Topic::Recover,
        "windowsupdate-options" => Topic::Options,
        "powersleep" | "batterysaver" => Topic::Power,
        "about" => Topic::About,
        "system" => Topic::System,
        "bluetooth" | "connecteddevices" | "devices" | "printers" | "devices-touchpad" => Topic::Bluetooth,
        "network" | "network-wifi" | "network-status" | "network-ethernet" | "network-airplanemode" | "network-mobilehotspot" | "network-proxy" => Topic::Internet,
        "appsfeatures" | "startupapps" => Topic::Apps,
        "windowsupdate" | "windowsupdate-action" | "windowsupdate-history" => Topic::Updates,
        "storagesense" | "storagepolicies" => Topic::Storage,
        "yourinfo" => Topic::Account,
        "dateandtime" | "typing" => Topic::Time,
        "gaming-gamebar" | "gaming-gamemode" => Topic::Gaming,
        "easeofaccess" | "easeofaccess-keyboard" | "easeofaccess-mousepointer" | "easeofaccess-highcontrast" | "easeofaccess-magnifier" | "easeofaccess-narrator" => Topic::Access,
        "privacy" | "privacy-location" | "privacy-webcam" | "privacy-microphone" | "privacy-notifications" | "privacy-general" => Topic::Privacy,
        _ => return None,
    };
    Some(Room::Prefs(t))
}
/// The same for an app from the list of all apps.
pub fn instead_of_app(c: &Config, id: &str) -> Option<Room> {
    let id = id.to_lowercase();
    if id.starts_with("windows.immersivecontrolpanel_") {
        return instead(c, "ms-settings:");
    }
    // Written with a folder, or with the number that stands for System32.
    (id == "taskmgr.exe" || id.ends_with("\\taskmgr.exe") || id == "microsoft.autogenerated.{923dd477-5846-686b-a659-0fccd73851a8}").then(|| instead(c, "taskmgr.exe")).flatten()
}
/// Our own shortcuts say the same twice when those of Windows lead to us already.
pub fn doubled(c: &Config, a: &smooth_platform::apps::App) -> bool {
    let g = &c.general;
    match a.id.as_str() {
        crate::files::APP_ID => g.replace_files,
        x if x == IDS[0] => g.replace_tasks,
        x if x == IDS[1] => g.replace_settings,
        _ => false,
    }
}
/// Start one of these windows, or bring it to the front.
pub fn open(r: Room) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let args = match r {
        Room::Tasks => "--tasks".to_string(),
        Room::Prefs(t) => format!("--settings {}", t.word()),
    };
    smooth_platform::util::run(&exe.to_string_lossy(), &args, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_keeps_what_we_do_not_have() {
        let mut c = Config::default();
        assert_eq!(instead(&c, "taskmgr.exe"), Some(Room::Tasks));
        assert_eq!(instead(&c, "ms-settings:"), Some(Room::Prefs(Topic::System)));
        assert_eq!(instead(&c, "ms-settings:sound"), Some(Room::Prefs(Topic::Sound)));
        assert_eq!((instead(&c, "ms-settings:colors"), instead(&c, "ms-settings:fonts")), (Some(Room::Prefs(Topic::Colors)), None));
        assert_eq!((instead(&c, "ms-settings:display"), instead(&c, "ms-settings:appsfeatures-app?x")), (Some(Room::Prefs(Topic::Display)), None));
        assert_eq!((instead(&c, "ms-settings:windowsupdate"), instead(&c, "https://a.b")), (Some(Room::Prefs(Topic::Updates)), None));
        let apps = ["windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", r"C:\Windows\System32\Taskmgr.exe", "Notes"];
        assert_eq!(apps.map(|a| instead_of_app(&c, a)), [Some(Room::Prefs(Topic::System)), Some(Room::Tasks), None]);
        (c.general.replace_tasks, c.general.replace_settings) = (false, false);
        assert_eq!(apps.map(|a| instead_of_app(&c, a)), [None, None, None]);
        assert_eq!((instead(&c, "taskmgr.exe"), instead(&c, "ms-settings:")), (None, None));
    }
    #[test]
    fn nothing_is_in_the_list_twice() {
        let mut c = Config::default();
        let app = |id: &str, name: &str| smooth_platform::apps::App { id: id.into(), name: name.into(), ..Default::default() };
        let ours = [app(crate::files::APP_ID, "Clearpane Files"), app(IDS[0], "Clearpane Task Manager"), app(IDS[1], "Clearpane Settings")];
        assert!(ours.iter().all(|a| doubled(&c, a)) && !doubled(&c, &app(smooth_core::tasks::EXPLORER, "File Explorer")));
        // Whoever keeps those of Windows finds ours beside them.
        (c.general.replace_files, c.general.replace_tasks, c.general.replace_settings) = (false, false, false);
        assert!(!ours.iter().any(|a| doubled(&c, a)));
    }
    #[test]
    fn our_look_goes_along_with_windows() {
        let mut c = Config::default();
        for v in [0, 1] {
            Part::Accent.apply(&mut c, v);
            assert_eq!(Part::Accent.is(&c), v == 1);
        }
        for v in [2, 0] {
            Part::Theme.apply(&mut c, v);
            assert_eq!(Part::Theme.is(&c), v == 2);
        }
    }
    #[test]
    fn every_page_can_be_reached() {
        for t in Topic::ALL {
            assert_eq!(Topic::from_word(t.word()), Some(t));
            assert_ne!(Topic::main().contains(&t), t.under().is_some(), "{t:?}");
            assert!(Topic::main().contains(&t.head(false)), "{t:?}");
        }
        // With the settings of Windows kept, every page of ours is still to be reached, and none of theirs.
        for t in Topic::ALL {
            let f = t.fit(true);
            assert!(Topic::ALONE.contains(&f.head(true)), "{t:?}");
            assert_eq!(f == t, t.ours().is_some() || t == Topic::Personal, "{t:?}");
            assert_eq!(t.fit(false), t);
        }
        for p in Page::ALL {
            assert_eq!(Topic::ALL.into_iter().filter(|t| t.ours() == Some(p)).count(), 1, "{p:?}");
        }
    }
}
