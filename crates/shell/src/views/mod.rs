//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod bar;
pub mod cards;
pub mod clips;
pub mod discord;
pub mod home;
pub mod marks;
pub mod menu;
pub mod note;
pub mod quick;
pub mod settings;
pub mod smirr;
pub mod sports;
pub mod start;
pub mod switcher;
pub mod update;
pub mod welcome;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Ui};
use smooth_compose::painter::Shared;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u64 = 1;
    pub const MEDIA: u64 = 1 << 1;
    pub const SOUND: u64 = 1 << 2;
    pub const NET: u64 = 1 << 3;
    pub const POWER: u64 = 1 << 4;
    pub const CPU: u64 = 1 << 5;
    pub const APPS: u64 = 1 << 6;
    pub const ICONS: u64 = 1 << 7;
    pub const NOTES: u64 = 1 << 8;
    pub const TRAY: u64 = 1 << 9;
    pub const WEATHER: u64 = 1 << 10;
    pub const AGENDA: u64 = 1 << 11;
    pub const LISTS: u64 = 1 << 12;
    pub const TIMER: u64 = 1 << 13;
    pub const SEARCH: u64 = 1 << 14;
    pub const LIMITS: u64 = 1 << 15;
    pub const GITHUB: u64 = 1 << 16;
    pub const SCREEN: u64 = 1 << 17;
    pub const WALL: u64 = 1 << 18;
    pub const EDIT: u64 = 1 << 19;
    pub const PRIVACY: u64 = 1 << 20;
    pub const PILL: u64 = 1 << 21;
    pub const VIEW: u64 = 1 << 22;
    pub const UPDATE: u64 = 1 << 23;
    pub const PLAYERS: u64 = 1 << 24;
    pub const MEMORY: u64 = 1 << 25;
    pub const DISKS: u64 = 1 << 26;
    pub const TRAFFIC: u64 = 1 << 27;
    pub const GPU: u64 = 1 << 30;
    pub const STATS: u64 = CPU | MEMORY | DISKS | TRAFFIC | GPU;
    pub const KEYBOARD: u64 = 1 << 28;
    /// Another second on the clock of the bar.
    pub const SECOND: u64 = 1 << 29;
    pub const SPORTS: u64 = 1 << 31;
    pub const DISCORD: u64 = 1 << 32;
    /// Where the cards are, but nothing on them.
    pub const CARDS: u64 = 1 << 33;
    /// Who talks in the voice channel.
    pub const SPEAKING: u64 = 1 << 34;
    pub const ALL: u64 = u64::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Home => tr("Home").into(),
        What::Player => tr("Music").into(),
        What::Note => st.hanging.as_ref().map_or(String::new(), |n| smooth_core::i18n::pair(n.whole_sender(), &n.title)),
        What::StartFolder(_) => st.start_folder().map_or_else(|| tr("Folder").into(), |f| f.name.clone()),
        What::BarFolder(id) => st.cfg.bar.folders.get(*id).map_or_else(|| tr("Folder").into(), |f| f.name.clone()),
        What::Calendar => tr("Calendar").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Shot => tr("Screenshot").into(),
        What::Update => tr("New version").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::Windows(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Welcome(_) => smooth_core::APP.into(),
        What::Desk(r) => crate::desk::title(*r).into(),
        What::Switcher => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(Menu::End(p)) => menu::ending(st, p),
        What::Menu(Menu::Keyboard) => tr("Keyboard language").into(),
        What::Menu(Menu::Desktops) => tr("Virtual desktops").into(),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Card(k) => st.cards.get(*k).map_or(String::new(), |c| cards::name(st, c.1)),
        What::Joined => "Discord".into(),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
    }
}

pub fn topics(w: &What) -> u64 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS | KEYBOARD | WEATHER,
        What::Island(I::Status) => CLOCK | SECOND | NET | SOUND | POWER | WEATHER | PRIVACY | KEYBOARD,
        What::Island(I::Tray) | What::Widget(I::Tray) => TRAY | ICONS,
        What::Island(I::ShowDesktop | I::Smirr) => 0,
        What::Island(I::Desktops) => APPS,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Memory) => MEMORY,
        What::Island(I::Cpu) => CPU,
        What::Island(I::Gpu) => GPU,
        What::Island(I::Disk) => DISKS,
        What::Island(I::Network) => TRAFFIC,
        What::Widget(I::Memory | I::Cpu | I::Gpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::Sports) | What::Widget(I::Sports) => SPORTS | ICONS | CLOCK,
        What::Island(I::Discord) | What::Joined => DISCORD | ICONS,
        What::Widget(I::Discord) => DISCORD | ICONS | SPEAKING,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(_) => VIEW,
        What::Home => MEDIA | SOUND | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE,
        What::Player => MEDIA | ICONS | SOUND,
        What::Note => NOTES | ICONS | EDIT | VIEW | CLOCK,
        What::Start | What::StartFolder(_) | What::BarFolder(_) => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Calendar => AGENDA | CLOCK | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Update => UPDATE | VIEW,
        What::Switcher => VIEW | ICONS | EDIT,
        What::Quick(_) => SOUND | NET | POWER | PRIVACY | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER | VIEW,
        What::Windows(_) => APPS | ICONS | PLAYERS | MEDIA | TRAY,
        What::Carried(_) => APPS | ICONS,
        What::Menu(Menu::Keyboard) => VIEW | KEYBOARD,
        What::Menu(Menu::Desktops) => VIEW | APPS,
        What::Menu(_) => VIEW,
        What::Tip(_) => 0,
        What::Card(_) => NOTES | MEDIA | ICONS,
        What::Desk(_) => ALL,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE | PLAYERS,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The month
