//! What the file manager decides without asking Windows: the order of files, where one has been, what is chosen, and where
//! everything stands.
use crate::Rect;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    /// What it is called on screen, if that is something else.
    pub shown: String,
    pub folder: bool,
    pub hidden: bool,
    /// Has an icon of its own.
    pub special: bool,
    pub size: u64,
    /// Local seconds.
    pub modified: i64,
    /// Where something in the Recycle Bin was before.
    pub from: String,
}

impl Entry {
    pub fn label(&self) -> &str {
        if self.shown.is_empty() {
            &self.name
        } else {
            &self.shown
        }
    }
    /// In small letters, without the dot. Folders have none.
    pub fn ext(&self) -> String {
        if self.folder {
            String::new()
        } else {
            extension(&self.name)
        }
    }
}
fn extension(name: &str) -> String {
    name.rsplit_once('.').filter(|(a, _)| !a.is_empty()).map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum By {
    #[default]
    Name,
    Date,
    Size,
    Kind,
}

/// How a person would order names: without regard to capitals, and 9 before 10.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let number = |i: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = i.next_if(|c| c.is_ascii_digit()) {
                        if !(s.is_empty() && c == '0') {
                            s.push(c);
                        }
                    }
                    s
                };
                let (m, n) = (number(&mut x), number(&mut y));
                match m.len().cmp(&n.len()).then(m.cmp(&n)) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            (Some(p), Some(q)) => {
                match p.to_lowercase().cmp(q.to_lowercase()) {
                    Ordering::Equal => {}
                    o => return o,
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Folders first, whichever way round the rest is.
pub fn sort(v: &mut [Entry], by: By, down: bool) {
    v.sort_by(|a, b| {
        let o = match by {
            By::Name => Ordering::Equal,
            By::Date => a.modified.cmp(&b.modified),
            By::Size => a.size.cmp(&b.size),
            By::Kind => a.ext().cmp(&b.ext()),
        };
        let o = o.then_with(|| natural(a.label(), b.label()).then_with(|| natural(&a.name, &b.name)));
        b.folder.cmp(&a.folder).then(if down { o.reverse() } else { o })
    });
}

/// Every word somewhere in the name.
pub fn matches(name: &str, query: &str) -> bool {
    let n = name.to_lowercase();
    query.split_whitespace().all(|w| n.contains(&w.to_lowercase()))
}

/// Where a file manager can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Folder(String),
    Bin,
}

/// Where one has been.
#[derive(Clone, Debug)]
pub struct Trail {
    list: Vec<Place>,
    at: usize,
}
impl Trail {
    pub fn new(p: Place) -> Trail {
        Trail { list: vec![p], at: 0 }
    }
    pub fn here(&self) -> &Place {
        &self.list[self.at]
    }
    /// `false` if this is where one is already.
    pub fn go(&mut self, p: Place) -> bool {
        if *self.here() == p {
            return false;
        }
        self.list.truncate(self.at + 1);
        self.list.push(p);
        self.at += 1;
        true
    }
    pub fn can(&self, forward: bool) -> bool {
        if forward {
            self.at + 1 < self.list.len()
        } else {
            self.at > 0
        }
    }
    pub fn step(&mut self, forward: bool) -> bool {
        let ok = self.can(forward);
        if ok {
            self.at = if forward { self.at + 1 } else { self.at - 1 };
        }
        ok
    }
}

/// What is chosen in a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    pub on: BTreeSet<usize>,
    /// Where a range begins, and where the keyboard is.
    pub anchor: usize,
    pub at: usize,
}
impl Chosen {
    pub fn has(&self, i: usize) -> bool {
        self.on.contains(&i)
    }
    pub fn only(&mut self, i: usize) {
        *self = Chosen { on: BTreeSet::from([i]), anchor: i, at: i };
    }
    pub fn clear(&mut self) {
        self.on.clear();
    }
    pub fn all(&mut self, n: usize) {
        self.on = (0..n).collect();
    }
    /// A click or an arrow key, with Ctrl and Shift.
    pub fn click(&mut self, i: usize, ctrl: bool, shift: bool) {
        match (ctrl, shift) {
            (_, true) => {
                let range = self.anchor.min(i)..=self.anchor.max(i);
                if !ctrl {
                    self.on.clear();
                }
                self.on.extend(range);
                self.at = i;
            }
            (true, _) => {
                if !self.on.remove(&i) {
                    self.on.insert(i);
                }
                (self.anchor, self.at) = (i, i);
            }
            _ => self.only(i),
        }
    }
}

