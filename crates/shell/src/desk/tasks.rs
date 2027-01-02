//! The Task Manager: five meters, and below them pages about what is running.
use super::meters;
use super::*;
use crate::jobs::{Link, Msg};
use smooth_compose::Align;
use smooth_core::i18n::percent;
use smooth_core::procs::{self, Kind as Sort, Proc, Shown};
use smooth_platform::program::{self, About, Change, Who};
use smooth_platform::services::{self, Service, State as Run};
use smooth_platform::sessions::{self, Session};
use smooth_platform::usage::{self, Used};
use smooth_platform::{self as os, util, wins};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const ROW: f32 = 38.0;
const THIN: f32 = 32.0;
const HEAD: f32 = 34.0;
const TABS: f32 = 44.0;
const HEADS: f32 = 30.0;
const GAP: f32 = 10.0;

/// One of the pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Leaf {
    #[default]
    Processes,
    History,
    Startup,
    Users,
    Details,
    Services,
    /// How the Task Manager itself behaves.
    Setup,
}
impl Leaf {
    pub const ALL: [Leaf; 6] = [Leaf::Processes, Leaf::History, Leaf::Startup, Leaf::Users, Leaf::Details, Leaf::Services];
    pub fn name(self) -> &'static str {
        match self {
            Leaf::Processes => tr("Processes"),
            Leaf::History => tr("App history"),
            Leaf::Startup => tr("Startup apps"),
            Leaf::Users => tr("Users"),
            Leaf::Details => tr("Details"),
            Leaf::Services => tr("Services"),
            Leaf::Setup => tr("Settings"),
        }
    }
    /// The column it is sorted by before anybody has chosen, and whether the most comes first.
    fn first(self) -> (usize, bool) {
        match self {
            Leaf::Processes | Leaf::History => (1, true),
            _ => (0, false),
        }
    }
}
pub fn order(d: &Desk, l: Leaf) -> (usize, bool) {
    d.order.get(&l).copied().unwrap_or(l.first())
}
/// Pressed once more it turns round. Numbers begin with the most, words with A.
pub fn reorder(d: &mut Desk, n: usize) {
    let l = d.leaf;
    let (was, down) = order(d, l);
    let numbers = match l {
        Leaf::Details => matches!(n, 4 | 5),
        Leaf::Processes | Leaf::Users | Leaf::History => n > 0,
        _ => false,
    };
    d.order.insert(l, (n, if n == was { !down } else { numbers }));
}
struct Col {
    name: &'static str,
    w: f32,
    left: bool,
}
/// The columns behind the name.
fn columns(l: Leaf, w: f32) -> Vec<Col> {
    let col = |name, w, left| Col { name, w, left };
    let wide = |least: f32, from: f32| ((w - from) * 0.5).max(least);
    match l {
        Leaf::Processes | Leaf::Users => {
            vec![col("CPU", 58.0, false), col(tr("Memory"), 84.0, false), col(tr("Disk"), 88.0, false), col(tr("Network"), 88.0, false), col("GPU", 58.0, false)]
        }
        Leaf::History => vec![col(tr("Received"), 104.0, false), col(tr("Sent"), 104.0, false), col(tr("Metered"), 104.0, false)],
        Leaf::Startup => vec![col(tr("Publisher"), wide(170.0, 340.0), true), col(tr("On"), 58.0, false)],
        Leaf::Details => {
            let mut v =
                vec![col("PID", 62.0, true), col(tr("Status"), 104.0, true), col(tr("User"), 108.0, true), col("CPU", 52.0, false), col(tr("Memory"), 82.0, false), col(tr("Type"), 58.0, false)];
            if w > 780.0 {
                v.push(col(tr("Description"), (w - 780.0).clamp(120.0, 420.0), true));
            }
            v
        }
        Leaf::Services => {
            let mut v = vec![col("PID", 62.0, true), col(tr("Description"), wide(170.0, 390.0) * 1.3, true), col(tr("Status"), 110.0, true)];
            if w > 760.0 {
                v.push(col(tr("Group"), 150.0, true));
            }
            v
        }
        Leaf::Setup => vec![],
    }
}

/// One line of what is below the meters.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Panel(f32),
    Tabs,
    Heads,
    Head(Sort, usize),
    Group(usize),
    Proc(usize, usize),
    /// The same on the page with all of them.
    Detail(usize, usize),
    Service(usize),
    Used(usize),
    Starter(usize),
    Session(usize),
    Theirs(usize, usize),
    Note(String),
    Setup,
    Foot,
}
/// The key of a single process of a program.
pub fn key_of(g: &Group, p: &Proc) -> String {
    format!("{}#{}", g.key, p.pid)
}
pub fn name(st: &State, g: &Group) -> String {
    if let Some(a) = st.app(&g.app).filter(|_| !g.app.is_empty()) {
        return a.name.clone();
    }
    if let Some(n) = st.names.get(&g.exe) {
        return n.clone();
    }
    let image = g.procs.first().map_or(g.key.as_str(), |p| p.image.as_str());
    image.strip_suffix(".exe").unwrap_or(image).to_string()
}

fn hits(st: &State, query: &Option<String>, texts: &[&str]) -> bool {
    let _ = st;
    query.as_ref().is_none_or(|q| texts.iter().any(|t| flat(t).contains(q)))
}
fn turned(down: bool, o: std::cmp::Ordering) -> std::cmp::Ordering {
    if down {
        o.reverse()
    } else {
        o
    }
}
pub fn status(p: &Proc) -> &'static str {
    match p {
        _ if p.asleep => tr("Suspended"),
        _ if p.hung => tr("Not responding"),
        _ => tr("Running"),
    }
}
fn run_name(s: Run) -> &'static str {
    match s {
        Run::Running => tr("Running"),
        Run::Busy => tr("Pending"),
        Run::Paused => tr("Paused"),
        Run::Stopped => tr("Stopped"),
    }
}
/// The name of an app that has used the network, and what draws its picture.
fn used_name(st: &State, u: &Used) -> (String, IconRef) {
    if u.app.contains('\\') {
        return (st.names.get(&u.app).cloned().unwrap_or_else(|| util::file_stem(&u.app)), IconRef::App(u.app.clone()));
    }
    match st.apps.iter().find(|a| a.id.split('!').next() == Some(&u.app)) {
        Some(a) => (a.name.clone(), IconRef::App(a.id.clone())),
        None if u.app.is_empty() || u.app.eq_ignore_ascii_case("system") => (tr("System").into(), IconRef::Glyph(g::SETTINGS)),
        None => (u.app.split('_').next().unwrap_or(&u.app).into(), IconRef::Glyph(g::WINDOW)),
    }
}
pub fn starter_name(st: &State, s: &win_prefs::Starter) -> (String, IconRef) {
    if let Some((family, task)) = s.package() {
        // One package can have several apps. The name of the task tells which of them it is.
        let all: Vec<_> = st.apps.iter().filter(|a| a.id.split('!').next() == Some(family)).collect();
        let small = task.to_lowercase();
        if let Some(a) = all.iter().find(|a| small.contains(&a.name.to_lowercase().replace(' ', ""))).or(all.first()) {
            let name = if all.len() > 1 && !small.contains(&a.name.to_lowercase().replace(' ', "")) { format!("{} ({task})", a.name) } else { a.name.clone() };
            return (name, IconRef::App(a.id.clone()));
        }
    }
    (st.names.get(&s.exe).unwrap_or(&s.name).clone(), if s.exe.is_empty() { IconRef::Glyph(g::WINDOW) } else { IconRef::App(s.exe.clone()) })
}