/// in Home is in neither: opening it only makes the panel taller, painted in place.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list: paint in place.
    InPlace,
    /// The same panel, another list in it: the chrome stays, only the list cross-fades. An island has no list: what is
    /// different on it cross-fades.
    Content,
    /// Another panel: the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, w: &What, monitor: isize) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        What::Island(I::Pill) => (
            match st.pill(monitor) {
                Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
                Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
                Pill::Toast | Pill::Song | Pill::Join => st.cards.front().map_or(String::new(), |c| card(st, c.key)),
                Pill::Hint => st.hint.as_ref().map_or(String::new(), |h| format!("h{}{}", h.what, h.how)),
                Pill::Idle => format!("{:?}", st.cfg.pill.at_rest),
                p => format!("{p:?}"),
            },
            match st.keys {
                _ if st.pill(monitor) != Pill::Media => String::new(),
                Some(k) if k.monitor == monitor => "keys".into(),
                _ => String::new(),
            } + if st.pill_lies(monitor) { " lies" } else { "" },
        ),
        // Every game is a page of its own, so that they fade into each other.
        What::Island(I::Sports) => (sports::main(st).map_or(String::new(), |g| format!("{} {}", g.league, g.id)), String::new()),
        What::Island(I::Discord) => (format!("discord{}", discord::key(st)), String::new()),
        What::Island(i) => (format!("{i:?}"), String::new()),
        What::Card(k) => (card(st, *k), String::new()),
        What::Home => ("home".into(), format!("{:?}", st.tab)),
        What::Player => (format!("player{}", st.track.as_ref().map_or("", |t| t.title.as_str())), String::new()),
        What::Note => (format!("note{}", st.hanging.as_ref().map_or(0, |n| n.id)), String::new()),
        What::Clips => (format!("clips{}", st.peek), format!("{:?}", st.sort)),
        // The results are chrome, not a list, and the panel changes size: a page change.
        What::Start => (format!("start{}", st.draft(Field::Search).trim().is_empty()), String::new()),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), String::new()),
        What::Desk(crate::desk::Room::Prefs(t)) => ("desk".into(), if st.draft(Field::Find).trim().is_empty() { format!("{t:?}{}", st.desk.starting) } else { "find".into() }),
        What::Menu(Menu::Desktop(Part::More(_))) => (format!("{w:?}"), format!("{}", st.extras.len())),
        What::Tip(_) => ("tip".into(), String::new()),
        w => (format!("{w:?}"), String::new()),
    };
    Key { shell, content }
}

/// What is on a card, or that nothing of it can be seen.
fn card(st: &State, key: u16) -> String {
    match cards::seen(st, key) {
        Some(Popup::Note(t)) => format!("c{key}{}{}", t.note.id, t.note.title),
        Some(Popup::Song) => format!("n{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
        Some(Popup::Join(p)) => format!("j{key}{}{}", p.id, p.name),
        None => String::new(),
    }
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Home => home::size(st, ctx),
        What::Player => home::player_size(ctx),
        What::Note => note::size(st, sh),
        What::Calendar => home::month_size(st, ctx),
        What::Start => start::size(st, ctx),
        What::StartFolder(_) => start::folder_size(st, ctx),
        What::BarFolder(id) => start::bar_folder_size(st, ctx, *id),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Card(_) => cards::SIZE,
        What::Menu(m) => menu::size(st, sh, ctx, m),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(640.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Joined => discord::size(st, sh),
        // It has a window of its own.
        What::Settings(_) => (0.0, 0.0),
        What::Welcome(_) => welcome::SIZE,
        What::Desk(r) => crate::desk::size(*r),
    }
}

/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Tip(a), What::Tip(b)) if swatch(a).is_some() && swatch(b).is_some())
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// Corner radius of glass of that size.
pub fn radius(st: &State, what: &What, (w, h): (f32, f32)) -> f32 {
    let round = match what {
        What::Desk(_) => return crate::desk::CORNER,
        What::Card(_) | What::Joined => h / 2.0,
        What::Island(_) => (w.min(h) / 2.0).min(24.0),
        What::Menu(_) | What::Widget(smooth_core::config::Island::Tray) => 18.0,
        What::Carried(_) => 15.0,
        What::Tip(_) => 11.0,
        What::Widget(_) | What::Weather | What::Calendar | What::Windows(_) | What::BarFolder(_) => 24.0,
        _ => 28.0,
    };
    round * st.cfg.look.corners / 100.0
}

