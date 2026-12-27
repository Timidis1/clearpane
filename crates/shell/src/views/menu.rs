//! Right-click menus.
use crate::files::view::glyph;
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::Corner;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;
use smooth_platform::desktop::{By, Do, Thing, Verb};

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
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, key: "", pic: None });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, key: "", pic: None });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, key: "", pic: None };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Desktop(p) => desktop(st, *p),
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.general.language = chosen.clone()));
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
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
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
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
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

/// The row of pictures above the rest: what is done most with files.
fn pictures(st: &State, m: &Menu) -> Vec<(char, &'static str, Act)> {
    let v = &st.spot.things;
    if *m != Menu::Desktop(Part::First) || v.is_empty() {
        return vec![];
    }
    let all = |f: fn(&Thing) -> bool| v.iter().all(f);
    let verb = |v| Act::Desktop(Do::Verb(v));
    let mut out = vec![];
    if all(|t| t.copy) {
        if all(|t| t.delete) {
            out.push((glyph::CUT, tr("Cut"), verb(Verb::Cut)));
        }
        out.push((g::COPY, tr("Copy"), verb(Verb::Copy)));
    }
    if v.len() == 1 && v[0].rename {
        out.push((glyph::RENAME, tr("Rename"), Act::Desktop(Do::Rename)));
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
    let back = |label| i(g::BACK, label, "", to(Part::First));
    match part {
        Part::First if !s.things.is_empty() => things(&s.things),
        Part::First => {
            let mut v = vec![
                i(glyph::GRID, tr("View"), MORE, to(Part::View)),
                i(glyph::SORT, tr("Sort by"), MORE, to(Part::Sort)),
                i(g::REFRESH, tr("Refresh"), "F5", Act::Desktop(Do::Refresh)),
                None,
                i(g::ADD, tr("New"), MORE, to(Part::New)),
            ];
            if s.paste {
                v.push(i(g::PASTE, tr("Paste"), "Ctrl+V", Act::Desktop(Do::Paste)));
            }
            v.push(None);
            v.push(i(g::SCREEN, tr("Display settings"), "", Act::Url("ms-settings:display".into())));
            v.push(i(g::BRUSH, tr("Personalize"), "", Act::Url("ms-settings:personalization-background".into())));
            if smooth_platform::desktop::has_terminal() {
                v.push(i(glyph::TERMINAL, tr("Open in Terminal"), "", Act::Desktop(Do::Terminal)));
            }
            v.push(None);
            v.push(i(g::MORE, tr("More options"), MORE, Act::Extras));
            v
        }
        Part::More(page) => {
            let Some(p) = st.extras.get(page as usize) else { return vec![] };
            let mut v = vec![if page == 0 { back(tr("More options")) } else { i(g::BACK, &p.title, "", to(Part::More(p.parent))) }, None];
            v.extend(p.rows.iter().enumerate().map(|(n, r)| {
                let r = r.as_ref()?;
                let key = if r.page.is_some() { MORE } else { "" };
                let act = r.page.map_or(Act::Extra(r.id), |p| to(Part::More(p)));
                Some(Item { glyph: mark(r.checked), label: r.name.clone(), act, bad: false, key, pic: r.icon.is_some().then(|| crate::icons::extra(page as usize, n)) })
            }));
            if p.rows.is_empty() {
                v.push(i(NONE, tr("Nothing found"), "", Act::None));
            }
            v
        }
        Part::View => {
            let size = |label, px, on| i(mark(on), label, "", Act::Desktop(Do::Icons(px)));
            vec![
                back(tr("View")),
                None,
                size(tr("Large icons"), 96, s.size > 64),
                size(tr("Medium icons"), 48, (33..=64).contains(&s.size)),
                size(tr("Small icons"), 32, s.size <= 32),
                None,
                i(mark(s.arranged), tr("Arrange icons by themselves"), "", Act::Desktop(Do::Arrange(!s.arranged))),
                i(mark(s.grid), tr("Align icons to a grid"), "", Act::Desktop(Do::Grid(!s.grid))),
                i(mark(s.shown), tr("Show desktop icons"), "", Act::Desktop(Do::Show)),
            ]
        }
        Part::Sort => {
            let mut v = vec![back(tr("Sort by")), None];
            v.extend(By::ALL.map(|b| {
                let name = match b {
                    By::Name => tr("Name"),
                    By::Size => tr("Size"),
                    By::Kind => tr("Type"),
                    By::Date => tr("Date"),
                };
                i(mark(s.by == Some(b)), name, "", Act::Desktop(Do::Sort(b)))
            }));
            v
        }
        Part::New => {
            let mut v = vec![back(tr("New")), None, i(g::FOLDER, tr("Folder"), "", Act::Desktop(Do::NewFolder(tr("New folder").into())))];
            v.extend(st.kinds.iter().map(|(end, name)| i(g::FILE, name, "", Act::Desktop(Do::NewFile(end.clone())))));
            v
        }
    }
}
fn things(v: &[Thing]) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, key, act| Some(Item { glyph, label: label.into(), act, bad: false, key, pic: None });
    let verb = |v| Act::Desktop(Do::Verb(v));
    let paths: Vec<_> = v.iter().map(|t| t.path.clone()).filter(|p| !p.is_empty()).collect();
    let file = paths.len() == v.len();
    let one = v.first().filter(|_| v.len() == 1);
    let ends = |t: &Thing, all: &[&str]| t.path.rsplit_once('.').is_some_and(|e| all.contains(&e.1.to_lowercase().as_str()));
    let mut m = vec![i(glyph::OPEN, tr("Open"), "Enter", verb(Verb::Open))];
    if let Some(t) = one {
        if t.bin {
            m.push(i(g::DELETE, tr("Empty Recycle Bin"), "", Act::Desktop(Do::EmptyBin)));
        }
        if ends(t, &["exe", "lnk", "bat", "cmd", "msi"]) && !t.folder {
            m.push(i(g::SHIELD, tr("Run as administrator"), "", verb(Verb::Admin)));
        } else if file && !t.folder && !ends(t, &["url"]) {
            m.push(i(glyph::OPEN_WITH, tr("Open with"), "", Act::Desktop(Do::OpenWith(t.path.clone()))));
        }
        if ends(t, &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "heic"]) {
            m.push(i(g::EDIT, tr("Edit in Paint"), "", Act::Desktop(Do::Paint(t.path.clone()))));
            m.push(i(g::BRUSH, tr("Set as wallpaper"), "", Act::Wallpaper(t.path.clone())));
        }
    }
    m.push(None);
    if file && v.iter().all(|t| t.delete) {
        m.push(i(glyph::MOVE, tr("Move to folder"), "", Act::Desktop(Do::MoveTo(paths.clone()))));
    }
    if file {
        m.push(i(g::COPY, tr("Copy the path"), "Ctrl+Shift+C", Act::Copy(paths.join("\r\n"))));
    }
    m.push(i(g::MORE, tr("More options"), MORE, Act::Extras));
    m.push(None);
    m.push(i(g::INFO, tr("Properties"), "Alt+Enter", verb(Verb::Properties)));
    m
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let keys = v.iter().flatten().filter(|i| !i.key.is_empty()).map(|i| sh.measure(&i.label, 13.0, 400, None).0 + 26.0 + if i.key == MORE { 0.0 } else { sh.measure(i.key, 11.0, 400, None).0 });
    let top = pictures(st, m);
    let w = w.chain(keys).fold((top.len() as f32 * 42.0 - 54.0).max(120.0), f32::max).min(320.0);
    let above = if top.is_empty() { 0.0 } else { PICTURES };
    (w.ceil() + 68.0, above + v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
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
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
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