/// What the page shows now, from top to bottom.
fn list(st: &State) -> Vec<Line> {
    let d = &st.desk;
    let query = wanted(st);
    let (by, down) = order(d, d.leaf);
    let mut out = vec![];
    match d.leaf {
        Leaf::Processes => {
            let hit = |g: &Group| {
                query.as_ref().is_none_or(|q| {
                    flat(&name(st, g)).contains(q)
                        || g.procs
                            .iter()
                            .any(|p| p.pid.to_string() == *q || flat(p.image.strip_suffix(".exe").unwrap_or(&p.image)).contains(q) || d.titles.get(&p.pid).is_some_and(|t| flat(t).contains(q)))
                })
            };
            for kind in [Sort::App, Sort::Behind, Sort::Windows] {
                let all: Vec<usize> = d.groups.iter().enumerate().filter(|(_, g)| g.kind == kind && hit(g)).map(|g| g.0).collect();
                if all.is_empty() {
                    continue;
                }
                if kind != Sort::App {
                    out.push(Line::Head(kind, all.len()));
                }
                for i in all {
                    out.push(Line::Group(i));
                    if d.open.contains(&d.groups[i].key) {
                        out.extend((0..d.groups[i].procs.len()).map(|n| Line::Proc(i, n)));
                    }
                }
            }
        }
        Leaf::Details => {
            let hit = |p: &Proc| {
                let user = d.owners.get(&p.pid).map_or("", |u| u);
                hits(st, &query, &[&p.image, user, st.names.get(&p.exe).map_or("", |n| n)]) || query.as_ref().is_some_and(|q| p.pid.to_string() == *q)
            };
            out.extend(d.flat.iter().filter(|(g, n)| d.groups.get(*g).and_then(|g| g.procs.get(*n)).is_some_and(hit)).map(|(g, n)| Line::Detail(*g, *n)));
        }
        Leaf::Services => {
            let mut v: Vec<(usize, &Service)> =
                d.services.iter().enumerate().filter(|(_, s)| hits(st, &query, &[&s.name, &s.title, &s.group]) || query.as_ref().is_some_and(|q| s.pid.to_string() == *q)).collect();
            v.sort_by(|(_, a), (_, b)| {
                let o = match by {
                    1 => a.pid.cmp(&b.pid),
                    2 => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                    3 => a.state.cmp(&b.state),
                    4 => a.group.cmp(&b.group),
                    _ => std::cmp::Ordering::Equal,
                };
                turned(down, o.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())))
            });
            out.extend(v.into_iter().map(|s| Line::Service(s.0)));
        }
        Leaf::History => match &d.used {
            None => out.push(Line::Note(tr("Looking…").into())),
            Some(all) => {
                let title = tr("Network use in the last {} days").replace("{}", &usage::DAYS.to_string());
                out.push(Line::Note(if d.counting { format!("{title}  ·  {}", tr("Looking…")) } else { title }));
                let mut v: Vec<(usize, String, &Used)> = all.iter().enumerate().map(|(n, u)| (n, used_name(st, u).0, u)).filter(|u| hits(st, &query, &[&u.1])).collect();
                v.sort_by(|a, b| {
                    turned(
                        down,
                        match by {
                            1 => a.2.down.cmp(&b.2.down),
                            2 => a.2.up.cmp(&b.2.up),
                            3 => a.2.metered.cmp(&b.2.metered),
                            _ => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
                        },
                    )
                });
                out.extend(v.into_iter().map(|u| Line::Used(u.0)));
            }
        },
        Leaf::Startup => {
            if let Some(ms) = d.machine.post {
                out.push(Line::Note(tr("Last BIOS time: {} seconds").replace("{}", &format!("{:.1}", ms as f32 / 1000.0))));
            }
            let maker = |s: &win_prefs::Starter| d.makers.get(&s.exe).cloned().unwrap_or_default();
            let mut v: Vec<(usize, String, &win_prefs::Starter)> = d.facts.starters.iter().enumerate().map(|(n, s)| (n, starter_name(st, s).0, s)).filter(|s| hits(st, &query, &[&s.1])).collect();
            v.sort_by(|a, b| {
                let o = match by {
                    1 => maker(a.2).to_lowercase().cmp(&maker(b.2).to_lowercase()),
                    2 => b.2.on.cmp(&a.2.on),
                    _ => std::cmp::Ordering::Equal,
                };
                turned(down, o.then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())))
            });
            out.extend(v.into_iter().map(|s| Line::Starter(s.0)));
        }
        Leaf::Users => {
            for (n, s) in d.sessions.iter().enumerate() {
                out.push(Line::Session(n));
                if d.open.contains(&format!("session:{}", s.id)) {
                    let mut v: Vec<usize> = (0..d.groups.len()).filter(|i| d.groups[*i].procs.iter().any(|p| p.session == s.id) && hits(st, &query, &[&name(st, &d.groups[*i])])).collect();
                    v.sort_by(|a, b| {
                        let (x, y) = (sums(&d.groups[*a], s.id), sums(&d.groups[*b], s.id));
                        let o = if by == 0 { name(st, &d.groups[*a]).to_lowercase().cmp(&name(st, &d.groups[*b]).to_lowercase()) } else { x[by - 1].total_cmp(&y[by - 1]) };
                        turned(down, o)
                    });
                    out.extend(v.into_iter().map(|i| Line::Theirs(n, i)));
                }
            }
        }
        Leaf::Setup => out.push(Line::Setup),
    }
    if d.leaf == Leaf::Processes && !out.is_empty() {
        out.push(Line::Foot);
    }
    out
}
/// Processor, memory, disk, network and graphics of what one user has of a program.
fn sums(g: &Group, session: u32) -> [f64; 5] {
    let mut v = [0.0; 5];
    for p in g.procs.iter().filter(|p| p.session == session) {
        for (a, b) in v.iter_mut().zip([p.cpu as f64, p.memory as f64, p.disk, p.net, p.gpu as f64]) {
            *a += b;
        }
    }
    v
}
fn high(l: &Line) -> f32 {
    match l {
        Line::Panel(h) => h + GAP,
        Line::Tabs => TABS,
        Line::Heads => HEADS,
        Line::Head(..) | Line::Note(_) => HEAD,
        Line::Group(_) | Line::Used(_) | Line::Starter(_) | Line::Session(_) => ROW,
        Line::Proc(..) | Line::Detail(..) | Line::Service(_) | Line::Theirs(..) => THIN,
        Line::Setup => setup(None, 0.0, 0.0).max(1.0),
        Line::Foot => 52.0,
    }
}
/// With a big meter open, everything below the five moves as one.
pub fn lines(ui_high: f32, st: &State) -> Vec<Line> {
    let mut v = list(st);
    if st.desk.big.is_some() {
        let mut top = vec![Line::Panel(ui_high), Line::Tabs];
        if st.desk.leaf != Leaf::Setup {
            top.push(Line::Heads);
        }
        v.splice(0..0, top);
    }
    v
}
fn key(st: &State, l: &Line) -> Option<String> {
    let d = &st.desk;
    Some(match l {
        Line::Group(i) => d.groups[*i].key.clone(),
        Line::Proc(i, n) | Line::Detail(i, n) => key_of(&d.groups[*i], &d.groups[*i].procs[*n]),
        Line::Theirs(s, i) => {
            let session = d.sessions[*s].id;
            key_of(&d.groups[*i], d.groups[*i].procs.iter().find(|p| p.session == session)?)
        }
        Line::Service(i) => format!("service:{}", d.services[*i].name),
        Line::Used(i) => format!("used:{}", d.used.as_ref()?[*i].app),
        Line::Starter(i) => format!("start:{}", d.facts.starters[*i].key()),
        Line::Session(i) => format!("session:{}", d.sessions[*i].id),
        _ => return None,
    })
}
/// The keys that can be chosen, and where they are in the list. `top`: how high the big meter is.
#[cfg(test)]
fn places(st: &State, w: f32, top: f32) -> Vec<(String, Rect)> {
    let mut y = 0.0;
    let mut out = vec![];
    for l in lines(top, st) {
        let r = rect(0.0, y, w, high(&l));
        y += r.h;
        if let Some(k) = key(st, &l) {
            out.push((k, r));
        }
    }
    out
}
/// The program a key belongs to, and the process if it is only one.
pub fn find<'a>(st: &'a State, key: &str) -> Option<(&'a Group, Option<&'a Proc>)> {
    let (program, pid) = key.rsplit_once('#').and_then(|(k, p)| Some((k, p.parse::<u32>().ok()?))).map_or((key, None), |(k, p)| (k, Some(p)));
    let g = st.desk.groups.iter().find(|g| g.key == program)?;
    match pid {
        Some(pid) => Some((g, Some(g.procs.iter().find(|p| p.pid == pid)?))),
        None => Some((g, None)),
    }
}
pub fn rate(v: f64) -> String {
    if v < 1024.0 {
        "0".into()
    } else {
        format!("{}{}", bytes(v as u64), tr("/s"))
    }
}
pub fn whole(v: f32) -> String {
    percent((v * 100.0).round() as u32)
}

