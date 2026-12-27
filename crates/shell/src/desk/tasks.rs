//! The Task Manager: four meters, and what is running below them.
use super::*;
use crate::jobs::{Link, Msg};
use smooth_compose::Align;
use smooth_core::i18n::{percent, plural};
use smooth_core::procs::{self, Kind as Sort, Proc, Shown};
use smooth_platform::{self as os, util, wins};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

const ROW: f32 = 38.0;
const HEAD: f32 = 34.0;
const METERS: f32 = 92.0;

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Head(Sort, usize),
    Group(usize),
    Proc(usize, usize),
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
/// What the list shows now, from top to bottom.
pub fn lines(st: &State) -> Vec<Line> {
    let d = &st.desk;
    let query = wanted(st);
    let hit = |g: &Group| {
        query.as_ref().is_none_or(|q| {
            flat(&name(st, g)).contains(q)
                || g.procs.iter().any(|p| p.pid.to_string() == *q || flat(p.image.strip_suffix(".exe").unwrap_or(&p.image)).contains(q) || d.titles.get(&p.pid).is_some_and(|t| flat(t).contains(q)))
        })
    };
    let mut out = vec![];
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
    if !d.groups.is_empty() {
        out.push(Line::Foot);
    }
    out
}
fn high(l: &Line) -> f32 {
    match l {
        Line::Head(..) => HEAD,
        Line::Group(_) => ROW,
        Line::Proc(..) => 32.0,
        Line::Foot => 52.0,
    }
}
/// The keys that can be chosen, and where they are in the list.
pub fn places(st: &State, w: f32) -> Vec<(String, Rect)> {
    let mut y = 0.0;
    let mut out = vec![];
    for l in lines(st) {
        let r = rect(0.0, y, w, high(&l));
        y += r.h;
        match l {
            Line::Group(i) => out.push((st.desk.groups[i].key.clone(), r)),
            Line::Proc(i, n) => out.push((key_of(&st.desk.groups[i], &st.desk.groups[i].procs[n]), r)),
            _ => {}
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
/// The desktop of Windows and the taskbar. It is started again instead.
pub fn is_explorer(g: &Group) -> bool {
    g.key.ends_with(r"\windows\explorer.exe") && g.kind != Sort::Behind
}
/// Many of Windows' own share a program, and have nothing else in common.
fn endable(g: &Group, one: bool) -> bool {
    one || g.kind != Sort::Windows || g.procs.len() == 1 || is_explorer(g)
}

fn rate(v: f64) -> String {
    format!("{}{}", bytes(v as u64), tr("/s"))
}
fn whole(v: f32) -> String {
    percent((v * 100.0).round() as u32)
}
/// More about what the list is sorted by.
fn details(st: &State) -> Vec<String> {
    let l = &st.desk.load;
    match st.desk.by {
        By::Memory => vec![
            format!("{} / {}", bytes(l.stats.mem_used), bytes(l.stats.mem_total)),
            tr("Promised to programs: {}").replace("{}", &format!("{} / {}", bytes(l.committed.0), bytes(l.committed.1))),
            tr("Kept at hand: {}").replace("{}", &bytes(l.cached)),
        ],
        By::Disk => l.drives.iter().map(|d| format!("{}  {}   {} {}   {} {}", d.letters, whole(d.busy), tr("Read"), rate(d.read), tr("Write"), rate(d.write))).collect(),
        By::Gpu => {
            let mut v: Vec<String> = st.desk.cards.iter().map(|c| c.0.clone()).collect();
            if let Some(most) = st.desk.cards.iter().map(|c| c.1).max().filter(|m| *m > 0) {
                v.push(format!("{} / {}", bytes(l.gpu_memory), bytes(most)));
            }
            v
        }
        By::Cpu | By::Name => {
            let mut v = vec![st.desk.processor.clone(), plural(l.processes as u64, "process", "processes"), plural(l.threads as u64, "thread", "threads")];
            v.push(tr("On for {}").replace("{}", &smooth_core::i18n::exact(l.up_time as i64 / 60 * 60)));
            v.retain(|s| !s.is_empty());
            v
        }
    }
}

pub fn draw(ui: &mut Ui) {
    let (c, st) = (ui.c, ui.st);
    let area = ui.p.area();
    let d = &st.desk;
    let new = tr("Run…");
    let r = rect(12.0, 10.0, ui.p.measure(new, 13.0, 400).ceil() + 40.0, 32.0);
    if !d.find || r.right() < area.w * 0.25 {
        ui.p.icon(g::ADD, rect(r.x + 8.0, r.y, 16.0, r.h), 13.0, c.dim);
        ui.text(new, rect(r.x + 30.0, r.y, r.w - 30.0, r.h), 13.0, 400, c.text);
        ui.spot(r, new, 9.0, Act::Desk(Do::NewTask));
    }
    let l = &d.load;
    let memory = l.stats.mem_used as f32 / l.stats.mem_total.max(1) as f32;
    let disk = l.drives.iter().map(|d| d.busy).fold(0.0, f32::max);
    let meters = [
        (By::Cpu, g::CPU, tr("Processor"), Some(l.stats.cpu)),
        (By::Memory, g::MEMORY, tr("Memory"), Some(memory)),
        (By::Disk, g::DISK, tr("Disk"), Some(disk)),
        (By::Gpu, g::SCREEN, tr("Graphics"), l.gpu),
    ];
    let row = rect(MARGIN, TOP + 2.0, area.w - 2.0 * MARGIN, METERS);
    let ready = !d.groups.is_empty();
    for (n, ((by, gl, name, v), r)) in meters.into_iter().zip(row.columns(4, 4.0)).enumerate() {
        let on = d.by == by;
        if on {
            ui.p.fill(r, 13.0, c.card);
        }
        let mut q = r.inset(13.0, 9.0);
        let mut top = q.cut_top(24.0);
        let value = v.filter(|_| ready).map_or("–".into(), whole);
        let vw = ui.p.measure(&value, 17.0, 700).ceil() + 2.0;
        ui.right(&value, top.cut_right(vw), 17.0, 700, c.text);
        ui.p.icon(gl, top.cut_left(18.0), 16.0, c.dim);
        top.cut_left(7.0);
        ui.text(name, top, 13.0, 400, if on { c.text } else { c.dim });
        q.cut_top(6.0);
        let h = &d.history[n];
        if h.len() > 1 {
            // The newest is always on the right.
            let w = q.w * (h.len() - 1) as f32 / (HISTORY - 1) as f32;
            ui.p.chart(rect(q.right() - w, q.y, w, q.h), &h.iter().copied().collect::<Vec<_>>(), 1.6, c.accent, true);
        }
        let s = ui.spot(r, name, 13.0, Act::Desk(Do::Sort(if on { By::Name } else { by })));
        (s.role, s.detail) = (Role::Radio(on), value);
    }
    let mut a = rect(MARGIN, row.bottom(), area.w - 2.0 * MARGIN, area.h - row.bottom() - MARGIN + 3.0);
    let line = a.cut_top(34.0).inset(13.0, 0.0);
    if ready {
        let mut x = line.x;
        for s in details(st) {
            let w = ui.p.measure(&s, 12.0, 400).ceil() + 1.0;
            // Whole or not at all.
            if x + w > line.right() {
                break;
            }
            ui.text(&s, rect(x, line.y, w, line.h), 12.0, 400, c.dim);
            x += w + 22.0;
        }
    }
    toast(ui, &mut a);
    let list = lines(st);
    if list.is_empty() && ready {
        ui.empty(a, g::SEARCH, tr("Nothing found"), "");
    } else if ready {
        ui.out.body = Some((a, list.iter().map(high).sum()));
    }
}

pub fn body(ui: &mut Ui) {
    let (c, st) = (ui.c, ui.st);
    let d = &st.desk;
    let mut a = ui.p.area();
    let extra = matches!(d.by, By::Disk | By::Gpu);
    for l in lines(st) {
        let r = a.cut_top(high(&l));
        match l {
            Line::Head(k, n) => {
                let r = rect(r.x + 13.0, r.y + 8.0, r.w - 26.0, r.h - 8.0);
                let t = if k == Sort::Behind { tr("In the background") } else { "Windows" };
                let w = ui.p.measure(t, 12.5, 600).ceil() + 1.0;
                ui.text(t, r, 12.5, 600, c.dim);
                ui.text(&n.to_string(), rect(r.x + w + 8.0, r.y, 60.0, r.h), 12.5, 400, c.faint);
            }
            Line::Foot => {
                let r = r.inset(0.0, 7.0);
                let t = tr("Open the Windows Task Manager");
                let w = ui.p.measure(t, 13.0, 400).ceil() + 46.0;
                let r = r.center(w, 34.0);
                ui.p.icon(g::WINDOW, rect(r.x + 10.0, r.y, 16.0, r.h), 13.0, c.dim);
                ui.text(t, rect(r.x + 34.0, r.y, w - 34.0, r.h), 13.0, 400, c.dim);
                ui.spot(r, t, 11.0, Act::Desk(Do::Program("taskmgr.exe")));
            }
            Line::Group(i) => row(ui, r, &d.groups[i], None, extra),
            Line::Proc(i, n) => row(ui, r, &d.groups[i], Some(&d.groups[i].procs[n]), extra),
        }
    }
}

fn row(ui: &mut Ui, r: Rect, g: &Group, one: Option<&Proc>, extra: bool) {
    let (c, st) = (ui.c, ui.st);
    let d = &st.desk;
    // Out of sight only the places count.
    let key = one.map_or_else(|| g.key.clone(), |p| key_of(g, p));
    let (on, over) = (d.on.as_ref() == Some(&key), d.over.as_ref() == Some(&key));
    let title = match one {
        Some(p) => d.titles.get(&p.pid).cloned().unwrap_or_else(|| p.image.clone()),
        None => name(st, g),
    };
    let (cpu, memory, disk, gpu) = one.map_or((g.cpu, g.memory, g.disk, g.gpu), |p| (p.cpu, p.memory, p.disk, p.gpu));
    if on {
        ui.p.fill(r, 11.0, c.raised);
    }
    let s = ui.spot(r, &title, 11.0, Act::Desk(Do::Pick(key.clone())));
    (s.role, s.detail) = (Role::Radio(on), format!("{}, {}", whole(cpu), bytes(memory)));
    let mut q = r.inset(13.0, 0.0);
    let dim = |by: By| if d.by == by { (c.text, 600) } else { (c.dim, 400) };
    let value = |q: &mut Rect, w: f32, s: String, (col, weight): (_, u16)| ui.p.text(&s, q.cut_right(w), Ui::style(13.0, weight, col, Align::Right));
    value(&mut q, 78.0, bytes(memory), dim(By::Memory));
    value(&mut q, 54.0, whole(cpu), if extra { dim(By::Cpu) } else { (c.text, if d.by == By::Memory { 400 } else { 600 }) });
    if extra {
        let s = if d.by == By::Disk {
            if disk < 1024.0 {
                "0".into()
            } else {
                rate(disk)
            }
        } else {
            whole(gpu)
        };
        value(&mut q, 92.0, s, (c.text, 600));
    }
    q.cut_right(20.0);
    if on || over {
        if endable(g, one.is_some()) {
            let sure = d.sure.as_ref() == Some(&key);
            let label = match () {
                _ if one.is_none() && is_explorer(g) => tr("Restart"),
                _ if sure => tr("Really?"),
                _ => tr("End"),
            };
            let w = ui.p.measure(label, 13.0, 600).ceil() + 30.0;
            let b = q.cut_right(w);
            ui.button(rect(b.x, b.cy() - 13.0, b.w, 26.0), None, label, Kind::Primary, Act::Desk(Do::End(key.clone()))).detail = title.clone();
            q.cut_right(6.0);
        }
        if !g.exe.is_empty() && one.is_none() {
            let b = q.cut_right(30.0).center(30.0, 28.0);
            ui.p.icon(g::FOLDER, b, 14.0, c.dim);
            ui.spot(b, tr("Open file location"), 9.0, Act::Desk(Do::Place(g.exe.clone()))).detail = title.clone();
            q.cut_right(4.0);
        }
    }
    let mut left = q;
    match one {
        None => {
            let app = if !g.app.is_empty() && st.app(&g.app).is_some() { g.app.clone() } else { g.exe.clone() };
            let i = left.cut_left(24.0).center(24.0, 24.0);
            ui.picture(&if app.is_empty() { IconRef::Glyph(g::SETTINGS) } else { IconRef::App(app) }, i);
            left.cut_left(12.0);
        }
        Some(p) => {
            left.cut_left(36.0);
            let id = p.pid.to_string();
            let w = ui.p.measure(&id, 12.0, 400).ceil() + 12.0;
            ui.text(&id, left.cut_left(w.max(52.0)), 12.0, 400, c.faint);
        }
    }
    let many = one.is_none() && g.procs.len() > 1;
    let room = left.w - if many { 48.0 } else { 0.0 };
    let w = ui.p.measure(&title, 13.0, 600).ceil() + 1.0;
    let (size, weight) = if one.is_some() { (12.5, 400) } else { (13.0, 600) };
    ui.text(&title, rect(left.x, left.y, w.min(room), left.h), size, weight, c.text);
    if many {
        let open = d.open.contains(&g.key);
        let b = rect(left.x + w.min(room) + 7.0, left.cy() - 12.0, 41.0, 24.0);
        let n = g.procs.len().to_string();
        ui.text(&n, rect(b.x + 6.0, b.y, 20.0, b.h), 12.0, 400, c.faint);
        let nw = ui.p.measure(&n, 12.0, 400).ceil();
        ui.p.icon(if open { g::UP } else { g::DOWN }, rect(b.x + 10.0 + nw, b.y, 10.0, b.h), 8.0, c.faint);
        let s = ui.spot(rect(b.x, b.y, nw + 26.0, b.h), &title, 8.0, Act::Desk(Do::Unfold(g.key.clone())));
        (s.role, s.detail) = (Role::Toggle(open), n);
    }
}

pub enum Ask {
    /// Nobody can see it.
    Rest(bool),
    /// A name to tell, and what to end.
    End(String, Vec<u32>),
}
/// Measures every second and tells.
pub fn start(link: &Link) -> Sender<Ask> {
    let (tx, rx) = channel();
    let link = link.clone();
    util::thread("tasks", move || {
        let windows = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
        let (mut sampler, lister) = (os::tasks::Sampler::default(), wins::Lister::default());
        let mut known: HashSet<String> = HashSet::new();
        let mut turn = 0;
        let mut rest = false;
        loop {
            if !rest {
                let (load, procs) = sampler.read();
                let mut shown: HashMap<u32, Shown> = HashMap::new();
                for w in lister.list() {
                    shown.entry(w.pid).or_insert(Shown { title: w.title, app: w.aumid });
                }
                let groups = procs::group(&procs, &shown, &windows);
                // Before there is a second reading nobody has done anything.
                if turn > 0 {
                    link.send(Msg::Desk(News::Load(Box::new(load), groups.clone(), shown.into_iter().map(|s| (s.0, s.1.title)).collect())));
                }
                if turn == 1 {
                    link.send(Msg::Desk(News::Cards(os::tasks::cards(), os::prefs::processor())));
                }
                let new: Vec<(String, String)> = groups.iter().filter(|g| !g.exe.is_empty() && known.insert(g.exe.clone())).map(|g| (g.exe.clone(), wins::describe(&g.exe))).collect();
                if !new.is_empty() {
                    link.send(Msg::Desk(News::Names(new)));
                }
                turn += 1;
            }
            let ask = if rest { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(Duration::from_millis(if turn < 2 { 120 } else { 1000 })) };
            match ask {
                Ok(Ask::Rest(on)) => rest = on,
                Ok(Ask::End(name, pids)) => link.send(Msg::Desk(News::Ended(name, os::tasks::end(&pids)))),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    tx
}

/// Take in a new measurement. While the pointer is on the list nothing changes places under it.
pub fn arrive(st: &mut State, load: win_tasks::Load, mut groups: Vec<Group>, titles: HashMap<u32, String>) {
    let memory = load.stats.mem_used as f32 / load.stats.mem_total.max(1) as f32;
    let disk = load.drives.iter().map(|d| d.busy).fold(0.0, f32::max);
    for (h, v) in st.desk.history.iter_mut().zip([load.stats.cpu, memory, disk, load.gpu.unwrap_or(0.0)]) {
        h.push_back(v);
        while h.len() > HISTORY {
            h.pop_front();
        }
    }
    sort(st, &mut groups);
    if st.desk.over.is_some() {
        let was: HashMap<&str, usize> = st.desk.groups.iter().enumerate().map(|(n, g)| (g.key.as_str(), n)).collect();
        groups.sort_by_key(|g| (g.kind, was.get(g.key.as_str()).copied().unwrap_or(usize::MAX)));
    }
    (st.desk.load, st.desk.groups, st.desk.titles) = (load, groups, titles);
    // What was chosen may be gone.
    if st.desk.on.as_ref().is_some_and(|k| find(st, k).is_none()) {
        st.desk.on = None;
    }
}
pub fn sort(st: &State, v: &mut [Group]) {
    let by = st.desk.by;
    procs::sort(v, by, by != By::Name, |g| name(st, g));
}

/// Made-up numbers for pictures of it.
pub fn demo_tasks(st: &mut State) {
    let windows = std::env::var("SystemRoot").unwrap_or_default();
    let one = |pid, exe: &str, cpu: f32, mb: u64, gpu: f32| Proc { pid, image: exe.rsplit('\\').next().unwrap_or("").into(), exe: exe.into(), cpu, memory: mb << 20, disk: cpu as f64 * 4e6, gpu };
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
    v.extend((0..30).map(|n| one(100 + n, &own(r"System32\svchost.exe"), 0.001, 12, 0.0)));
    v.push(Proc { pid: 4, image: "System".into(), memory: 4 << 20, ..Default::default() });
    let shown = [(10, "MSEdge"), (12, "Microsoft.Windows.Explorer"), (13, "Paint"), (14, "Terminal"), (15, "Notepad")].map(|(p, a)| (p, Shown { title: format!("Window {p}"), app: a.into() })).into();
    let groups = procs::group(&v, &shown, &windows);
    const GB: u64 = 1 << 30;
    let load = win_tasks::Load {
        stats: os::stats::Stats { cpu: 0.34, mem_used: 20 * GB, mem_total: 32 * GB, ..Default::default() },
        drives: vec![win_tasks::Drive { letters: "C:".into(), busy: 0.08, read: 1.2e6, write: 3.1e5 }],
        gpu: Some(0.18),
        gpu_memory: 3 * GB,
        processes: 212,
        threads: 3120,
        committed: (24 * GB, 40 * GB),
        cached: 9 * GB,
        up_time: 93_800,
        ..Default::default()
    };
    st.desk.processor = "AMD Ryzen 7 7800X3D 8-Core Processor".into();
    st.desk.cards = vec![("NVIDIA GeForce RTX 4070".into(), 12 * GB)];
    st.desk.on = groups.first().map(|g| g.key.clone());
    arrive(st, load, groups, shown.into_iter().map(|s| (s.0, s.1.title)).collect());
    let wave = |a: f32, b: f32, f: f32| (0..HISTORY).map(|i| a + b * ((i as f32 * f).sin() * (i as f32 * f * 0.37).cos()).abs()).collect();
    st.desk.history = [wave(0.2, 0.5, 0.31), wave(0.6, 0.05, 0.1), wave(0.02, 0.3, 0.9), wave(0.1, 0.25, 0.21)];
}

#[cfg(test)]
mod tests {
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
        let keys = places(&st, 100.0);
        assert!(keys.iter().all(|(k, _)| find(&st, k).is_some_and(|f| f.1.is_none())));
        let edge = st.desk.groups[0].key.clone();
        st.desk.open.insert(edge.clone());
        let more = places(&st, 100.0);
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
            places(&st, 100.0).len()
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