/// The folder something is in. `None` for a disk or a share.
pub fn parent(path: &str) -> Option<String> {
    let p = path.trim_end_matches('\\');
    let root = if let Some(rest) = p.strip_prefix(r"\\") { rest.split('\\').count() <= 2 } else { !p.contains('\\') };
    if root {
        return None;
    }
    let up = &p[..p.rfind('\\')?];
    Some(if up.ends_with(':') { format!("{up}\\") } else { up.into() })
}
pub fn last(path: &str) -> &str {
    path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path)
}
pub fn join(dir: &str, name: &str) -> String {
    format!("{}\\{name}", dir.trim_end_matches('\\'))
}
pub fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\').to_lowercase() == b.trim_end_matches('\\').to_lowercase()
}
/// Is `path` this folder or anywhere in it?
pub fn within(path: &str, dir: &str) -> bool {
    let (p, d) = (path.to_lowercase(), dir.trim_end_matches('\\').to_lowercase());
    p.trim_end_matches('\\') == d || p.strip_prefix(&d).is_some_and(|r| r.starts_with('\\'))
}

/// The way to a folder, as names to click on. It begins at the nearest of the known places, which have names of their own.
pub fn crumbs(path: &str, known: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut here = Some(path.to_string());
    while let Some(p) = here {
        if let Some((k, name)) = known.iter().find(|(k, _)| same(k, &p)) {
            out.push((name.clone(), k.clone()));
            break;
        }
        here = parent(&p);
        out.push((if here.is_none() { p.trim_end_matches('\\').to_string() } else { last(&p).to_string() }, p));
    }
    out.reverse();
    out
}

/// A name that is not there yet: `New folder`, `New folder (2)`.
pub fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.into();
    }
    (2..).map(|n| format!("{base} ({n})")).find(|n| !taken(n)).unwrap_or_default()
}

/// Can a file be called this? Windows refuses the rest, or quietly makes something else of it.
pub fn good_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.chars().count() == 4 && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0');
    !name.trim().is_empty() && !name.ends_with(['.', ' ']) && !device && !name.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
}
/// How many characters of a name come before its ending, which stays when a file is renamed.
pub fn stem(name: &str, folder: bool) -> usize {
    let e = if folder { 0 } else { extension(name).chars().count() };
    name.chars().count() - if e > 0 { e + 1 } else { 0 }
}

/// What a drop does: copy with Ctrl, move with Shift, otherwise move on the same disk and copy to another. `None`: nothing.
pub fn drop_moves(from: &[String], to: &str, ctrl: bool, shift: bool) -> Option<bool> {
    let first = from.first()?;
    if from.iter().any(|f| within(to, f)) {
        return None;
    }
    let disk = |p: &str| p.to_lowercase().split('\\').take(if p.starts_with(r"\\") { 4 } else { 1 }).collect::<Vec<_>>().join("\\");
    let moves = if ctrl || shift { shift && !ctrl } else { disk(first) == disk(to) };
    let there = from.iter().all(|f| parent(f).is_some_and(|p| same(&p, to)));
    (!moves || !there).then_some(moves)
}

/// Where everything stands on a page that is scrolled. A name may take several lines, so rows differ in height.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub cols: usize,
    pub count: usize,
    /// Width of a cell and the space between two.
    pub cell: f32,
    pub gap: f32,
    /// Top and height of every row.
    pub rows: Vec<(f32, f32)>,
    pub total: f32,
}
impl Sheet {
    /// `need`: the height one item wants in a cell of the width it is given.
    pub fn new(count: usize, width: f32, least: f32, gap: f32, between: f32, need: impl Fn(usize, f32) -> f32) -> Sheet {
        let cols = if least <= 0.0 { 1 } else { (((width + gap) / (least + gap)) as usize).max(1) };
        let cell = (width - gap * (cols - 1) as f32) / cols as f32;
        let mut y = 0.0;
        let rows: Vec<(f32, f32)> = (0..count.div_ceil(cols))
            .map(|r| {
                let h = (r * cols..((r + 1) * cols).min(count)).map(|i| need(i, cell)).fold(0.0, f32::max);
                let at = y;
                y += h + between;
                (at, h)
            })
            .collect();
        Sheet { cols, count, cell, gap, total: rows.last().map_or(0.0, |r| r.0 + r.1), rows }
    }
    pub fn rect(&self, i: usize) -> Rect {
        let (y, h) = self.rows.get(i / self.cols.max(1)).copied().unwrap_or_default();
        crate::rect((i % self.cols.max(1)) as f32 * (self.cell + self.gap), y, self.cell, h)
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.near(y, y).flat_map(|r| r * self.cols..((r + 1) * self.cols).min(self.count)).find(|i| self.rect(*i).contains(x, y))
    }
    /// The rows with any part between two heights.
    pub fn near(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let a = self.rows.partition_point(|r| r.0 + r.1 < top);
        a..self.rows.partition_point(|r| r.0 <= bottom).max(a)
    }
    /// Everything a frame drawn with the mouse touches.
    pub fn touched(&self, a: Rect) -> BTreeSet<usize> {
        let rows = self.near(a.y, a.bottom());
        let all = rows.start * self.cols..(rows.end * self.cols).min(self.count);
        all.filter(|i| {
            let r = self.rect(*i);
            r.x < a.right() && r.right() > a.x && r.y < a.bottom() && r.bottom() > a.y
        })
        .collect()
    }
    /// How far to scroll so that an item is in view.
    pub fn show(&self, i: usize, scroll: f32, view: f32, margin: f32) -> f32 {
        let r = self.rect(i);
        let most = (self.total - view).max(0.0);
        if r.y - margin < scroll {
            (r.y - margin).clamp(0.0, most)
        } else if r.bottom() + margin > scroll + view {
            (r.bottom() + margin - view).clamp(0.0, most)
        } else {
            scroll
        }
    }
}