pub fn draw(ui: &mut Ui) {
    let (c, st) = (ui.c, ui.st);
    let area = ui.p.area();
    let d = &st.desk;
    let new = tr("Run…");
    let r = rect(12.0, 10.0, ui.p.measure(new, 13.0, 400).ceil() + 40.0, 32.0);
    if !d.find || r.right() + 40.0 < area.w * 0.3 {
        ui.p.icon(g::ADD, rect(r.x + 8.0, r.y, 16.0, r.h), 13.0, c.dim);
        ui.text(new, rect(r.x + 30.0, r.y, r.w - 30.0, r.h), 13.0, 400, c.text);
        ui.spot(r, new, 9.0, Act::Desk(Do::NewTask));
        let on = d.leaf == Leaf::Setup;
        let s = rect(r.right() + 2.0, r.y, 32.0, 32.0);
        ui.p.icon(g::SETTINGS, s, 14.0, if on { c.accent } else { c.dim });
        ui.spot(s, tr("Settings"), 9.0, Act::Desk(Do::Leaf(if on { Leaf::Processes } else { Leaf::Setup }))).role = Role::Toggle(on);
    }
    let row = rect(MARGIN, TOP + 4.0, area.w - 2.0 * MARGIN, meters::METERS);
    meters::draw(ui, row);
    let mut a = rect(MARGIN, row.bottom() + GAP, area.w - 2.0 * MARGIN, area.h - row.bottom() - GAP - MARGIN + 3.0);
    if d.groups.is_empty() {
        return;
    }
    toast(ui, &mut a);
    tools::draw(ui, &mut a);
    if d.big.is_none() {
        tabs(ui, a.cut_top(TABS));
        if d.leaf != Leaf::Setup {
            heads(ui, a.cut_top(HEADS));
        }
    }
    let all = lines(meters::high(ui, a.w), st);
    if all.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), "");
    } else {
        ui.out.body = Some((a, all.iter().map(high).sum()));
    }
}
fn tabs(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let r = rect(r.x, r.y, r.w, TABS - 8.0);
    ui.p.fill(r, 14.0, c.card);
    let inner = r.inset(4.0, 4.0);
    // Each as its word needs, and the rest shared.
    let words: Vec<f32> = Leaf::ALL.iter().map(|l| ui.p.measure(l.name(), 12.5, 600).ceil() + 8.0).collect();
    let spare = (inner.w - words.iter().sum::<f32>()) / words.len() as f32;
    let mut x = inner.x;
    for (l, w) in Leaf::ALL.into_iter().zip(words) {
        let cell = rect(x, inner.y, (w + spare).max(1.0), inner.h);
        x += cell.w;
        let on = ui.st.desk.leaf == l;
        if on {
            ui.p.fill(cell, 11.0, c.accent);
        }
        ui.center(l.name(), cell.inset(3.0, 0.0), 12.5, 600, if on { c.on_accent } else { c.text });
        ui.spot(cell, l.name(), 11.0, Act::Desk(Do::Leaf(l))).role = Role::Radio(on);
    }
}
/// The places of the columns in a row, the name first.
fn cells(l: Leaf, r: Rect) -> Vec<Rect> {
    let mut q = r.inset(13.0, 0.0);
    let mut out: Vec<Rect> = columns(l, r.w)
        .iter()
        .rev()
        .map(|c| {
            let x = q.cut_right(c.w);
            if c.left {
                rect(x.x + 10.0, x.y, x.w - 10.0, x.h)
            } else {
                x
            }
        })
        .collect();
    q.cut_right(8.0);
    out.push(q);
    out.reverse();
    out
}
fn heads(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let l = ui.st.desk.leaf;
    let (by, down) = order(&ui.st.desk, l);
    let cols = columns(l, r.w);
    for (n, x) in cells(l, r).into_iter().enumerate() {
        let (name, left) = if n == 0 { (tr("Name"), true) } else { (cols[n - 1].name, cols[n - 1].left) };
        let on = n == by;
        let col = if on { c.text } else { c.dim };
        let w = ui.p.measure(name, 12.0, 600).ceil();
        let at = if left { x.x } else { (x.right() - w).max(x.x) };
        ui.p.text(name, x, Ui::style(12.0, if on { 600 } else { 400 }, col, if left { Align::Left } else { Align::Right }));
        if on {
            let gl = if down { g::DOWN } else { g::UP };
            ui.p.icon(gl, if left { rect(at + w + 4.0, x.y, 9.0, x.h) } else { rect(at - 12.0, x.y, 9.0, x.h) }, 7.5, c.dim);
        }
        let s = ui.spot(rect(x.x - 6.0, x.y + 1.0, x.w.min(if n == 0 { w + 30.0 } else { x.w }) + 9.0, x.h - 2.0), name, 8.0, Act::Desk(Do::Order(n)));
        s.role = Role::Radio(on);
    }
}

