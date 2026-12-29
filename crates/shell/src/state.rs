//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::cards::Stack;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Corner, Island, OpensWith};
use smooth_core::date::{minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::release::{Release, Version};
use smooth_core::sports::{Game, Team};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::toast;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// Only the music of it, for as long as the song in the pill is pointed at.
    Player,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    /// Something that popped up beside the pill.
    Card(u16),
    /// Who has joined the voice channel.
    Joined,
    Settings(Page),
    Welcome(u8),
    /// A window beside the shell.
    Desk(crate::desk::Room),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    /// The languages to choose from.
    Language,
    /// Where notifications pop up.
    Corner,
    Stash(u64),
    /// The desktop, or what is selected on it.
    Desktop(Part),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

/// Of the menu of the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    First,
    View,
    Sort,
    New,
    /// What other programs have added, by its page.
    More(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Sports,
    Discord,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 13] =
        [Page::General, Page::Look, Page::Bar, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::Ai, Page::Feeds, Page::Sports, Page::Discord, Page::Privacy, Page::About];
}

/// How things stand with the Discord app.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Line {
    /// Nobody has allowed it, or it is not wanted.
    #[default]
    Off,
    /// Discord is not running.
    Away,
    /// It is asking the user.
    Asking,
    On,
    /// Discord has not approved us, and this user is not a tester.
    Unapproved,
    Failed(String),
}
/// Whoever came into the channel just now.
pub struct Joined {
    /// The last one last.
    pub people: Vec<smooth_core::discord::Person>,
}
/// What to do in the voice channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InCall {
    Mute,
    Deafen,
    Stream,
    Leave,
}
#[derive(Default)]
pub struct Discord {
    pub line: Line,
    /// Its window is read, for want of a connection. Is there one?
    pub window: Option<bool>,
    pub room: Option<smooth_core::discord::Room>,
    /// Everybody in it, me first.
    pub people: Vec<smooth_core::discord::Guest>,
    pub voice: smooth_core::discord::Voice,
    /// The numbers of those who talk right now.
    pub speaking: Vec<String>,
    pub joined: Option<Joined>,
    /// My screen is being shared.
    pub streaming: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}
