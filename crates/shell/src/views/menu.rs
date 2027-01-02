//! Right-click menus.
use crate::files::view::glyph;
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{AtRest, Bar, Calendar, Config, Corner, DateShows, Detail, Engine};
use smooth_core::i18n::tr;
use smooth_core::jumps;
use smooth_core::removal::{self, Remove};
use smooth_core::start::Tile;
use smooth_core::stash::StashKind;
use smooth_core::{rect, Rect};
use smooth_platform::desktop::{By, Do, Thing, Verb};
use smooth_platform::stats::{may_end, Process};
use smooth_platform::util;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
    /// The keys that do the same, or a sign for more.
    key: &'static str,
    /// Instead of the glyph: a picture by its name.
    pic: Option<String>,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
const PICTURES: f32 = 44.0;
/// Instead of keys: leads to another page.
const MORE: &str = ">";
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// And one below it that says more.
const NOTE: char = '\u{1}';
const NOTE_H: f32 = 22.0;
/// Leaves the place of the icon empty.
const NONE: char = '\0';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
pub fn ending(st: &State, p: &Process) -> String {
    tr("End {}?").replace("{}", &st.app_name(&p.exe))
}
/// What can be done with a program from a list of the hungriest: nothing with most of what belongs to Windows.
pub fn program(p: &Process) -> Option<Act> {
    p.exe.contains('\\').then(|| Act::Open(What::Menu(Menu::Program(p.clone()))))
}
fn items(st: &State, ctx: Ctx, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, key: "", pic: None });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, key: "", pic: None });
    let says = |glyph, label| Some(Item { glyph, label, act: Act::None, bad: false, key: "", pic: None });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, ctx.monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            // Above the rest, as on the taskbar of Windows. The other lines need about 400 pixels.
            let most = (((ctx.h - 480.0) / ROW) as usize).clamp(3, 12);
            for group in jumps::fit(&st.jumps, most, &["New window", tr("New window")]) {
                let glyph = if group.title.is_empty() { g::RIGHT } else { g::CLOCK };
                if !group.title.is_empty() {
                    v.push(i(QUESTION, &group.title, Act::None));
                }
                let act = |j: &jumps::Jump| if j.exe.is_empty() { Act::Document(id.clone(), j.args.clone()) } else { Act::Jump(j.exe.clone(), j.args.clone()) };
                v.extend(group.jumps.iter().map(|j| i(glyph, &j.label, act(j))));
                v.push(None);
            }
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if st.in_tray {
                let (k, on) = (id.clone(), st.cfg.bar.by_tray.contains(id));
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| if on { c.bar.by_tray.retain(|x| *x != k) } else { c.bar.by_tray.push(k.clone()) }));
                v.push(i(if on { g::CHECK } else { NONE }, tr("Open by its tray icon"), act));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            // Pinning and closing come last, where Windows has them. What only I have is above.
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            if !st.cfg.bar.locked {
                v.extend(folders(st, ctx, id).into_iter().map(|(glyph, label, act)| i(glyph, &label, act)));
            }
            v.push(i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())));
            if st.cfg.bar.icons.contains_key(id) {
                v.push(i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())));
            }
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from taskbar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to taskbar"), Act::Pin(id.clone())) });
            if open {
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
                // Last, where Windows has it.
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
            }
            v
        }
        Menu::One(id, window) => {
            let mut v = items(st, ctx, &Menu::App(id.clone()));
            if st.windows_on(id, ctx.monitor).len() > 1 {
                v.push(i(g::CLOSE, tr("Close window"), Act::CloseWindow(*window)));
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.push(None);
            let mut pins = pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act));
            v.extend(pins.next());
            let start = st.start_pins();
            if let Some(f) = st.start_folder().filter(|f| f.apps.contains(id)) {
                v.push(i(g::BACK, tr("Move out of folder"), Act::MoveOut(f.id, id.clone())));
            } else if let Some(next) = start.neighbour(id) {
                // What dragging does, for the keyboard.
                v.extend(start.folders().take(4).map(|f| i(g::FOLDER, &tr("Move to {}").replacen("{}", &f.name, 1), Act::Group(id.clone(), Tile::Folder(f.id)))));
                v.push(i(g::ADD, &tr("New folder with {}").replacen("{}", &st.app_name(next), 1), Act::Group(id.clone(), Tile::App(next.into()))));
            }
            v.extend(pins);
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if st.cfg.search.all_apps && !start.contains(id) {
                let (k, hidden) = (id.clone(), st.cfg.search.hidden.contains(id));
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| if hidden { c.search.hidden.retain(|x| *x != k) } else { c.search.hidden.push(k.clone()) }));
                v.push(if hidden { i(g::APPS, tr("Show again"), act) } else { i(g::HIDE, tr("Hide from Start"), act) });
            }
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Letters => vec![],
        Menu::StartFolder(id) => {
            vec![i(g::FOLDER, tr("Open folder"), Act::StartTile(smooth_core::start::Tile::Folder(*id))), i(g::EDIT, tr("Rename"), Act::EditFolder(*id)), i(g::APPS, tr("Ungroup"), Act::Ungroup(*id))]
        }
        Menu::BarFolder(id) => {
            vec![i(g::FOLDER, tr("Open folder"), Act::Open(What::BarFolder(*id))), i(g::EDIT, tr("Rename"), Act::NameFolder(*id)), i(g::APPS, tr("Ungroup"), Act::Scatter(*id))]
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, key: "", pic: None };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Program(p) => {
            let mut v = vec![i(g::FOLDER, tr("Open file location"), Act::Reveal(p.exe.clone()))];
            if may_end(p) {
                v.extend([None, bad(g::STOP, tr("End task"), Act::Open(What::Menu(Menu::End(p.clone()))))]);
            }
            v
        }
        Menu::End(p) => {
            let lost = says(NOTE, tr("What is not saved in it is lost").into());
            vec![says(QUESTION, ending(st, p)), lost, None, bad(g::STOP, tr("End task"), Act::EndProgram(p.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            let mut v =
                vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Open file location"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy as path"), Act::Copy(path.clone()))];
            // The search finds files that are on no list.
            if st.recent.iter().any(|r| r.1.eq_ignore_ascii_case(path)) {
                v.extend([None, i(g::CLOSE, tr("Remove from the list"), Act::Unlist(path.clone()))]);
            }
            v
        }
        Menu::Desktop(p) => desktop(st, *p),
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            if !super::bar::opens_quick(st) {
                v.extend([i(g::WIFI[4], tr("Quick settings"), Act::Open(What::Quick(Quick::Main))), None]);
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                i(g::CLOSE, tr("Quit"), Act::Quit),
                None,
                // The two that Windows has, in its order.
                i(g::SPEED, tr("Task Manager"), Act::Url(smooth_platform::util::system("taskmgr.exe"))),
                i(g::ISLANDS, tr("Taskbar settings"), Act::Open(What::Settings(Page::Islands))),
            ]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(smooth_core::i18n::AUTO, tr("Auto"))];
            v.extend(smooth_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Corner => Corner::ALL
            .iter()
            .map(|to| {
                let to = *to;
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.alerts.place = to));
                i(if st.cfg.alerts.place == to { g::CHECK } else { NONE }, super::settings::corner_name(to), act)
            })
            .collect(),
        Menu::Calendar => {
            let line = |of: Calendar| {
                i(if st.cfg.general.calendar == of { g::CHECK } else { NONE }, super::settings::calendar_name(of), Act::Set(std::rc::Rc::new(move |c: &mut Config| c.general.calendar = of)))
            };
            Calendar::MAIN.map(line).into()
        }
        Menu::SecondCalendar => {
            let line = |of: Calendar| {
                i(
                    if st.cfg.general.second_calendar == of { g::CHECK } else { NONE },
                    super::settings::calendar_name(of),
                    Act::Set(std::rc::Rc::new(move |c: &mut Config| c.general.second_calendar = of)),
                )
            };
            Calendar::ALL.iter().filter(|of| **of != st.cfg.general.calendar).map(|of| line(*of)).collect()
        }
        Menu::Fonts => {
            let now = st.cfg.look.font.as_str();
            let line = |font: &str, label: &str| {
                let chosen = font.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| c.look.font = chosen.clone()));
                i(if now.eq_ignore_ascii_case(font) { g::CHECK } else { NONE }, label, act)
            };
            // The one in use comes first, even if it is not installed any more.
            let used = Some(now).filter(|n| !n.is_empty()).map(|n| line(n, n));
            let others = st.fonts.iter().filter(|f| !f.eq_ignore_ascii_case(now)).map(|f| line(f, f));
            [line("", tr("Like Windows"))].into_iter().chain(used).chain([None]).chain(others).collect()
        }
        Menu::Engine => {
            let now = st.cfg.search.engine;
            let line = |e: Engine, label: &str| i(if now == e { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c: &mut Config| c.search.engine = e)));
            Engine::KNOWN.iter().map(|k| line(k.0, k.1)).chain([None, line(Engine::Own, tr("Another one"))]).collect()
        }
        Menu::System => {
            let tools = ["Installed apps", "Power options", "Event Viewer", "About this PC", "Device Manager", "Network connections", "Disk Management", "Computer Management"];
            let mut v: Vec<_> = tools
                .into_iter()
                .filter_map(|t| {
                    let (glyph, label, act) = search::tool(t)?;
                    Some(i(glyph, if t == "About this PC" { tr("System") } else { label }, act))
                })
                .collect();
            v.extend([
                i(g::CODE, tr("Terminal"), Act::Terminal(false)),
                i(g::SHIELD, tr("Terminal (Admin)"), Act::Terminal(true)),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url(util::system("taskmgr.exe"))),
                i(g::SETTINGS, tr("Settings"), Act::Url("ms-settings:".into())),
                i(g::FOLDER, tr("File Explorer"), Act::Url(util::files())),
                i(g::SEARCH, tr("Search"), Act::Open(What::Start)),
                i(g::WINDOW, tr("Run"), Act::RunDialog),
                None,
                Some(Item { glyph: g::POWER, label: tr("Shut down or sign out").into(), act: Act::Open(What::Menu(Menu::Power)), bad: false, key: MORE, pic: None }),
                i(g::HIDE, tr("Desktop"), Act::ShowDesktop),
            ]);
            v
        }
        Menu::Screens => {
            let now = st.only().map(|d| &d.key);
            let line = |key: Option<&String>, label: &str| i(if now == key { g::CHECK } else { NONE }, label, Act::Only(key.cloned()));
            [line(None, tr("All screens"))].into_iter().chain(st.choice().iter().map(|d| line(Some(&d.key), &d.name))).collect()
        }
        Menu::Date => {
            let line = |d: DateShows| {
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.status.date = d));
                i(if st.cfg.status.date == d { g::CHECK } else { NONE }, &super::settings::date_name(st, d), act)
            };
            DateShows::ALL.iter().map(|d| line(*d)).collect()
        }
        Menu::Keyboard => {
            let now = &st.keyboard;
            let mut v: Vec<_> = now.layouts.iter().map(|l| i(if l.id == now.id { g::CHECK } else { NONE }, &l.name, Act::Keyboard(l.id))).collect();
            v.extend([None, i(g::SETTINGS, tr("Language settings"), Act::Url("ms-settings:regionlanguage".into()))]);
            v
        }
        Menu::AtRest => {
            let now = st.cfg.pill.at_rest;
            let line = |(which, label): (AtRest, &str)| i(if now == which { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.pill.at_rest = which)));
            super::settings::at_rest().map(line).into()
        }
        Menu::Desktops => {
            let desks = &st.desks;
            let mut v: Vec<_> = (0..desks.all.len()).map(|n| i(if n == desks.shown { g::CHECK } else { NONE }, &super::bar::desk_name(st, n), Act::Desktop(n))).collect();
            v.extend([None, i(g::ADD, tr("New desktop"), Act::NewDesktop)]);
            if desks.all.len() > 1 {
                v.push(i(g::CLOSE, tr("Close desktop"), Act::CloseDesktop));
            }
            v.extend([i(g::TASK_VIEW, tr("Task View"), Act::TaskView), None, i(g::ISLANDS, tr("Taskbar settings"), Act::Open(What::Settings(Page::Islands)))]);
            v
        }
        Menu::Drive => {
            let bar = &st.cfg.bar;
            let line = |to: String, label: &str, now| i(if now { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.bar.drive = to.clone())));
            let shown = bar.drives(&st.stats.disks, |d| d.letter);
            let all = bar.drive == Bar::ALL_DRIVES;
            let mut v: Vec<_> = st.stats.disks.iter().map(|d| line(d.letter.into(), &d.name(), !all && shown.contains(d))).collect();
            v.push(line(Bar::ALL_DRIVES.into(), tr("All together"), all));
            v
        }
        Menu::RecycleBin => {
            vec![i(g::FOLDER, tr("Open"), Act::Url(super::bar::BIN.into())), None, bad(g::DELETE, tr("Empty Recycle Bin"), Act::EmptyRecycleBin)]
        }
        Menu::Adapter => {
            let now = &st.cfg.bar.adapter;
            let line = |id: &str, label: &str| {
                let to = id.to_string();
                i(if now == id { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.bar.adapter = to.clone())))
            };
            std::iter::once(line("", tr("Automatic"))).chain(st.adapters.iter().map(|a| line(&a.id, &a.name))).collect()
        }
        Menu::Card => {
            let now = &st.cfg.bar.card;
            let line = |to: &str, label: &str| {
                let to = to.to_string();
                i(if *now == to { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.bar.card = to.clone())))
            };
            std::iter::once(line("", tr("Automatic"))).chain(st.cards().iter().map(|c| line(c, c))).collect()
        }
        Menu::Limits => {
            let now = st.cfg.ai.detail;
            let line = |(which, label): (Detail, &str)| i(if now == which { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.ai.detail = which)));
            super::settings::details().map(line).into()
        }
        Menu::Power => {
            let mut v = vec![i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)), i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep))];
            if st.can_hibernate {
                v.push(i(g::HIBERNATE, tr("Hibernate"), Act::Session(Session::Hibernate)));
            }
            v.extend([
                i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
                None,
                i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
                i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            ]);
            v
        }
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from taskbar")) } else { (g::PIN, tr("Pin to taskbar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone())), i(g::HIDE, tr("Hide this icon"), super::quick::toggle_hidden(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Sender(id, flash) => {
            let off = tr("Turn off all notifications for {}").replace("{}", &st.app_name(id));
            let mut v = vec![i(g::SETTINGS, tr("Go to notification settings"), Act::Open(What::Settings(Page::Alerts))), i(g::BELL, &off, Act::TurnOff(id.clone())), None];
            v.push(i(if st.cfg.alerts.muted.contains(id) { g::CHECK } else { g::MUTE }, &tr("Keep {} quiet").replace("{}", &st.app_name(id)), Act::Hush(id.clone(), false)));
            if *flash {
                v.push(i(g::HIDE, tr("Ignore when it flashes"), Act::Hush(id.clone(), true)));
            }
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Open file location"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.color().is_some() => v.extend(x.color().into_iter().flat_map(|c| [c.css_rgb(), c.css_hsl()]).map(|t| i(g::COPY, &t, Act::Copy(t.clone())))),
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Open file location"), Act::Reveal(p.clone()))]);
                    if st.reads == Some(true) {
                        v.push(i(g::TEXT, tr("Copy the text in it"), Act::Words(p.clone())));
                    }
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// The same for the settings, which show them all at once: what each is called, whether it is the one, and what chooses it.
pub fn choices(st: &State, ctx: Ctx, m: &Menu) -> Vec<(String, bool, Act)> {
    items(st, ctx, m).into_iter().flatten().map(|i| (i.label, i.glyph == g::CHECK, i.act)).collect()
}

/// The row of pictures above the rest: what is done most with files.
fn pictures(st: &State, m: &Menu) -> Vec<(char, &'static str, Act)> {
    let v = &st.spot.things;
    if *m != Menu::Desktop(Part::First) || v.is_empty() {
        return vec![];
    }
    let all = |f: fn(&Thing) -> bool| v.iter().all(f);
    let verb = |v| Act::OnDesktop(Do::Verb(v));
    let mut out = vec![];
    if all(|t| t.copy) {
        if all(|t| t.delete) {
            out.push((glyph::CUT, tr("Cut"), verb(Verb::Cut)));
        }
        out.push((g::COPY, tr("Copy"), verb(Verb::Copy)));
    }
    if v.len() == 1 && v[0].rename {
        out.push((glyph::RENAME, tr("Rename"), Act::OnDesktop(Do::Rename)));
    }
    if all(|t| !t.path.is_empty() && !t.folder) {
        out.push((glyph::SHARE, tr("Share"), verb(Verb::Share)));
    }
    if all(|t| t.delete) {
        out.push((g::DELETE, tr("Delete"), verb(Verb::Delete)));
    }
    out
}
fn desktop(st: &State, part: Part) -> Vec<Option<Item>> {
    let s = &st.spot;
    let i = |glyph, label: &str, key, act| Some(Item { glyph, label: label.into(), act, bad: false, key, pic: None });
    let to = |p| Act::Open(What::Menu(Menu::Desktop(p)));
    let mark = |on| if on { g::CHECK } else { NONE };
    match part {
        Part::First if !s.things.is_empty() => things(&s.things),
        Part::First => {
            let mut v = vec![
                i(glyph::GRID, tr("View"), MORE, to(Part::View)),
                i(glyph::SORT, tr("Sort by"), MORE, to(Part::Sort)),
                i(g::REFRESH, tr("Refresh"), "F5", Act::OnDesktop(Do::Refresh)),
                None,
                i(g::ADD, tr("New"), MORE, to(Part::New)),
            ];
            if s.paste {
                v.push(i(g::PASTE, tr("Paste"), "Ctrl+V", Act::OnDesktop(Do::Paste)));
            }
            v.push(None);
            v.push(i(g::SCREEN, tr("Display settings"), "", Act::Url("ms-settings:display".into())));
            v.push(i(g::BRUSH, tr("Personalize"), "", Act::Url("ms-settings:personalization-background".into())));
            if smooth_platform::desktop::has_terminal() {
                v.push(i(glyph::TERMINAL, tr("Open in Terminal"), "", Act::OnDesktop(Do::Terminal)));
            }
            v.push(None);
            v.push(i(g::MORE, tr("Show more options"), MORE, Act::Extras));
            v
        }
        Part::More(page) => {
            let Some(p) = st.extras.get(page as usize) else { return vec![] };
            let mut v: Vec<_> = p
                .rows
                .iter()
                .enumerate()
                .map(|(n, r)| {
                    let r = r.as_ref()?;
                    let key = if r.page.is_some() { MORE } else { "" };
                    let act = r.page.map_or(Act::Extra(r.id), |p| to(Part::More(p)));
                    Some(Item { glyph: mark(r.checked), label: r.name.clone(), act, bad: false, key, pic: r.icon.is_some().then(|| crate::icons::extra(page as usize, n)) })
                })
                .collect();
            if p.rows.is_empty() {
                v.push(i(NONE, tr("Nothing found"), "", Act::None));
            }
            v
        }
        Part::View => {
            let size = |label, px, on| i(mark(on), label, "", Act::OnDesktop(Do::Icons(px)));
            vec![
                size(tr("Large icons"), 96, s.size > 64),
                size(tr("Medium icons"), 48, (33..=64).contains(&s.size)),
                size(tr("Small icons"), 32, s.size <= 32),
                None,
                i(mark(s.arranged), tr("Auto arrange icons"), "", Act::OnDesktop(Do::Arrange(!s.arranged))),
                i(mark(s.grid), tr("Align icons to grid"), "", Act::OnDesktop(Do::Grid(!s.grid))),
                None,
                i(mark(s.shown), tr("Show desktop icons"), "", Act::OnDesktop(Do::Show)),
            ]
        }
        Part::Sort => {
            let v = By::ALL.map(|b| {
                let name = match b {
                    By::Name => tr("Name"),
                    By::Size => tr("Size"),
                    By::Kind => tr("Item type"),
                    By::Date => tr("Date modified"),
                };
                i(mark(s.by == Some(b)), name, "", Act::OnDesktop(Do::Sort(b)))
            });
            v.into()
        }
        Part::New => {
            let mut v = vec![i(g::FOLDER, tr("Folder"), "", Act::OnDesktop(Do::NewFolder(tr("New folder").into())))];
            v.extend(st.kinds.iter().map(|(end, name)| i(g::FILE, name, "", Act::OnDesktop(Do::NewFile(end.clone())))));
            v
        }
    }
}
const PICTURE: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "heic"];
fn things(v: &[Thing]) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, key, act| Some(Item { glyph, label: label.into(), act, bad: false, key, pic: None });
    let verb = |v| Act::OnDesktop(Do::Verb(v));
    let paths: Vec<_> = v.iter().map(|t| t.path.clone()).filter(|p| !p.is_empty()).collect();
    let file = paths.len() == v.len();
    let one = v.first().filter(|_| v.len() == 1);
    let ends = |t: &Thing, all: &[&str]| t.path.rsplit_once('.').is_some_and(|e| all.contains(&e.1.to_lowercase().as_str()));
    let mut m = vec![i(glyph::OPEN, tr("Open"), "Enter", verb(Verb::Open))];
    if let Some(t) = one {
        if t.bin {
            m.push(i(g::DELETE, tr("Empty Recycle Bin"), "", Act::OnDesktop(Do::EmptyBin)));
        }
        if ends(t, &["exe", "lnk", "bat", "cmd", "msi"]) && !t.folder {
            m.push(i(g::SHIELD, tr("Run as administrator"), "", verb(Verb::Admin)));
        } else if file && !t.folder && !ends(t, &["url"]) {
            m.push(i(glyph::OPEN_WITH, tr("Open with"), "", Act::OnDesktop(Do::OpenWith(t.path.clone()))));
        }
        if ends(t, &PICTURE) {
            m.push(i(g::BRUSH, tr("Set as desktop background"), "", Act::Wallpaper(t.path.clone())));
        }
    }
    if file {
        m.push(i(g::COPY, tr("Copy as path"), "Ctrl+Shift+C", Act::Copy(paths.join("\r\n"))));
    }
    m.extend([i(g::INFO, tr("Properties"), "Alt+Enter", verb(Verb::Properties)), None]);
    if let Some(t) = one.filter(|t| ends(t, &PICTURE)) {
        m.push(i(g::EDIT, tr("Edit in Paint"), "", Act::OnDesktop(Do::Paint(t.path.clone()))));
    }
    if file && v.iter().all(|t| t.delete) {
        m.push(i(glyph::MOVE, tr("Move to folder"), "", Act::OnDesktop(Do::MoveTo(paths.clone()))));
    }
    if m.last().is_some_and(|l| l.is_some()) {
        m.push(None);
    }
    m.push(i(g::MORE, tr("Show more options"), MORE, Act::Extras));
    m
}
/// The letters stand in rows, so that they are close to each other.
const LETTER: f32 = 38.0;
const LETTERS: usize = 7;

fn letters(ui: &mut Ui) {
    let mut a = ui.p.area().inset(7.0, 7.0);
    let all = crate::views::start::letters(ui.st);
    for row in all.chunks(LETTERS) {
        let mut line = a.cut_top(LETTER);
        for (l, _) in row {
            let (r, l) = (line.cut_left(LETTER), l.to_string());
            ui.spot(r.inset(1.0, 1.0), &l, 11.0, Act::Letter(l.chars().next().unwrap_or_default()));
            ui.center(&l, r, 14.0, 600, ui.c.text);
        }
    }
}

/// So much of a list without end is seen at once. The half row says that there is more.
const SEEN: f32 = 10.5 * ROW;
fn scrolls(ctx: Ctx, m: &Menu, items: &[Option<Item>]) -> bool {
    // Other programs can add any number of things.
    *m == Menu::Fonts || matches!(m, Menu::Desktop(_)) && height(items, 26.0) > ctx.h - 90.0
}
/// The menu that opens next to one when this is chosen in it, as in Windows. The others take its place.
pub fn leads(from: &Menu, a: &Act) -> Option<Menu> {
    match (from, a) {
        (Menu::Desktop(_), Act::Extras) => Some(Menu::Desktop(Part::More(0))),
        (Menu::Desktop(_), Act::Open(What::Menu(m @ Menu::Desktop(_)))) | (Menu::System, Act::Open(What::Menu(m @ Menu::Power))) => Some(m.clone()),
        _ => None,
    }
}
/// The languages are read down one column after the other, so that all of them are seen at once.
fn columns(m: &Menu) -> usize {
    match m {
        Menu::Language => 3,
        _ => 1,
    }
}
fn tall(i: &Option<Item>, row: f32) -> f32 {
    match i {
        None => GAP,
        Some(i) if i.glyph == NOTE => NOTE_H,
        Some(_) => row,
    }
}
fn height(items: &[Option<Item>], row: f32) -> f32 {
    items.iter().map(|i| tall(i, row)).sum()
}
/// Less where a long menu would not fit above the bar otherwise.
fn row_height(ctx: Ctx, items: &[Option<Item>]) -> f32 {
    let rows = items.iter().flatten().count().max(1);
    let room = ctx.h - 90.0 - (items.len() - rows) as f32 * GAP;
    (room / rows as f32).floor().clamp(20.0, ROW)
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if *m == Menu::Letters {
        let n = crate::views::start::letters(st).len().max(1);
        return (n.min(LETTERS) as f32 * LETTER + 14.0, n.div_ceil(LETTERS) as f32 * LETTER + 14.0);
    }
    let v = items(st, ctx, m);
    let keys = v.iter().flatten().filter(|i| !i.key.is_empty()).map(|i| sh.measure(&i.label, 13.0, 400, None).0 + 26.0 + if i.key == MORE { 0.0 } else { sh.measure(i.key, 11.0, 400, None).0 });
    let top = pictures(st, m);
    let above = if top.is_empty() { 0.0 } else { PICTURES };
    let least = if columns(m) > 1 { 0.0 } else { (top.len() as f32 * 42.0 - 54.0).max(120.0) };
    let w = v.iter().flatten().map(|i| match i.glyph {
        QUESTION => sh.measure(&i.label, 13.0, 600, None).0 - 28.0,
        NOTE => sh.measure(&i.label, 12.0, 400, None).0 - 28.0,
        _ => sh.measure(&i.label, 13.0, 400, None).0,
    });
    let cols = columns(m);
    let w = w.chain(keys).fold(least, f32::max).min(if matches!(m, Menu::App(_)) { 400.0 } else { 320.0 });
    let first = &v[..v.len().div_ceil(cols)];
    let h = if scrolls(ctx, m, &v) { height(&v, ROW).min(if *m == Menu::Fonts { SEEN } else { ctx.h - 90.0 }) } else { height(first, row_height(ctx, first)) };
    ((w.ceil() + 54.0) * cols as f32 + 14.0, above + h + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    if *m == Menu::Letters {
        return letters(ui);
    }
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    let top = pictures(ui.st, m);
    if !top.is_empty() {
        let r = a.cut_top(PICTURES);
        for ((gl, label, act), r) in top.iter().zip(rect(r.x, r.y, r.w, r.h - 6.0).columns(top.len(), 0.0)) {
            ui.p.icon(*gl, r, 16.0, c.text);
            ui.spot(r, label, 11.0, act.clone()).tip = Some(label.to_string());
        }
    }
    let mut items = items(ui.st, ui.ctx, m);
    if scrolls(ui.ctx, m, &items) {
        ui.out.body = Some((a, height(&items, ROW)));
        return;
    }
    let (n, w) = (items.len().div_ceil(columns(m)), a.w / columns(m) as f32);
    let row = row_height(ui.ctx, &items[..n]);
    while !items.is_empty() {
        let rest = items.split_off(n.min(items.len()));
        rows(ui, m, a.cut_left(w), std::mem::replace(&mut items, rest), row);
    }
}
/// The rows of a menu that scrolls.
pub fn body(ui: &mut Ui, m: &Menu) {
    rows(ui, m, ui.p.area(), items(ui.st, ui.ctx, m), ROW);
}
fn rows(ui: &mut Ui, m: &Menu, mut a: Rect, items: Vec<Option<Item>>, row: f32) {
    let c = ui.c;
    for i in items {
        let r = a.cut_top(tall(&i, row));
        let Some(i) = i else {
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        if i.glyph == NOTE {
            ui.text(&i.label, rect(r.x + 11.0, r.y - 5.0, r.w - 22.0, 18.0), 12.0, 400, c.dim);
            continue;
        }
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        // It stays marked while its menu is open next to it.
        if leads(m, &i.act).is_some_and(|to| ui.st.led.contains(&to)) {
            ui.p.fill(r, 11.0, c.raised);
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if let Some(k) = &i.pic {
            ui.picture(&IconRef::File(k.clone()), place.center(16.0, 16.0));
        } else if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        if i.key == MORE {
            ui.p.icon(g::RIGHT, q.cut_right(14.0), 10.0, c.faint);
        } else if !i.key.is_empty() {
            ui.right(i.key, q, 11.0, 400, c.faint);
        }
        ui.text(&i.label, q, 13.0, 400, col);
    }
}

/// What dragging does with an app and the folders of the bar, for the keyboard.
fn folders(st: &State, ctx: Ctx, id: &str) -> Vec<(char, String, Act)> {
    let all = &st.cfg.bar.folders;
    if all.with(id).is_some() {
        return vec![(g::BACK, tr("Move out of folder").into(), Act::TakeOut(id.into()))];
    }
    let mut v: Vec<_> = all.0.iter().take(3).map(|f| (g::FOLDER, tr("Move to {}").replacen("{}", &f.name, 1), Act::IntoFolder(id.into(), Tile::Folder(f.id)))).collect();
    let apps: Vec<_> = st.apps_on(ctx.monitor).into_iter().map(|t| t.id).filter(|a| all.with(a).is_none()).collect();
    let next = apps.iter().position(|a| a == id).and_then(|n| apps.get(n + 1).or(n.checked_sub(1).map(|n| &apps[n])));
    v.extend(next.map(|a| (g::ADD, tr("New folder with {}").replacen("{}", &st.app_name(a), 1), Act::IntoFolder(id.into(), Tile::App(a.clone())))));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_menu_opens_next_to_its_row_and_stays_on_the_screen() {
        use crate::layout::next_to;
        let mut st = crate::ui::tests::state();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1366.0, h: 768.0 };
        let row = |x, y| rect(x, y, 200.0, 34.0);
        let r = next_to(&st, ctx, row(100.0, 300.0), (180.0, 200.0));
        assert_eq!((r.x, r.y + 7.0), (304.0, 300.0), "level with the row");
        let r = next_to(&st, ctx, row(1150.0, 700.0), (180.0, 200.0));
        assert!(r.right() == 1146.0 && r.bottom() < 768.0 - 40.0, "above the bar: {r:?}");
        st.rtl = true;
        assert_eq!(next_to(&st, ctx, row(600.0, 300.0), (180.0, 200.0)).right(), 596.0);
        // However much other programs add.
        let one = smooth_core::extras::Row { name: "Something".into(), ..Default::default() };
        st.extras = vec![smooth_core::extras::Page { rows: vec![Some(one); 60], ..Default::default() }];
        let sh = smooth_compose::Gfx::fonts().unwrap();
        assert!(size(&st, &sh, ctx, &Menu::Desktop(Part::More(0))).1 < 768.0 - 60.0);
    }
    #[test]
    fn only_some_rows_lead_to_a_menu_next_to_it() {
        let to = |m| Act::Open(What::Menu(m));
        assert_eq!(leads(&Menu::Desktop(Part::First), &Act::Extras), Some(Menu::Desktop(Part::More(0))));
        assert_eq!(leads(&Menu::Desktop(Part::First), &to(Menu::Desktop(Part::View))), Some(Menu::Desktop(Part::View)));
        assert_eq!(leads(&Menu::System, &to(Menu::Power)), Some(Menu::Power));
        assert_eq!(leads(&Menu::StartApp("a".into()), &to(Menu::Uninstall("a".into()))), None, "a question takes the place of the menu");
    }
    #[test]
    fn the_typeface_in_use_comes_first_and_only_once() {
        let mut st = crate::ui::tests::state();
        st.fonts = ["Arial", "Consolas", "Georgia"].map(String::from).into();
        let mut list = |font: &str| {
            st.cfg.look.font = font.into();
            let all = items(&st, crate::ui::tests::screen(1080.0), &Menu::Fonts);
            let chosen: Vec<_> = all.iter().flatten().filter(|i| i.glyph == g::CHECK).map(|i| i.label.clone()).collect();
            (chosen, all.into_iter().flatten().skip(1).map(|i| i.label).collect::<Vec<_>>())
        };
        assert_eq!(list(""), (vec!["Like Windows".into()], vec!["Arial".into(), "Consolas".into(), "Georgia".into()]));
        assert_eq!(list("georgia"), (vec!["georgia".into()], vec!["georgia".into(), "Arial".into(), "Consolas".into()]));
        assert_eq!(list("Gone").1.len(), 4, "one that is not there any more can be seen and left");
    }
}