pub fn body(ui: &mut Ui) {
    let (c, st) = (ui.c, ui.st);
    let d = &st.desk;
    let mut a = ui.p.area();
    let top = meters::high(ui, a.w);
    for l in lines(top, st) {
        let r = a.cut_top(high(&l));
        match &l {
            Line::Panel(h) => meters::panel(ui, rect(r.x, r.y, r.w, *h)),
            Line::Tabs => tabs(ui, r),
            Line::Heads => heads(ui, r),
            Line::Head(k, n) => {
                let r = rect(r.x + 13.0, r.y + 8.0, r.w - 26.0, r.h - 8.0);
                let t = if *k == Sort::Behind { tr("In the background") } else { "Windows" };
                let w = ui.p.measure(t, 12.5, 600).ceil() + 1.0;
                ui.text(t, r, 12.5, 600, c.dim);
                ui.text(&n.to_string(), rect(r.x + w + 8.0, r.y, 60.0, r.h), 12.5, 400, c.faint);
            }
            Line::Note(t) => ui.text(t, r.inset(13.0, 0.0), 12.0, 400, c.dim),
            Line::Foot => {
                let r = r.inset(0.0, 7.0);
                let t = tr("Open the Windows Task Manager");
                let w = ui.p.measure(t, 13.0, 400).ceil() + 46.0;
                let r = r.center(w, 34.0);
                ui.p.icon(g::WINDOW, rect(r.x + 10.0, r.y, 16.0, r.h), 13.0, c.dim);
                ui.text(t, rect(r.x + 34.0, r.y, w - 34.0, r.h), 13.0, 400, c.dim);
                ui.spot(r, t, 11.0, Act::Desk(Do::Program("taskmgr.exe")));
            }
            Line::Setup => {
                setup(Some(ui), r.w, r.y);
            }
            _ => row(ui, r, &l),
        }
    }
    let _ = d;
}

fn row(ui: &mut Ui, r: Rect, l: &Line) {
    let (c, st) = (ui.c, ui.st);
    let d = &st.desk;
    let Some(key) = key(st, l) else { return };
    let on = d.on.as_ref() == Some(&key);
    let leaf = d.leaf;
    let cells = cells(leaf, r);
    let five = |v: [f64; 5]| vec![whole(v[0] as f32), bytes(v[1] as u64), rate(v[2]), meters::bits(v[3]), whole(v[4].min(1.0) as f32)];
    let icon_of = |g: &Group| {
        let app = if !g.app.is_empty() && st.app(&g.app).is_some() { g.app.clone() } else { g.exe.clone() };
        if app.is_empty() {
            IconRef::Glyph(g::SETTINGS)
        } else {
            IconRef::App(app)
        }
    };
    let (mut title, mut icon, mut values, mut fold, mut mark) = (String::new(), None, vec![], None, None);
    let mut shift = 0.0;
    match l {
        Line::Group(i) => {
            let g = &d.groups[*i];
            (title, icon) = (name(st, g), Some(icon_of(g)));
            values = five([g.cpu as f64, g.memory as f64, g.disk, g.net, g.gpu as f64]);
            fold = (g.procs.len() > 1).then(|| (g.procs.len(), g.key.clone()));
            mark = g.procs.iter().find(|p| p.hung).or_else(|| g.procs.iter().all(|p| p.asleep).then(|| &g.procs[0])).map(status);
            if mark.is_none() && g.procs.iter().any(|p| p.eco) {
                mark = Some("");
            }
        }
        Line::Proc(i, n) => {
            let p = &d.groups[*i].procs[*n];
            (title, shift) = (d.titles.get(&p.pid).cloned().unwrap_or_else(|| p.image.clone()), 36.0);
            values = five([p.cpu as f64, p.memory as f64, p.disk, p.net, p.gpu as f64]);
            mark = (p.hung || p.asleep).then(|| status(p)).or(p.eco.then_some(""));
        }
        Line::Detail(i, n) => {
            let p = &d.groups[*i].procs[*n];
            (title, icon) = (p.image.clone(), Some(icon_of(&d.groups[*i])));
            values = vec![
                p.pid.to_string(),
                status(p).into(),
                d.owners.get(&p.pid).cloned().unwrap_or_default(),
                whole(p.cpu),
                bytes(p.memory),
                p.built.into(),
                st.names.get(&p.exe).cloned().unwrap_or_default(),
            ];
            mark = p.eco.then_some("");
        }
        Line::Theirs(s, i) => {
            let g = &d.groups[*i];
            (title, icon, shift) = (name(st, g), Some(icon_of(g)), 24.0);
            values = five(sums(g, d.sessions[*s].id));
        }
        Line::Session(i) => {
            let s = &d.sessions[*i];
            let sum = d.groups.iter().map(|g| sums(g, s.id)).fold([0.0; 5], |mut a, b| {
                a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                a
            });
            let n = d.groups.iter().filter(|g| g.procs.iter().any(|p| p.session == s.id)).count();
            (title, icon, values, fold) = (s.user.clone(), Some(IconRef::Glyph(g::PERSON)), five(sum), Some((n, key.clone())));
            mark = (!s.active).then(|| tr("Disconnected"));
        }
        Line::Service(i) => {
            let s = &d.services[*i];
            title = s.name.clone();
            values = vec![if s.pid > 0 { s.pid.to_string() } else { String::new() }, s.title.clone(), run_name(s.state).into(), s.group.clone()];
        }
        Line::Used(i) => {
            let Some(u) = d.used.as_ref().and_then(|u| u.get(*i)) else { return };
            let (n, i) = used_name(st, u);
            (title, icon, values) = (n, Some(i), vec![bytes(u.down), bytes(u.up), if u.metered > 0 { bytes(u.metered) } else { "0".into() }]);
        }
        Line::Starter(i) => {
            let s = &d.facts.starters[*i];
            let (n, pic) = starter_name(st, s);
            (title, icon, values) = (n, Some(pic), vec![d.makers.get(&s.exe).cloned().unwrap_or_default(), String::new()]);
        }
        _ => {}
    }
    if on {
        ui.p.fill(r, 11.0, c.raised);
    }
    let s = ui.spot(r, &title, 11.0, Act::Desk(Do::Pick(key.clone())));
    (s.role, s.detail) = (Role::Radio(on), values.iter().filter(|v| !v.is_empty()).cloned().collect::<Vec<_>>().join(", "));
    // Out of sight only the places count.
    if !ui.p.sees(r) {
        return;
    }
    let by = order(d, leaf).0;
    for (n, ((v, x), col)) in values.iter().zip(&cells[1..]).zip(columns(leaf, r.w)).enumerate() {
        // Words are as they are; of the numbers the one that counts stands out.
        let strong = n + 1 == by && !col.left;
        let look = Ui::style(if col.left { 12.5 } else { 13.0 }, if strong { 600 } else { 400 }, if strong { c.text } else { c.dim }, if col.left { Align::Left } else { Align::Right });
        ui.p.text(v, *x, look);
    }
    if let Line::Starter(i) = l {
        let (s, x) = (&d.facts.starters[*i], cells[2]);
        ui.toggle(rect(x.right() - 46.0, x.y + 5.0, 46.0, x.h - 10.0), 2.0, 11.0, s.on, &title, Act::Desk(Do::Start(*i, !s.on)));
    }
    let mut left = cells[0];
    left.cut_left(shift);
    if let Some(i) = icon {
        let size = if r.h > 34.0 { 24.0 } else { 18.0 };
        let at = left.cut_left(size).center(size, size);
        match i {
            IconRef::Glyph(gl) => ui.p.icon(gl, at, size * 0.68, c.dim),
            i => ui.picture(&i, at),
        }
        left.cut_left(if size > 20.0 { 12.0 } else { 9.0 });
    }
    if let Line::Proc(i, n) = l {
        let id = d.groups[*i].procs[*n].pid.to_string();
        let w = ui.p.measure(&id, 12.0, 400).ceil() + 12.0;
        ui.text(&id, left.cut_left(w.max(48.0)), 12.0, 400, c.faint);
    }
    let note = mark.filter(|m| !m.is_empty());
    let marked = match (mark, note) {
        (_, Some(m)) => ui.p.measure(m, 12.0, 400).ceil() + 10.0,
        (Some(_), None) => 22.0,
        _ => 0.0,
    };
    let more = fold.as_ref().map_or(0.0, |f| ui.p.measure(&f.0.to_string(), 12.0, 400).ceil() + 30.0);
    let (size, weight) = if r.h > 34.0 { (13.0, 600) } else { (12.5, if shift > 0.0 { 400 } else { 600 }) };
    let w = (ui.p.measure(&title, size, weight).ceil() + 1.0).min((left.w - marked - more).max(20.0));
    ui.text(&title, rect(left.x, left.y, w, left.h), size, weight, c.text);
    let mut x = left.x + w;
    if let Some((n, key)) = fold {
        let open = d.open.contains(&key);
        let n = n.to_string();
        let b = rect(x + 6.0, left.cy() - 12.0, more - 6.0, 24.0);
        ui.text(&n, rect(b.x + 5.0, b.y, b.w - 15.0, b.h), 12.0, 400, c.faint);
        ui.p.icon(if open { g::UP } else { g::DOWN }, rect(b.right() - 14.0, b.y, 10.0, b.h), 8.0, c.faint);
        let s = ui.spot(b, &title, 8.0, Act::Desk(Do::Unfold(key)));
        (s.role, s.detail) = (Role::Toggle(open), n);
        x += more;
    }
    match (mark, note) {
        (_, Some(m)) => ui.text(m, rect(x + 9.0, left.y, marked, left.h), 12.0, 400, c.dim),
        (Some(_), None) => ui.p.icon('\u{E8BE}', rect(x + 7.0, left.y, 14.0, left.h), 12.0, meters::green(&c)),
        _ => {}
    }
}