impl Tab {
    /// The one the pill is to open with, if not the last one.
    pub fn first(o: OpensWith) -> Option<Tab> {
        match o {
            OpensWith::Last => None,
            OpensWith::Stash => Some(Tab::Stash),
            OpensWith::Todo => Some(Tab::Todo),
            OpensWith::Notifications => Some(Tab::Notes),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    /// The search for a team.
    Team,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The search in the settings.
    Settings,
    /// The search in a window beside the shell.
    Desk,
    /// A new name for the computer.
    Computer,
    /// Another name for a device, and one for a set of sounds.
    Device,
    Chimes,
    Proxy,
    /// A message for somebody else on this computer.
    Note,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    /// How loud the player is in its own window.
    Player,
    Seek,
    Tint,
    IconSize,
    /// How fast the pointer is.
    Mouse,
    /// Hue, saturation or brightness of a colour.
    Mix(u8),
    /// Of the light at night.
    Warmth,
    /// How fast a held key repeats.
    Repeat,
    Mic,
    /// The device that is looked at, one of its speakers, and what its driver adds.
    Piece,
    Side(u32),
    Gain(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    ShowDesktop,
    CloseWindow(isize),
    /// What a window has put under its preview: the window, the button, and whether the previews go with it.
    Thumb(isize, u32, bool),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    /// A click on something that popped up, and its cross.
    Card(u16),
    CardDismiss(u16),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    /// Quiet, or as loud as before, in the player's own window.
    MutePlayer,
    Like,
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Follow(Team),
    /// Connect, or let go again.
    Discord(bool),
    Call(InCall),
    Set(Change),
    Autostart(bool),
    Claude(Claude),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
    /// Only in the windows beside the shell.
    Desk(crate::desk::Do),
    /// With the icons on the desktop.
    Desktop(os::desktop::Do),
    /// Look for what other programs have added to the menu, and choose from it.
    Extras,
    Extra(u32),
}

/// A button under the preview of a window, ready to be painted.
#[derive(Clone)]
pub struct ThumbButton {
    pub of: os::thumbbar::Button,
    pub image: Option<Rc<Bitmap>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something that pops up for a few seconds, in the pill or on its own.
#[derive(Clone, Debug)]
pub enum Popup {
    Note(Toast),
    /// A new song. What it is called is with the track.
    Song,
    /// Somebody has come into the voice channel.
    Join(smooth_core::discord::Person),
}
impl Popup {
    pub fn note(&self) -> Option<&Toast> {
        match self {
            Popup::Note(t) => Some(t),
            Popup::Song | Popup::Join(_) => None,
        }
    }
    /// Is this news about what `old` told? There is one song at a time, a notification that has changed is still the same one,
    /// and somebody who comes back is the same person.
    pub fn replaces(&self, old: &Popup) -> bool {
        match (self, old) {
            (Popup::Note(a), Popup::Note(b)) => a.note.id == b.note.id && a.note.id != 0,
            (Popup::Song, Popup::Song) => true,
            (Popup::Join(a), Popup::Join(b)) => a.id == b.id,
            _ => false,
        }
    }
}
/// The cards on the pointer: where the front one is, and where they go when they are let go now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub at: (f32, f32),
    pub to: Corner,
}
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Song,
    Join,
    Shot,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(i64, String),
    Idle,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    /// All windows in the order they were opened, as far as that was seen.
    pub opened: Vec<isize>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub player: os::player::Own,
    /// How loud the player was before it was muted.
    pub louder: f32,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    /// Every program that had a notification since the start.
    pub senders: Vec<String>,
    pub cards: Stack<Popup>,
    pub drag: Option<Drag>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,
    /// What programs have put under the previews of their windows.
    pub thumbs: HashMap<isize, Vec<ThumbButton>>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    /// Games of the teams somebody follows, once they are known.
    pub sports: Option<Vec<Game>>,
    /// The game whose turn it is on the bar, by league and number.
    pub sports_turn: Option<(String, String)>,
    /// The teams a search has found.
    pub teams: Vec<Team>,
    pub discord: Discord,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub claude_ready: bool,
    pub autostart: bool,
    /// Only for the windows beside the shell.
    pub desk: crate::desk::Desk,
    /// What was clicked on the desktop, and what can be made there: endings and names.
    pub spot: os::desktop::Spot,
    pub kinds: Vec<(String, String)>,
    /// Empty while they are being collected.
    pub extras: Vec<smooth_core::extras::Page>,
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            opened: vec![],
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            player: Default::default(),
            louder: 0.5,
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            senders: vec![],
            cards: Stack::default(),
            drag: None,
            code: None,
            shot: None,
            volume_until: None,
            tray: vec![],
            thumbs: Default::default(),
            weather: None,
            towns: vec![],
            sports: None,
            sports_turn: None,
            teams: vec![],
            discord: Discord::default(),
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            claude_ready: false,
            autostart: false,
            desk: Default::default(),
            spot: Default::default(),
            kinds: vec![],
            extras: vec![],
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    /// Does resting on the pill open the music?
    pub fn points(&self) -> bool {
        self.cfg.home.point && self.plays()
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).or_else(|| self.web_sender(id)).map_or(id, |a| &a.id).clone()
    }
    /// A site sends under the name of the browser. Better its own app, if there is one.
    fn web_sender(&self, id: &str) -> Option<&os::apps::App> {
        let site = toast::site(id)?;
        let own = self.apps.iter().filter(|a| !a.site.is_empty() && toast::same_site(&a.site, site)).max_by_key(|a| (a.site == site, a.site.len()));
        own.or_else(|| self.apps.iter().find(|a| a.id == "MSEdge" && id.starts_with("Microsoft.MicrosoftEdge.")))
    }
    /// Remember who sends notifications, and what they are called.
    pub fn meet_senders(&mut self) {
        for n in self.notes.iter().filter(|n| !n.aumid.is_empty()) {
            if !self.senders.contains(&n.aumid) {
                self.senders.push(n.aumid.clone());
            }
            if !n.app.is_empty() {
                self.names.entry(n.aumid.clone()).or_insert_with(|| n.app.clone());
            }
        }
        // Picked earlier, and silent since.
        for id in &self.cfg.alerts.by_windows {
            if !self.names.contains_key(id) {
                self.names.insert(id.clone(), Some(os::apps::sender_name(id)).filter(|n| !n.is_empty()).unwrap_or_else(|| os::util::file_stem(id)));
            }
        }
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        if let Some(site) = toast::site(id) {
            return self.web_sender(id).filter(|a| !a.site.is_empty()).map_or_else(|| site.trim_start_matches("www.").to_string(), |a| a.name.clone());
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// The same windows as they stand in the previews: front to back, or each in its place.
    pub fn previews_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let mut v = self.windows_on(id, monitor);
        if self.cfg.bar.still_windows {
            v.sort_by_key(|w| self.opened.iter().position(|h| *h == w.hwnd).unwrap_or(usize::MAX));
        }
        v
    }
    /// The buttons a window shows under its preview.
    pub fn thumbs_of(&self, window: isize) -> impl Iterator<Item = &ThumbButton> {
        self.thumbs.get(&window).into_iter().flatten().filter(|b| !b.of.hidden() && b.image.is_some())
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let said = self.cards.front().filter(|_| self.in_pill());
        let until = said.and_then(|_| self.cards.due());
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && shot > until {
            // Of these two whichever came last.
            Pill::Shot
        } else if let Some(c) = said {
            match c.of {
                Popup::Note(_) => Pill::Toast,
                Popup::Song => Pill::Song,
                Popup::Join(_) => Pill::Join,
            }
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else {
            Pill::Idle
        }
    }
    /// The pill shows a song that can be controlled.
    pub fn plays(&self) -> bool {
        self.cfg.home.media && self.track.is_some() && matches!(self.pill(), Pill::Media | Pill::Song)
    }
    /// How loud the app is that plays the song.
    pub fn song_sound(&self) -> Option<&os::audio::Session> {
        let windows = self.wins.iter().map(|w| (w.aumid.as_str(), w.exe.as_str()));
        let sounds: Vec<(&str, bool)> = self.sound.sessions.iter().map(|s| (s.exe.as_str(), s.playing)).collect();
        let exe = smooth_core::tasks::media_sound(&self.track.as_ref()?.app, windows, &sounds)?;
        self.sound.sessions.iter().find(|s| s.exe == exe)
    }
    /// What the player says in its own window, as long as it is the one that plays.
    pub fn own(&self) -> Option<&os::player::Own> {
        self.track.as_ref().filter(|t| t.app == self.player.app).map(|_| &self.player)
    }
    /// How loud the song is, and what changes that: the slider of the player itself, or else its share in the mixer of Windows.
    pub fn loudness(&self) -> Option<(f32, bool, Slide)> {
        if let Some(v) = self.own().and_then(|o| o.volume) {
            // Quieter still in the mixer, for a player that only takes steps.
            let (rest, muted) = self.song_sound().map_or((1.0, false), |s| (s.volume, s.muted));
            return Some((os::player::Own::joined(v, rest), muted || v == 0.0, Slide::Player));
        }
        self.song_sound().map(|s| (s.volume, s.muted, Slide::App(s.exe.clone())))
    }
    /// What pops up does so in the pill.
    pub fn in_pill(&self) -> bool {
        self.cfg.alerts.place == Corner::Pill && self.drag.is_none()
    }
    /// Are there cards on this screen?
    pub fn cards_on(&self, monitor: isize) -> bool {
        !self.cards.is_empty() && !self.in_pill() && monitor == self.main
    }
    /// The cards lie side by side to be read, not on top of each other.
    pub fn fanned(&self) -> bool {
        self.cards.held() && self.drag.is_none()
    }
    /// How many more notifications wait behind the one in front, as it is written after its title.
    pub fn waiting(&self) -> String {
        match self.cards.iter().skip(1).filter(|c| c.of.note().is_some()).count() {
            0 => String::new(),
            n => format!(", +{n}"),
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// The first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<(i64, &str)> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str()));
        // Without a time they are kept at midnight.
        let own = self.own.iter().filter(|e| minutes(e.start) != 0).map(|e| (e.start, e.title.as_str()));
        events.chain(own).filter(|e| (self.now - 300..=self.now + 3600).contains(&e.0)).min_by_key(|e| e.0)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_paused_song_leaves_the_pill() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let track = |playing| os::media::Track {
            app: "x".into(),
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing,
            position: 0.0,
            duration: 0.0,
            at: Instant::now(),
            can_next: false,
            can_prev: false,
            shuffle: None,
            repeat: None,
            can_seek: false,
            sources: 1,
        };
        st.track = Some(track(true));
        assert!(matches!(st.pill(), Pill::Media));
        assert!(st.plays());
        st.cfg.home.media = false;
        assert!(!st.plays());
        st.cfg.home.media = true;
        st.track = Some(track(false));
        assert!(matches!(st.pill(), Pill::Idle));
    }
    #[test]
    fn a_site_goes_by_its_app_or_else_the_browser() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let app = |id: &str, name: &str, site: &str| os::apps::App { id: id.into(), name: name.into(), site: site.into(), ..Default::default() };
        st.apps = vec![app("MSEdge", "Microsoft Edge", ""), app("Snap!App", "Snapchat", "www.snapchat.com")];
        let from = |site: &str| format!("Microsoft.MicrosoftEdge.Stable_8wekyb3d8bbwe!Cgd_AQ https://{site}/");
        let note = |site: &str| os::notify::Note { id: 1, app: String::new(), aumid: from(site), title: "x".into(), body: String::new(), at: 0, face: None, link: None, waits: false };
        assert_eq!((st.sender(&note("web.snapchat.com")), st.app_name(&from("web.snapchat.com"))), ("Snap!App".into(), "Snapchat".into()));
        assert_eq!((st.sender(&note("www.example.com")), st.app_name(&from("www.example.com"))), ("MSEdge".into(), "example.com".into()));
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn previews_can_keep_their_places() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let mut look = |still: bool, front_to_back: &[isize]| {
            st.cfg.bar.still_windows = still;
            st.wins = front_to_back.iter().map(|h| os::wins::Win { hwnd: *h, title: "x".into(), aumid: "a".into(), exe: String::new(), pid: 1, minimized: false, monitor: 1 }).collect();
            st.owner = front_to_back.iter().map(|h| (*h, "a".into())).collect();
            smooth_core::tasks::opened_since(&mut st.opened, front_to_back, |h| h != 11);
            st.previews_on("a", 1).iter().map(|w| w.hwnd).collect::<Vec<_>>()
        };
        assert_eq!(look(true, &[12, 11, 10]), [10, 11, 12], "the one at the back is the oldest");
        assert_eq!(look(true, &[10, 12]), [10, 12]);
        assert_eq!(look(true, &[13, 12, 10]), [10, 12, 13]);
        // One on another virtual desktop is not listed for a while, and has its place when it is back.
        assert_eq!(look(true, &[13, 12]), [12, 13]);
        assert_eq!(look(true, &[10, 13, 12]), [10, 12, 13]);
        assert_eq!(look(false, &[13, 10, 12]), [13, 10, 12]);
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false }];
        assert_eq!(st.pill(), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }
}
