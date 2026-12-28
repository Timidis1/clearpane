//! What runs on the computer, as people think of it: programs, not processes.
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Proc {
    pub pid: u32,
    /// File name, and the whole path if Windows tells it.
    pub image: String,
    pub exe: String,
    /// Part of the whole computer, 0–1.
    pub cpu: f32,
    pub memory: u64,
    /// Bytes per second, read and written.
    pub disk: f64,
    pub gpu: f32,
    /// Bytes per second, received and sent.
    pub net: f64,
    pub parent: u32,
    pub session: u32,
    pub threads: u32,
    pub handles: u32,
    /// When it was started, as Windows counts. Numbers are given again to others, so this belongs to `pid`.
    pub created: i64,
    pub asleep: bool,
    /// Told to go easy on the battery.
    pub eco: bool,
    /// One of its windows does not answer.
    pub hung: bool,
    /// x64, x86 or ARM64.
    pub built: &'static str,
}
/// A window somebody can see: its title, and the app it says it is.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shown {
    pub title: String,
    pub app: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    App,
    Behind,
    Windows,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The path of the program in small letters, or the name of its file.
    pub key: String,
    pub exe: String,
    /// What the app calls itself, if it does.
    pub app: String,
    pub kind: Kind,
    pub cpu: f32,
    pub memory: u64,
    pub disk: f64,
    pub gpu: f32,
    pub net: f64,
    pub procs: Vec<Proc>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    Name,
    #[default]
    Cpu,
    Memory,
    Disk,
    Net,
    Gpu,
}

/// Processes of one program added together. `windows` is the folder of Windows.
pub fn group(procs: &[Proc], shown: &HashMap<u32, Shown>, windows: &str) -> Vec<Group> {
    let windows = windows.to_lowercase() + "\\";
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Group> = vec![];
    for p in procs {
        let key = if p.exe.is_empty() { p.image.to_lowercase() } else { p.exe.to_lowercase() };
        let window = shown.get(&p.pid);
        let kind = match window {
            Some(_) => Kind::App,
            None if p.exe.is_empty() || key.starts_with(&windows) => Kind::Windows,
            None => Kind::Behind,
        };
        let n = *at.entry(key.clone()).or_insert_with(|| {
            out.push(Group { key, exe: p.exe.clone(), app: String::new(), kind, cpu: 0.0, memory: 0, disk: 0.0, gpu: 0.0, net: 0.0, procs: vec![] });
            out.len() - 1
        });
        let g = &mut out[n];
        g.kind = g.kind.min(kind);
        if let Some(w) = window.filter(|w| g.app.is_empty() && !w.app.is_empty()) {
            g.app.clone_from(&w.app);
        }
        g.cpu += p.cpu;
        g.memory += p.memory;
        g.disk += p.disk;
        g.net += p.net;
        g.gpu = (g.gpu + p.gpu).min(1.0);
        g.procs.push(p.clone());
    }
    out
}

/// Apps first, then the rest, each in the order that was asked for. Small differences do not count, or the list
/// would never stand still.
pub fn sort(v: &mut [Group], by: By, down: bool, name: impl Fn(&Group) -> String) {
    let names: HashMap<String, String> = v.iter().map(|g| (g.key.clone(), name(g).to_lowercase())).collect();
    let cpu = |g: &Group| (g.cpu * 100.0).round() as u64;
    let size = |g: &Group| match by {
        By::Name => 0,
        By::Cpu => cpu(g),
        By::Memory => g.memory >> 24,
        By::Disk => (g.disk / 1e5) as u64,
        By::Net => (g.net / 1e4) as u64,
        By::Gpu => (g.gpu * 100.0).round() as u64,
    };
    v.sort_by(|a, b| {
        let turn = |o: std::cmp::Ordering| if down { o.reverse() } else { o };
        let first = if by == By::Name { turn(names[&a.key].cmp(&names[&b.key])) } else { turn(size(a).cmp(&size(b))) };
        a.kind.cmp(&b.kind).then(first).then((b.memory >> 26).cmp(&(a.memory >> 26))).then_with(|| names[&a.key].cmp(&names[&b.key])).then_with(|| a.key.cmp(&b.key))
    });
}