/// How often it looks, in milliseconds; 0 for never.
pub const PACES: [u32; 4] = [500, 1000, 4000, 0];
/// The page about the Task Manager itself. Without a place to draw it only says how high it is.
fn setup(ui: Option<&mut Ui>, w: f32, y: f32) -> f32 {
    const LINE: f32 = 46.0;
    let Some(ui) = ui else { return LINE * 3.0 + 8.0 };
    let c = ui.c;
    let m = ui.st.desk.manager.clone();
    let mut a = rect(13.0, y + 4.0, w - 26.0, LINE * 3.0);
    let row = |ui: &mut Ui, r: Rect, gl: char, name: &str| {
        ui.p.icon(gl, rect(r.x, r.y, 20.0, r.h), 16.0, c.text);
        ui.text(name, rect(r.x + 31.0, r.y, r.w * 0.45, r.h), 13.5, 600, c.text);
    };
    let r = a.cut_top(LINE);
    row(ui, r, g::PIN, tr("Always on top"));
    ui.toggle(r.inset(-10.0, 2.0), 10.0, 11.0, m.on_top, tr("Always on top"), Act::Desk(Do::OnTop(!m.on_top)));
    // The choices may have what the name leaves.
    let pick = |ui: &mut Ui, r: Rect, name: &str, items: Vec<(String, bool, Act)>| {
        let words: f32 = items.iter().map(|i| ui.p.measure(&i.0, 12.5, 600).ceil() + 26.0).sum();
        let w = words.min((r.w - ui.p.measure(name, 13.5, 600).ceil() - 55.0).max(r.w * 0.5));
        ui.segments(rect(r.right() - w, r.cy() - 17.0, w, 34.0), &items);
    };
    let r = a.cut_top(LINE);
    row(ui, r, g::SPEED, tr("Update speed"));
    let names = [tr("High"), tr("Normal"), tr("Low"), tr("Paused")];
    pick(ui, r, tr("Update speed"), PACES.iter().zip(names).map(|(p, n)| (n.to_string(), m.pace == *p, Act::Desk(Do::Pace(*p)))).collect());
    let r = a.cut_top(LINE);
    row(ui, r, g::HOME, tr("Opens with"));
    pick(ui, r, tr("Opens with"), Leaf::ALL.iter().enumerate().map(|(n, l)| (l.name().to_string(), m.first == n, Act::Desk(Do::First(n)))).collect());
    0.0
}