/// How the file manager was left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manner {
    pub list: bool,
    pub by: By,
    pub down: bool,
    pub width: f32,
    pub height: f32,
    pub zoomed: bool,
}
impl Default for Manner {
    fn default() -> Self {
        Manner { list: false, by: By::Name, down: false, width: 960.0, height: 640.0, zoomed: false }
    }
}

/// What takes back something that was done.
#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    /// Where things are now, and where they were.
    Move(Vec<(String, String)>),
    /// Copies and new folders go to the Recycle Bin.
    Remove(Vec<String>),
    /// These come back from there, by the names they have in it.
    Restore(Vec<String>),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    fn e(name: &str, folder: bool, size: u64) -> Entry {
        Entry { name: name.into(), folder, size, ..Default::default() }
    }
    fn names(v: &[Entry]) -> String {
        v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn people_count_differently_than_computers() {
        let mut v = [e("b10", false, 1), e("B9", false, 3), e("a", false, 2), e("z", true, 0), e("Y", true, 0), e("b009x", false, 0)];
        sort(&mut v, By::Name, false);
        assert_eq!(names(&v), "Y z a B9 b009x b10");
        sort(&mut v, By::Name, true);
        assert_eq!(names(&v), "z Y b10 b009x B9 a");
        sort(&mut v, By::Size, true);
        assert_eq!(names(&v), "z Y B9 a b10 b009x");
        assert_eq!(natural("a", "a"), Ordering::Equal);
        assert_ne!(natural("a01", "a1"), Ordering::Equal, "two files never share a place");
        assert_eq!(natural("99999999999999999999999", "100000000000000000000000"), Ordering::Less);
    }
    #[test]
    fn a_new_way_forgets_the_old_one() {
        let f = |s: &str| Place::Folder(s.into());
        let mut t = Trail::new(f("a"));
        assert!(t.go(f("b")) && t.go(f("c")) && !t.go(f("c")));
        assert!(t.step(false) && *t.here() == f("b") && t.can(true));
        assert!(t.go(f("d")) && !t.can(true) && !t.step(true));
        assert!(t.step(false) && t.step(false) && !t.step(false));
        assert_eq!(*t.here(), f("a"));
    }
    #[test]
    fn choosing_with_ctrl_and_shift() {
        let mut c = Chosen::default();
        let on = |c: &Chosen| c.on.iter().copied().collect::<Vec<_>>();
        c.click(2, false, false);
        c.click(5, false, true);
        assert_eq!(on(&c), [2, 3, 4, 5]);
        c.click(1, false, true);
        assert_eq!(on(&c), [1, 2], "from where it began");
        c.click(7, true, false);
        c.click(1, true, false);
        assert_eq!(on(&c), [2, 7]);
        c.click(4, false, false);
        assert_eq!(on(&c), [4]);
    }
    #[test]
    fn ways_up() {
        assert_eq!(parent(r"C:\a\b").as_deref(), Some(r"C:\a"));
        assert_eq!(parent(r"C:\a").as_deref(), Some(r"C:\"));
        assert_eq!(parent(r"C:\"), None);
        assert_eq!(parent(r"\\nas\share\a").as_deref(), Some(r"\\nas\share"));
        assert_eq!(parent(r"\\nas\share"), None);
        assert_eq!(join(r"C:\", "a"), r"C:\a");
        assert!(within(r"C:\Ab\c", r"c:\ab") && within(r"C:\ab", r"C:\ab\") && !within(r"C:\abc", r"C:\ab"));
    }
    #[test]
    fn the_way_begins_at_a_known_place() {
        let known = vec![(r"C:\Users\x\Pictures".to_string(), "Bilder".to_string()), (r"C:\".into(), "Disk (C:)".into())];
        let show = |p| crumbs(p, &known).into_iter().map(|c| c.0).collect::<Vec<_>>().join(">");
        assert_eq!(show(r"C:\Users\x\Pictures\Trip\Day 1"), "Bilder>Trip>Day 1");
        assert_eq!(show(r"c:\users"), "Disk (C:)>users");
        assert_eq!(show(r"\\nas\share\a"), r"\\nas\share>a");
        assert_eq!(crumbs(r"C:\Windows\Web", &known)[1].1, r"C:\Windows");
    }
    #[test]
    fn names_windows_takes() {
        for good in ["a.txt", ".gitignore", "Žluťoučký kůň", "COM10", "console", "a.b.c"] {
            assert!(good_name(good), "{good}");
        }
        for bad in ["", " ", "a/b", "a\\b", "what?", "nul", "NUL.txt", "com1", "dot.", "space ", "a\tb", "x:y"] {
            assert!(!good_name(bad), "{bad}");
        }
        assert_eq!((stem("a.tar.gz", false), stem(".gitignore", false), stem("v1.2", true), stem("ž.png", false)), (5, 10, 4, 1));
        let there = ["New folder", "New folder (2)"];
        assert_eq!(free_name("New folder", |n| there.contains(&n)), "New folder (3)");
        assert_eq!(free_name("Other", |n| there.contains(&n)), "Other");
    }
    #[test]
    fn dropping_never_puts_a_folder_into_itself() {
        let f = |s: &str| vec![s.to_string()];
        assert_eq!(drop_moves(&f(r"C:\a\x.txt"), r"C:\b", false, false), Some(true));
        assert_eq!(drop_moves(&f(r"C:\a\x.txt"), r"D:\b", false, false), Some(false));
        assert_eq!(drop_moves(&f(r"C:\a\x.txt"), r"D:\b", false, true), Some(true));
        assert_eq!(drop_moves(&f(r"C:\a\x.txt"), r"C:\b", true, false), Some(false));
        assert_eq!(drop_moves(&f(r"C:\a\x.txt"), r"c:\A", false, false), None, "it is there already");
        assert_eq!(drop_moves(&f(r"C:\a\x.txt"), r"C:\a", true, false), Some(false), "a second one");
        assert_eq!(drop_moves(&f(r"C:\a"), r"C:\a\b", false, false), None);
        assert_eq!(drop_moves(&f(r"C:\a"), r"C:\a", true, false), None);
    }
    #[test]
    fn rows_are_as_high_as_their_longest_name() {
        let s = Sheet::new(7, 520.0, 150.0, 10.0, 5.0, |i, w| if i == 4 { w } else { 100.0 });
        assert_eq!((s.cols, s.rows.len(), s.cell), (3, 3, 500.0 / 3.0));
        assert_eq!(s.rows[1], (105.0, 500.0 / 3.0));
        assert_eq!(s.at(5.0, 110.0), Some(3));
        assert_eq!(s.at(170.0, 50.0), None, "between two");
        assert_eq!(s.at(5.0, 102.0), None);
        let last = s.rect(6);
        assert_eq!(s.at(last.cx(), last.cy()), Some(6));
        assert_eq!(s.at(last.cx() + 200.0, last.cy()), None);
        assert_eq!((s.near(0.0, 100.0), s.near(101.0, 104.0).len(), s.near(0.0, 9e9)), (0..1, 0, 0..3));
        assert_eq!(s.touched(rect(150.0, 50.0, 100.0, 100.0)).into_iter().collect::<Vec<_>>(), [0, 1, 3, 4]);
        assert_eq!(Sheet::new(0, 500.0, 150.0, 10.0, 5.0, |_, _| 1.0).total, 0.0);
        assert_eq!(Sheet::new(3, 20.0, 150.0, 10.0, 5.0, |_, _| 1.0).cols, 1);
    }
    #[test]
    fn scrolling_stops_at_the_ends() {
        let s = Sheet::new(10, 100.0, 0.0, 0.0, 0.0, |_, _| 50.0);
        assert_eq!(s.show(0, 200.0, 120.0, 8.0), 0.0);
        assert_eq!(s.show(9, 0.0, 120.0, 8.0), 380.0);
        assert_eq!(s.show(3, 120.0, 120.0, 8.0), 120.0);
    }
}