pub fn draw(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Home => home::draw(ui),
        What::Player => home::player(ui),
        What::Note => note::draw(ui),
        What::Calendar => home::month(ui),
        What::Start => start::draw(ui),
        What::StartFolder(_) => start::folder(ui),
        What::BarFolder(id) => start::bar_folder(ui, *id),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Shot => clips::shot(ui),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Card(k) => cards::draw(ui, *k),
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Joined => discord::draw(ui),
        What::Settings(_) => {}
        What::Welcome(n) => welcome::draw(ui, *n),
        What::Desk(r) => crate::desk::draw(ui, *r),
    }
}

/// Paint what a view has put on a layer of its own.
pub fn sprite(p: &mut smooth_compose::Painter, st: &State, ctx: Ctx, d: &crate::ui::Drawn, r: smooth_core::Rect) {
    use crate::ui::Drawn;
    match d {
        Drawn::Piece(what, held) => p.inner(r, |p| bar::paint_piece(p, st, ctx, *what, *held)),
        d => crate::ui::draw_sprite(p, &st.pal, d, r),
    }
}

pub use bar::singing;
pub use home::{crowded_out, day, day_row};
/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    match w {
        What::Home | What::Player => home::body(ui),
        What::Start => start::body(ui),
        What::StartFolder(_) => start::folder_body(ui),
        What::BarFolder(id) => start::bar_folder_body(ui, *id),
        What::Clips => clips::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Update => update::body(ui),
        What::Desk(r) => crate::desk::body(ui, *r),
        What::Menu(m) => menu::body(ui, m),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let home = key(&st, &What::Home, 0);
        st.tab = Tab::Todo;
        let todo = key(&st, &What::Home, 0);
        assert_eq!(change(&home, &todo), Change::Content);
        st.month = true;
        assert_eq!(change(&todo, &key(&st, &What::Home, 0)), Change::InPlace);
        let prefs = |t| What::Desk(crate::desk::Room::Prefs(t));
        assert_eq!(change(&key(&st, &prefs(crate::desk::Topic::General), 0), &key(&st, &prefs(crate::desk::Topic::Glass), 0)), Change::Content);
        let clips = key(&st, &What::Clips, 0);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, &What::Clips, 0)), Change::Content);
        let start = key(&st, &What::Start, 0);
        st.start_folder = Some(1);
        assert_eq!(change(&start, &key(&st, &What::Start, 0)), Change::InPlace);
        assert_eq!(change(&key(&st, &What::Quick(Quick::Main), 0), &key(&st, &What::Quick(Quick::Wifi), 0)), Change::Page);
        assert_eq!(change(&key(&st, &What::Welcome(0), 0), &key(&st, &What::Welcome(1), 0)), Change::Page);
        assert_eq!(change(&home, &key(&st, &prefs(crate::desk::Topic::General), 0)), Change::Page);
        let tip = |t: &str| What::Tip(t.into());
        assert_eq!(change(&key(&st, &tip("12 MB/s"), 0), &key(&st, &tip("13 MB/s"), 0)), Change::InPlace);
        assert!(flows(&tip("#ff0000"), &tip("#ff0011")) && !flows(&tip("One icon"), &tip("Another")));
        let pill = |st: &State, monitor| key(st, &What::Island(smooth_core::config::Island::Pill), monitor);
        st.track = Some(crate::state::tests::track("player", true));
        let plain = pill(&st, 1);
        st.keys = Some(Keys { monitor: 1, width: 200.0, hold: false });
        assert_eq!((change(&plain, &pill(&st, 1)), change(&plain, &pill(&st, 2))), (Change::Content, Change::InPlace));
        // The title stays where it is when the words come, go on or stop.
        let line = |at| smooth_core::lyrics::Line { at, text: "La".into() };
        st.lyrics = Some([line(0.0), line(1.0)].into());
        let words = pill(&st, 2);
        assert_eq!((change(&plain, &words), change(&words, &pill(&st, 1))), (Change::InPlace, Change::Content));
        st.track.as_mut().unwrap().position = 1.5;
        assert_eq!(change(&words, &pill(&st, 2)), Change::InPlace);
    }
}