pub enum Ask {
    /// Nobody can see it.
    Rest(bool),
    /// Look now, whatever the pace.
    Now,
    Pace(u32),
    /// Which page is open; some need more than others.
    Leaf(Leaf),
    /// Everything about one process.
    About(Option<u32>),
    /// A name to tell, what to change, and how.
    Change(String, Who, Change),
}
/// What programs call themselves.
fn named(all: Vec<String>) -> Vec<(String, String)> {
    all.into_iter().map(|exe| (wins::describe(&exe), exe)).map(|(name, exe)| (exe, name)).collect()
}
/// When to measure next. All is counted from one measurement to the next, and over a few milliseconds the numbers are wild.
struct Beat {
    /// Milliseconds, 0 for never.
    pace: u32,
    rest: bool,
    last: Instant,
    due: Option<Instant>,
}
impl Beat {
    const LEAST: Duration = Duration::from_millis(300);
    fn new(pace: u32, now: Instant) -> Beat {
        Beat { pace, rest: false, last: now, due: Some(now) }
    }
    /// How long to wait, if it is known.
    fn wait(&self, now: Instant) -> Option<Duration> {
        self.due.filter(|_| !self.rest).map(|d| d.saturating_duration_since(now))
    }
    /// `first`: there is nothing to compare with yet, and somebody is waiting.
    fn measured(&mut self, now: Instant, first: bool) {
        self.last = now;
        self.due = if first { Some(now + Duration::from_millis(120)) } else { self.next() };
    }
    fn next(&self) -> Option<Instant> {
        (self.pace > 0).then(|| self.last + Duration::from_millis(self.pace as u64))
    }
    fn soon(&mut self) {
        let soon = self.last + Self::LEAST;
        self.due = Some(self.due.map_or(soon, |d| d.min(soon)));
    }
    fn set_pace(&mut self, pace: u32) {
        self.pace = pace;
        self.due = self.next();
    }
    fn set_rest(&mut self, rest: bool) {
        if self.rest && !rest {
            self.soon();
        }
        self.rest = rest;
    }
}
/// Measures every second and tells.
pub fn start(link: &Link, pace: u32, leaf: Leaf) -> Sender<Ask> {
    let (tx, rx) = channel();
    let link = link.clone();
    util::thread("tasks", move || {
        let windows = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
        let (mut sampler, lister) = (os::tasks::Sampler::default(), wins::Lister::default());
        let mut known: HashSet<String> = HashSet::new();
        let (mut turn, mut beat, mut leaf, mut who) = (0u32, Beat::new(pace, Instant::now()), leaf, None);
        // Something else is to be seen than before.
        let mut turned = false;
        let mut groups_of: HashMap<String, String> = HashMap::new();
        let mut asked = false;
        loop {
            let due = beat.wait(Instant::now()).is_some_and(|d| d.is_zero());
            if due {
                beat.measured(Instant::now(), turn == 0);
                let (load, mut procs) = sampler.read();
                let mut shown: HashMap<u32, Shown> = HashMap::new();
                for (w, _) in lister.list(true) {
                    if let Some(p) = procs.iter_mut().find(|p| p.pid == w.pid) {
                        p.hung |= wins::hung(w.hwnd);
                    }
                    shown.entry(w.pid).or_insert(Shown { title: w.title, app: w.aumid });
                }
                let groups = procs::group(&procs, &shown, &windows);
                // Before there is a second reading nobody has done anything.
                if turn > 0 {
                    link.send(Msg::Desk(News::Load(Box::new(load), groups.clone(), shown.into_iter().map(|s| (s.0, s.1.title)).collect())));
                }
                // The addresses of the network may change.
                if turn == 1 || turn % 30 == 0 && turn > 0 {
                    // On some PCs that takes a while, and no page has to wait for it.
                    let link = link.clone();
                    util::thread("machine", move || link.send(Msg::Desk(News::Machine(Box::new(os::machine::machine())))));
                }
                let new: Vec<String> = groups.iter().filter(|g| !g.exe.is_empty() && known.insert(g.exe.clone())).map(|g| g.exe.clone()).collect();
                if !new.is_empty() {
                    // Every program has to be opened for that, a hundred of them at first.
                    let link = link.clone();
                    util::thread("names", move || link.send(Msg::Desk(News::Names(named(new)))));
                }
                turn += 1;
            }
            if (due || std::mem::take(&mut turned)) && !beat.rest && turn > 1 {
                if matches!(leaf, Leaf::Details | Leaf::Users) {
                    link.send(Msg::Desk(News::Owners(program::owners(), sessions::all())));
                }
                if leaf == Leaf::Services {
                    let mut v = services::all();
                    if groups_of.is_empty() {
                        link.send(Msg::Desk(News::Services(v.clone())));
                        groups_of = v.iter().map(|s| s.name.clone()).zip(services::groups(&v)).collect();
                    }
                    v.iter_mut().for_each(|s| s.group = groups_of.get(&s.name).cloned().unwrap_or_default());
                    link.send(Msg::Desk(News::Services(v)));
                }
                if let Some(pid) = who {
                    link.send(Msg::Desk(News::About(Box::new(program::about(pid)))));
                }
            }
            if leaf == Leaf::History && !asked {
                asked = true;
                let link = link.clone();
                // It takes some seconds, or a minute where many networks are known. Until then there is what it was last time.
                util::thread("usage", move || {
                    let file = util::data_dir().join("used.json");
                    let kept: Vec<(String, u64, u64, u64)> = smooth_core::store::load(&file);
                    let last: Vec<Used> = kept.into_iter().map(|(app, down, up, metered)| Used { app, down, up, metered }).collect();
                    let mut named_already: HashSet<String> = HashSet::new();
                    let mut show = |v: &[Used], all: bool| {
                        let new = v.iter().filter(|u| u.app.contains('\\') && named_already.insert(u.app.clone())).map(|u| u.app.clone()).collect();
                        link.send(Msg::Desk(News::Used(v.to_vec(), all)));
                        link.send(Msg::Desk(News::Names(named(new))));
                    };
                    if !last.is_empty() {
                        show(&last, false);
                    }
                    let v = usage::used(|v| {
                        if last.is_empty() {
                            show(&v, false);
                        }
                    });
                    // An answer that failed does not take away what was there.
                    let v = if v.is_empty() { last.clone() } else { v };
                    show(&v, true);
                    let keep: Vec<_> = v.into_iter().map(|u| (u.app, u.down, u.up, u.metered)).collect();
                    let _ = smooth_core::store::save(&file, &keep);
                });
            }
            let ask = match beat.wait(Instant::now()) {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(d) => rx.recv_timeout(d),
            };
            match ask {
                Ok(Ask::Rest(on)) => beat.set_rest(on),
                Ok(Ask::Now) => beat.soon(),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Ask::Pace(p)) => beat.set_pace(p),
                Ok(Ask::Leaf(l)) => (leaf, turned) = (l, true),
                Ok(Ask::About(p)) => (who, turned) = (p, true),
                Ok(Ask::Change(name, who, c)) => {
                    let how = match c {
                        Change::End => os::tasks::end(&who.iter().map(|w| w.0).collect::<Vec<_>>()),
                        _ if program::change(&who, &c) => os::tasks::End::Done,
                        _ => os::tasks::End::Refused,
                    };
                    link.send(Msg::Desk(News::Changed(name, who, c, how)));
                    beat.soon();
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    tx
}

/// Take in a new measurement. While the pointer is on the list nothing changes places under it.
pub fn arrive(st: &mut State, mut load: win_tasks::Load, mut groups: Vec<Group>, titles: HashMap<u32, String>) {
    // Windows itself can draw, too, and counts as a card.
    let known = &st.desk.machine.cards;
    load.cards.retain(|c| known.is_empty() || known.iter().any(|k| k.id == c.id));
    sort(st, &mut groups);
    let still = st.desk.over.is_some();
    if still {
        let was: HashMap<&str, usize> = st.desk.groups.iter().enumerate().map(|(n, g)| (g.key.as_str(), n)).collect();
        groups.sort_by_key(|g| (g.kind, was.get(g.key.as_str()).copied().unwrap_or(usize::MAX)));
    }
    let was: Vec<u32> = st.desk.flat.iter().filter_map(|(g, n)| Some(st.desk.groups.get(*g)?.procs.get(*n)?.pid)).collect();
    (st.desk.load, st.desk.groups, st.desk.titles) = (load, groups, titles);
    meters::remember(&mut st.desk);
    flatten(st);
    if still {
        let was: HashMap<u32, usize> = was.into_iter().enumerate().map(|(n, p)| (p, n)).collect();
        let mut v = std::mem::take(&mut st.desk.flat);
        v.sort_by_key(|(g, n)| was.get(&st.desk.groups[*g].procs[*n].pid).copied().unwrap_or(usize::MAX));
        st.desk.flat = v;
    }
    // What was chosen may be gone.
    if st.desk.on.as_ref().is_some_and(|k| !["service:", "used:", "start:", "session:"].iter().any(|p| k.starts_with(p)) && find(st, k).is_none()) {
        st.desk.on = None;
    }
}
pub fn sort(st: &State, v: &mut [Group]) {
    let (n, down) = order(&st.desk, Leaf::Processes);
    let by = [By::Name, By::Cpu, By::Memory, By::Disk, By::Net, By::Gpu][n.min(5)];
    procs::sort(v, by, down, |g| name(st, g));
}
/// All processes in one row, for the page with the details.
pub fn flatten(st: &mut State) {
    let d = &st.desk;
    let (by, down) = order(d, Leaf::Details);
    let mut v: Vec<(usize, usize)> = d.groups.iter().enumerate().flat_map(|(g, x)| (0..x.procs.len()).map(move |n| (g, n))).collect();
    let text = |s: Option<&String>| s.map_or(String::new(), |s| s.to_lowercase());
    v.sort_by(|a, b| {
        let (a, b) = (&d.groups[a.0].procs[a.1], &d.groups[b.0].procs[b.1]);
        let o = match by {
            1 => a.pid.cmp(&b.pid),
            2 => status(a).cmp(status(b)),
            3 => text(d.owners.get(&a.pid)).cmp(&text(d.owners.get(&b.pid))),
            4 => ((a.cpu * 1000.0) as u32).cmp(&((b.cpu * 1000.0) as u32)),
            5 => (a.memory >> 20).cmp(&(b.memory >> 20)),
            6 => a.built.cmp(b.built),
            7 => text(st.names.get(&a.exe)).cmp(&text(st.names.get(&b.exe))),
            _ => std::cmp::Ordering::Equal,
        };
        turned(down, o).then_with(|| turned(down && by == 0, a.image.to_lowercase().cmp(&b.image.to_lowercase()))).then(a.pid.cmp(&b.pid))
    });
    st.desk.flat = v;
}
/// Who is meant by what is chosen: a process, or all of a program.
pub fn meant(st: &State, key: &str) -> Option<(String, Who)> {
    let (g, one) = find(st, key)?;
    let who = |p: &Proc| (p.pid, p.created);
    Some(match one {
        Some(p) => (p.image.clone(), vec![who(p)]),
        None => (name(st, g), g.procs.iter().map(who).collect()),
    })
}
/// The one that stands for what is chosen: of a program, the one with a window.
pub fn main_of<'a>(st: &'a State, key: &str) -> Option<&'a Proc> {
    let (g, one) = find(st, key)?;
    one.or_else(|| g.procs.iter().find(|p| st.desk.titles.contains_key(&p.pid))).or(g.procs.first())
}

/// Made-up numbers for pictures of it.
pub fn demo_tasks(st: &mut State) {
    use os::machine::*;
    let windows = std::env::var("SystemRoot").unwrap_or_default();
    let one = |pid, exe: &str, cpu: f32, mb: u64, gpu: f32| Proc {
        pid,
        image: exe.rsplit('\\').next().unwrap_or("").into(),
        exe: exe.into(),
        cpu,
        memory: mb << 20,
        disk: cpu as f64 * 4e6,
        gpu,
        net: cpu as f64 * 2e6,
        session: if exe.contains("svchost") { 0 } else { 1 },
        built: "x64",
        ..Default::default()
    };
    let own = |f: &str| format!(r"{windows}\{f}");
    let mut v = vec![
        one(10, r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", 0.09, 700, 0.1),
        one(11, r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", 0.05, 520, 0.02),
        one(12, &own("explorer.exe"), 0.03, 190, 0.02),
        one(13, &own(r"System32\mspaint.exe"), 0.03, 180, 0.0),
        one(14, &own(r"System32\cmd.exe"), 0.02, 96, 0.0),
        one(15, &own("notepad.exe"), 0.01, 54, 0.0),
        one(20, r"C:\Tools\sync.exe", 0.004, 88, 0.0),
        one(21, r"C:\Tools\clock.exe", 0.0, 21, 0.0),
    ];
    v[6].eco = true;
    v[3].hung = true;
    v.extend((0..30).map(|n| one(100 + n, &own(r"System32\svchost.exe"), 0.001, 12, 0.0)));
    v.push(Proc { pid: 4, image: "System".into(), memory: 4 << 20, ..Default::default() });
    let shown = [(10, "MSEdge"), (12, "Microsoft.Windows.Explorer"), (13, "Paint"), (14, "Terminal"), (15, "Notepad")].map(|(p, a)| (p, Shown { title: format!("Window {p}"), app: a.into() })).into();
    let groups = procs::group(&v, &shown, &windows);
    const GB: u64 = 1 << 30;
    let d = &mut st.desk;
    d.machine = Machine {
        processor: Processor { name: "AMD Ryzen 7 7800X3D 8-Core Processor".into(), base: 4200, sockets: 1, cores: 8, logical: 16, virtualization: Some(true), caches: [512 << 10, 8 << 20, 96 << 20] },
        memory: Memory { speed: 6000, slots: 4, used: 2, form: "DIMM", reserved: 600 << 20 },
        disks: [(0, Disk { model: "Samsung SSD 990 PRO 2TB".into(), kind: "SSD, NVMe".into(), size: 2000 * GB, formatted: 1998 * GB, system: true, paging: true })].into(),
        adapters: [(7, Adapter { suffix: "home".into(), v4: vec!["192.0.2.14".into()], v6: vec!["2001:db8:85a3:1f22:4c1e:8a2e:370:7334".into()], wifi: None })].into(),
        cards: vec![Graphics {
            id: 9,
            name: "NVIDIA GeForce RTX 4070".into(),
            own: 12 * GB,
            shared: 16 * GB,
            driver: "32.0.15.6094".into(),
            date: "8-14-2024".into(),
            place: Some([1, 0, 0]),
            level: "12 (FL 12.1)",
        }],
        post: Some(11_700),
    };
    d.owners = v.iter().map(|p| (p.pid, if p.session == 0 { "SYSTEM" } else { "Alex" }.to_string())).collect();
    d.sessions = vec![Session { id: 1, user: "Alex".into(), active: true, mine: true }, Session { id: 2, user: "Robin".into(), active: false, mine: false }];
    let service = |name: &str, title: &str, pid, state, group: &str| Service { name: name.into(), title: title.into(), pid, state, group: group.into() };
    d.services = vec![
        service("AudioSrv", "Windows Audio", 104, Run::Running, "LocalServiceNetworkRestricted"),
        service("BITS", "Background Intelligent Transfer Service", 0, Run::Stopped, "netsvcs"),
        service("Spooler", "Print Spooler", 112, Run::Running, ""),
        service("wuauserv", "Windows Update", 0, Run::Stopped, "netsvcs"),
    ];
    d.used = Some(vec![
        Used { app: v[0].exe.clone(), down: 94 * GB, up: 3 * GB, metered: 0 },
        Used { app: r"C:\Tools\sync.exe".into(), down: 12 * GB, up: 28 * GB, metered: 2 * GB },
        Used { app: "System".into(), down: 6 * GB, up: 290 << 20, metered: 0 },
    ]);
    d.about = Some(About {
        pid: 10,
        command: r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --profile-directory=Default"#.into(),
        built: "x64",
        admin: Some(false),
        rank: Some(2),
        cores: Some((0xffff, 0xffff)),
        pretend: None,
        publisher: "Microsoft Corporation".into(),
        version: "143.0.3650.96".into(),
    });
    let load = win_tasks::Load {
        stats: os::stats::Stats { cpu: 0.34, mem_used: 20 * GB, mem_total: 32 * GB, ..Default::default() },
        drives: vec![win_tasks::Drive { letters: "C:".into(), busy: 0.08, read: 1.2e6, write: 3.1e5, number: 0, answer: 0.4 }],
        gpu: Some(0.18),
        cards: vec![win_tasks::Card { id: 9, busy: 0.18, parts: ["3D", "Copy", "VideoDecode", "VideoEncode"].map(|p| (p.to_string(), 0.1)).into(), own: 3 * GB, shared: GB / 4, heat: Some(49.0) }],
        lines: vec![win_tasks::Line { id: 7, name: "Ethernet".into(), of: "Intel(R) Ethernet Controller I226-V".into(), wifi: false, down: 3.1e5, up: 2.4e4, speed: 1_000_000_000 }],
        cores: vec![(0.34, 0.08); 16],
        speed: 1.12,
        ram: win_tasks::Ram { packed: GB / 2, changed: GB / 3, standby: 8 * GB, free: 3 * GB, paged: GB / 2, fixed: GB / 3 },
        processes: 212,
        threads: 3120,
        handles: 98_211,
        committed: (24 * GB, 40 * GB),
        cached: 9 * GB,
        up_time: 93_800,
    };
    d.on = groups.first().map(|g| g.key.clone());
    arrive(st, load, groups, shown.into_iter().map(|s| (s.0, s.1.title)).collect());
    let wave = |a: f32, b: f32, f: f32| -> VecDeque<f32> { (0..HISTORY).map(|i| a + b * ((i as f32 * f).sin() * (i as f32 * f * 0.37).cos()).abs()).collect() };
    let h = &mut st.desk.past;
    for (k, a, b, f) in [
        ("cpu", 0.2, 0.5, 0.31),
        ("kernel", 0.05, 0.1, 0.31),
        ("memory", 0.6, 0.05, 0.1),
        ("disk", 0.02, 0.3, 0.9),
        ("disk0", 0.02, 0.3, 0.9),
        ("gpu", 0.1, 0.25, 0.21),
        ("part93D", 0.1, 0.25, 0.21),
        ("part9Copy", 0.0, 0.1, 0.5),
    ] {
        h.insert(k.into(), wave(a, b, f));
    }
    for (k, a, b, f) in
        [("net", 1e4, 4e5, 0.4), ("down7", 1e4, 4e5, 0.4), ("up7", 1e3, 4e4, 0.6), ("read0", 1e4, 4e6, 0.7), ("write0", 1e4, 1e6, 0.5), ("own9", 2.9e9, 2e8, 0.1), ("shared9", 2e8, 1e8, 0.1)]
    {
        h.insert(k.into(), wave(a, b, f));
    }
    for n in 0..16 {
        h.insert(format!("core{n}"), wave(0.05, 0.6, 0.2 + n as f32 * 0.07));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pulling_the_window_about_does_not_measure_more_often() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let mut b = Beat::new(1000, t);
        assert_eq!(b.wait(t), Some(ms(0)));
        b.measured(t, false);
        for n in 1..900 {
            b.set_rest(false);
            assert_eq!(b.wait(t + ms(n)), Some(ms(1000 - n)));
        }
        // Asked for, or back from the taskbar: soon, and still not at once.
        b.soon();
        assert_eq!(b.wait(t + ms(10)), Some(ms(290)));
        b.measured(t, false);
        b.set_rest(true);
        assert_eq!(b.wait(t + ms(5000)), None);
        b.set_rest(false);
        assert_eq!(b.wait(t + ms(5000)), Some(ms(0)));
        // Paused, it only looks when asked.
        b.set_pace(0);
        assert_eq!(b.wait(t), None);
        b.soon();
        assert_eq!(b.wait(t), Some(ms(300)));
        b.measured(t, false);
        assert_eq!(b.wait(t), None);
    }
    use super::tools::{endable, is_explorer};
    use super::*;
    fn some() -> State {
        let look = util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Config::default(), look);
        demo_tasks(&mut st);
        st
    }
    #[test]
    fn a_key_leads_back_to_what_it_stands_for() {
        let mut st = some();
        let keys = places(&st, 100.0, 0.0);
        assert!(keys.iter().all(|(k, _)| find(&st, k).is_some_and(|f| f.1.is_none())));
        let edge = st.desk.groups[0].key.clone();
        st.desk.open.insert(edge.clone());
        let more = places(&st, 100.0, 0.0);
        assert_eq!(more.len(), keys.len() + 2);
        assert_eq!(find(&st, &more[1].0).unwrap().1.unwrap().pid, 10);
        assert!(find(&st, &format!("{edge}#999")).is_none());
        // One below the other, without a gap that belongs to nobody.
        assert!(more.windows(2).all(|w| w[1].1.y >= w[0].1.bottom() - 0.01));
    }
    #[test]
    fn the_shared_programs_of_windows_have_no_end_for_all() {
        let st = some();
        let g = |k: &str| st.desk.groups.iter().find(|g| g.key.ends_with(k)).unwrap();
        assert!(!endable(g("svchost.exe"), false) && endable(g("svchost.exe"), true) && endable(g("msedge.exe"), false));
        assert!(is_explorer(g("explorer.exe")));
    }
    #[test]
    fn searching_finds_by_name_title_and_number() {
        let mut st = some();
        st.desk.find = true;
        let mut count = |q: &str| {
            st.drafts.insert(Field::Desk, smooth_core::edit::TextBox::new(q));
            places(&st, 100.0, 0.0).len()
        };
        assert_eq!((count("notepad"), count("window 13"), count("20"), count("nothing like it")), (1, 1, 1, 0));
    }
    #[test]
    fn nothing_moves_under_the_pointer() {
        let mut st = some();
        let order = |st: &State| st.desk.groups.iter().map(|g| g.key.clone()).collect::<Vec<_>>();
        let was = order(&st);
        let mut turned = st.desk.groups.clone();
        turned.iter_mut().for_each(|g| g.cpu = 0.5 - g.cpu);
        st.desk.over = Some(was[1].clone());
        arrive(&mut st, Default::default(), turned.clone(), HashMap::new());
        assert_eq!(order(&st), was);
        st.desk.over = None;
        arrive(&mut st, Default::default(), turned, HashMap::new());
        assert_ne!(order(&st), was);
    }
}
