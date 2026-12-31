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
use smooth_platform::chimes::Chimes;
use smooth_platform::clock::Clock;
use smooth_platform::gear::{Detail, Fix, Gear, Route};
use smooth_platform::knobs::{Consent, Knob, Right};
use smooth_platform::machine::Machine;
use smooth_platform::pair::Heard;
use smooth_platform::printers::Printer;
use smooth_platform::program::{About, Change, Who};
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
    Look,
    Themes,
    Display,
    System,
    Updates,
    Storage,
    Bluetooth,
    Internet,
    Sound,
    Apps,
    Account,
    Privacy,
    Time,
    Gaming,
    Access,
}
impl Topic {
    pub const ALL: [Topic; 15] = [
        Topic::Look,
        Topic::Themes,
        Topic::Display,
        Topic::System,
        Topic::Updates,
        Topic::Storage,
        Topic::Bluetooth,
        Topic::Internet,
        Topic::Sound,
        Topic::Apps,
        Topic::Account,
        Topic::Privacy,
        Topic::Time,
        Topic::Gaming,
        Topic::Access,
    ];
    pub fn word(self) -> &'static str {
        match self {
            Topic::Look => "look",
            Topic::Themes => "themes",
            Topic::Display => "display",
            Topic::System => "system",
            Topic::Updates => "updates",
            Topic::Storage => "storage",
            Topic::Privacy => "privacy",
            Topic::Time => "time",
            Topic::Gaming => "gaming",
            Topic::Bluetooth => "bluetooth",
            Topic::Internet => "internet",
            Topic::Sound => "sound",
            Topic::Apps => "apps",
            Topic::Account => "account",
            Topic::Access => "accessibility",
        }
    }
    pub fn from_word(s: &str) -> Option<Topic> {
        Topic::ALL.into_iter().find(|t| t.word() == s)
    }
}

/// Parts of the shell that can be switched from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Taskbar,
    Files,
    Tasks,
    Prefs,
    TitleBars,
    Notifications,
    /// 0 light, 1 dark, 2 with the sun.
    Theme,
    Menu,
    /// 0 from the wallpaper, 1 the one of Windows.
    Accent,
    Popups,
}
impl Part {
    pub const ALL: [Part; 10] = [Part::Taskbar, Part::Files, Part::Tasks, Part::Prefs, Part::TitleBars, Part::Notifications, Part::Theme, Part::Menu, Part::Accent, Part::Popups];
    pub fn number(self) -> usize {
        Part::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
    pub fn is(self, c: &Config) -> bool {
        match self {
            Part::Taskbar => c.general.replace_taskbar,
            Part::Files => c.general.replace_files,
            Part::Tasks => c.general.replace_tasks,
            Part::Prefs => c.general.replace_settings,
            Part::TitleBars => c.general.title_bars,
            Part::Notifications => c.home.notifications,
            Part::Theme => c.look.sun,
            Part::Menu => c.general.replace_menu,
            Part::Popups => c.general.replace_popups,
            Part::Accent => c.look.accent == "windows",
        }
    }
    pub fn apply(self, c: &mut Config, v: u8) {
        let on = v != 0;
        match self {
            Part::Taskbar => c.general.replace_taskbar = on,
            Part::Files => c.general.replace_files = on,
            Part::Tasks => c.general.replace_tasks = on,
            Part::Prefs => c.general.replace_settings = on,
            Part::TitleBars => c.general.title_bars = on,
            Part::Notifications => c.home.notifications = on,
            Part::Menu => c.general.replace_menu = on,
            Part::Popups => c.general.replace_popups = on,
            Part::Accent => c.look.accent = if on { "windows".into() } else { String::new() },
            // The shell goes along with whatever Windows does.
            Part::Theme => (c.look.sun, c.look.theme) = (v == 2, Theme::Auto),
        }
    }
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
}
/// What Windows Update is doing for us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Look,
    Install,
}

/// Comes from other threads.
pub enum News {
    Load(Box<win_tasks::Load>, Vec<Group>, HashMap<u32, String>),
    Names(Vec<(String, String)>),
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
        Room::Prefs(_) => (860.0, 700.0),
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
    ui.p.icon(g::SEARCH, r, 14.0, if find { c.accent } else { c.text });
    ui.spot(r, if find { tr("Close") } else { tr("Search") }, 9.0, Act::Desk(Do::Find));
    if find {
        let wide = (x - 150.0).clamp(120.0, 320.0);
        let at = ((w - wide) / 2.0).min(x - wide - 10.0);
        ui.field(rect(at, 10.0, wide, 32.0), Field::Desk, tr("Search"), Some(g::SEARCH), 13.0);
    } else {
        let name = title(room);
        let tw = ui.p.measure(name, 13.5, 600).ceil();
        let at = (w - tw - 30.0) / 2.0;
        ui.picture(&picture(room), rect(at, 15.0, 22.0, 22.0));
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
        "" | "personalization" | "personalization-background" => Topic::Look,
        "personalization-colors" | "colors" | "themes" => Topic::Themes,
        "display" | "display-advanced" | "nightlight" | "screenrotation" => Topic::Display,
        "sound" | "apps-volume" | "sound-devices" => Topic::Sound,
        "bluetooth" | "connecteddevices" | "devices" | "printers" | "mousetouchpad" | "devices-touchpad" => Topic::Bluetooth,
        "network" | "network-wifi" | "network-status" | "network-ethernet" | "network-airplanemode" | "network-mobilehotspot" | "network-proxy" => Topic::Internet,
        "appsfeatures" | "startupapps" => Topic::Apps,
        "powersleep" | "about" | "system" | "batterysaver" => Topic::System,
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
        assert_eq!(instead(&c, "ms-settings:"), Some(Room::Prefs(Topic::Look)));
        assert_eq!(instead(&c, "ms-settings:sound"), Some(Room::Prefs(Topic::Sound)));
        assert_eq!((instead(&c, "ms-settings:colors"), instead(&c, "ms-settings:fonts")), (Some(Room::Prefs(Topic::Themes)), None));
        assert_eq!((instead(&c, "ms-settings:display"), instead(&c, "ms-settings:appsfeatures-app?x")), (Some(Room::Prefs(Topic::Display)), None));
        assert_eq!((instead(&c, "ms-settings:windowsupdate"), instead(&c, "https://a.b")), (Some(Room::Prefs(Topic::Updates)), None));
        let apps = ["windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", r"C:\Windows\System32\Taskmgr.exe", "Notes"];
        assert_eq!(apps.map(|a| instead_of_app(&c, a)), [Some(Room::Prefs(Topic::Look)), Some(Room::Tasks), None]);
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
    fn every_part_can_be_switched_both_ways() {
        for p in Part::ALL.into_iter().filter(|p| *p != Part::Theme) {
            let mut c = Config::default();
            for v in [0, 1] {
                p.apply(&mut c, v);
                assert_eq!(p.is(&c), v == 1);
            }
        }
        let mut c = Config::default();
        Part::Theme.apply(&mut c, 2);
        assert!(c.look.sun);
        Part::Theme.apply(&mut c, 0);
        assert!(!c.look.sun);
        assert!(Part::ALL.iter().enumerate().all(|(n, p)| p.number() == n) && Topic::ALL.into_iter().all(|t| Topic::from_word(t.word()) == Some(t)));
    }
}