/// A process and everything it has started, directly or not. The last ones come first, so that nobody starts them again.
pub fn tree(all: &[&Proc], root: u32) -> Vec<u32> {
    let mut out = vec![root];
    let mut at = 0;
    while at < out.len() {
        let born = all.iter().find(|p| p.pid == out[at]).map_or(0, |p| p.created);
        // The number of a parent that has ended may belong to somebody younger by now.
        let more: Vec<u32> = all.iter().filter(|p| p.parent == out[at] && p.created >= born && !out.contains(&p.pid)).map(|p| p.pid).collect();
        out.extend(more);
        at += 1;
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn proc(pid: u32, exe: &str, cpu: f32, mb: u64) -> Proc {
        Proc { pid, image: exe.rsplit('\\').next().unwrap().into(), exe: if exe.contains('\\') { exe.into() } else { String::new() }, cpu, memory: mb << 20, ..Default::default() }
    }
    fn some() -> Vec<Group> {
        let shown = HashMap::from([(3, Shown { title: "News".into(), app: "Browser".into() })]);
        let v = [
            proc(1, r"C:\Windows\System32\svchost.exe", 0.02, 10),
            proc(2, r"C:\Apps\browser.exe", 0.1, 300),
            proc(3, r"C:\APPS\Browser.exe", 0.2, 100),
            proc(4, r"C:\Apps\sync.exe", 0.5, 50),
            proc(5, "Registry", 0.0, 40),
        ];
        group(&v, &shown, r"C:\Windows")
    }
    #[test]
    fn processes_of_one_program_are_one_row() {
        let v = some();
        let b = v.iter().find(|g| g.key == r"c:\apps\browser.exe").unwrap();
        assert_eq!((b.kind, b.procs.len(), b.memory, b.app.as_str()), (Kind::App, 2, 400 << 20, "Browser"));
        assert!((b.cpu - 0.3).abs() < 1e-6);
        let kind = |k: &str| v.iter().find(|g| g.key.ends_with(k)).unwrap().kind;
        assert_eq!((kind("sync.exe"), kind("svchost.exe"), kind("registry")), (Kind::Behind, Kind::Windows, Kind::Windows));
    }
    #[test]
    fn apps_stay_on_top_whatever_the_order() {
        let mut v = some();
        let name = |g: &Group| g.key.rsplit('\\').next().unwrap().to_string();
        let order = |v: &[Group]| v.iter().map(name).collect::<Vec<_>>().join(" ");
        sort(&mut v, By::Cpu, true, name);
        assert_eq!(order(&v), "browser.exe sync.exe svchost.exe registry");
        sort(&mut v, By::Name, false, name);
        assert_eq!(order(&v), "browser.exe sync.exe registry svchost.exe");
        sort(&mut v, By::Memory, true, name);
        assert_eq!(order(&v), "browser.exe sync.exe registry svchost.exe");
    }
    #[test]
    fn a_tree_has_all_that_was_started_from_it() {
        let one = |pid, parent, created| Proc { pid, parent, created, ..Default::default() };
        let v = [one(1, 0, 10), one(2, 1, 20), one(3, 2, 30), one(4, 1, 5), one(5, 9, 40)];
        assert_eq!(tree(&v.iter().collect::<Vec<_>>(), 1), [3, 2, 1]);
        assert_eq!(tree(&v.iter().collect::<Vec<_>>(), 5), [5]);
    }
    #[test]
    fn a_hair_more_does_not_move_a_row() {
        let v = [proc(1, r"C:\a\a.exe", 0.011, 50), proc(2, r"C:\a\b.exe", 0.012, 50)];
        let mut v = group(&v, &HashMap::new(), r"C:\Windows");
        sort(&mut v, By::Cpu, true, |g| g.key.clone());
        assert_eq!(v[0].procs[0].pid, 1);
    }
}
