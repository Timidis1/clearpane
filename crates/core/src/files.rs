//! What the file manager decides without asking Windows: the order of files, where one has been, what is chosen, and where
//! everything stands.
use crate::date::Date;
use crate::i18n::tr;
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
    /// What Windows calls files like this one.
    pub kind: String,
    /// The heading it stands under.
    pub group: String,
    /// Said below the name, where there is room for it.
    pub note: String,
    /// Of a disk: what is free, and all there is.
    pub space: Option<(u64, u64)>,
    /// Hidden, and a part of Windows as well.
    pub system: bool,
    /// Local seconds, as `modified`.
    pub created: i64,
    pub accessed: i64,
    /// Of a picture: its width for each unit of its height. 0 as long as nobody knows.
    pub ratio: f32,
    /// What only a look into the file tells: how it is shown, and a number to sort it by.
    pub facts: Vec<(By, String, i64)>,
}

impl Entry {
    pub fn label(&self) -> &str {
        if self.shown.is_empty() {
            &self.name
        } else {
            &self.shown
        }
    }
    pub fn fact(&self, by: By) -> Option<&(By, String, i64)> {
        self.facts.iter().find(|f| f.0 == by)
    }
    /// When a picture was taken, or as good as that.
    pub fn shot(&self) -> i64 {
        self.fact(By::Taken).map_or(self.modified, |f| f.2)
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum By {
    #[default]
    Name,
    Date,
    Size,
    Kind,
    Created,
    Accessed,
    Taken,
    Dimensions,
    Length,
    Title,
    Artist,
    Album,
    Track,
    Author,
    Tags,
    Rating,
    Version,
    Company,
    /// Where it was before it went into the bin.
    From,
}
impl By {
    pub const ALL: [By; 18] = [
        By::Name,
        By::Date,
        By::Size,
        By::Kind,
        By::Created,
        By::Accessed,
        By::Taken,
        By::Dimensions,
        By::Length,
        By::Title,
        By::Artist,
        By::Album,
        By::Track,
        By::Author,
        By::Tags,
        By::Rating,
        By::Version,
        By::Company,
    ];
    /// Only known after a look into every file.
    pub fn late(self) -> bool {
        !matches!(self, By::Name | By::Date | By::Size | By::Kind | By::Created | By::Accessed | By::From)
    }
    /// The newest and the biggest are what one looks for first.
    pub fn most_first(self) -> bool {
        matches!(self, By::Date | By::Size | By::Created | By::Accessed | By::Taken | By::Dimensions | By::Length | By::Rating)
    }
    /// Numbers stand at the right of a column.
    pub fn right(self) -> bool {
        matches!(self, By::Size | By::Length | By::Track)
    }
    fn wide(self) -> f32 {
        match self {
            By::From => 220.0,
            By::Size | By::Track | By::Length | By::Rating => 82.0,
            By::Dimensions | By::Version => 110.0,
            By::Date | By::Created | By::Accessed | By::Taken => 158.0,
            _ => 150.0,
        }
    }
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

/// Folders first, and the other way round they are last, as in Windows. What is equal goes by its name.
pub fn sort(v: &mut [Entry], by: By, down: bool) {
    v.sort_by(|a, b| {
        let o = match by {
            By::Name => Ordering::Equal,
            By::Date => a.modified.cmp(&b.modified),
            By::Size => a.size.cmp(&b.size),
            By::Kind => natural(&a.kind, &b.kind).then_with(|| a.ext().cmp(&b.ext())),
            By::Created => a.created.cmp(&b.created),
            By::Accessed => a.accessed.cmp(&b.accessed),
            By::From => natural(&a.from, &b.from),
            _ => match (a.fact(by), b.fact(by)) {
                (Some(a), Some(b)) => a.2.cmp(&b.2).then_with(|| natural(&a.1, &b.1)),
                (a, b) => a.is_some().cmp(&b.is_some()),
            },
        };
        let name = natural(a.label(), b.label()).then_with(|| natural(&a.name, &b.name));
        let turn = |o: Ordering| if down { o.reverse() } else { o };
        turn(b.folder.cmp(&a.folder)).then(turn(o)).then(if by == By::Name { turn(name) } else { name })
    });
}

/// Puts a list that is in order under headings. Those follow the order of the list if it is sorted by the same thing; otherwise
/// the newest and the biggest come first. Days always begin with today, whichever way the list goes, as in Windows.
/// `first` is the day weeks begin with.
pub fn group(v: &mut [Entry], by: Option<By>, order: (By, bool), today: Date, first: usize) {
    let Some(by) = by else {
        v.iter_mut().for_each(|e| e.group.clear());
        return;
    };
    let mut ranks: std::collections::HashMap<String, i64> = Default::default();
    for e in v.iter_mut() {
        let (rank, name) = heading(e, by, today, first);
        e.group = name;
        ranks.insert(e.group.clone(), rank);
    }
    let days = matches!(by, By::Date | By::Created | By::Accessed | By::Taken);
    let down = if order.0 == by && !days { order.1 } else { by.most_first() };
    v.sort_by(|a, b| {
        let o = ranks[&a.group].cmp(&ranks[&b.group]).then_with(|| natural(&a.group, &b.group));
        if down {
            o.reverse()
        } else {
            o
        }
    });
}
/// How long ago, in the words of Windows, and the newer the higher.
fn ago(d: Date, today: Date, first: usize) -> (i64, &'static str) {
    let (day, week) = (d.days(), today.week_start(first).days());
    let months = (today.y as i64 * 12 + today.m as i64) - (d.y as i64 * 12 + d.m as i64);
    match today.days() - day {
        ..=0 => (7, tr("Today")),
        1 => (6, tr("Yesterday")),
        _ if day >= week => (5, tr("Earlier this week")),
        _ if day >= week - 7 => (4, tr("Last week")),
        _ if months == 0 => (3, tr("Earlier this month")),
        _ if months == 1 => (2, tr("Last month")),
        _ if d.y == today.y => (1, tr("Earlier this year")),
        _ => (0, tr("A long time ago")),
    }
}
fn heading(e: &Entry, by: By, today: Date, first: usize) -> (i64, String) {
    const MB: u64 = 1 << 20;
    match by {
        By::Name => match e.label().chars().next() {
            Some(c) if c.is_alphabetic() => (1, c.to_uppercase().collect()),
            Some(c) if c.is_numeric() => (0, "0 \u{2013} 9".into()),
            _ => (-1, "#".into()),
        },
        By::Date | By::Created | By::Accessed | By::Taken => {
            let at = match by {
                By::Date => e.modified,
                By::Created => e.created,
                By::Accessed => e.accessed,
                _ => match e.fact(by) {
                    Some(f) => f.2,
                    None => return (i64::MIN, tr("Not known").into()),
                },
            };
            let (rank, name) = ago(Date::of(at), today, first);
            (rank, name.into())
        }
        By::Size if e.folder => (-1, e.kind.clone()),
        By::Size => match e.size {
            0..MB => (0, "< 1 MB".into()),
            n if n < 100 * MB => (1, "1 \u{2013} 100 MB".into()),
            n if n < 1024 * MB => (2, "100 MB \u{2013} 1 GB".into()),
            _ => (3, "> 1 GB".into()),
        },
        By::Kind => (!e.folder as i64, if e.kind.is_empty() { e.ext().to_uppercase() } else { e.kind.clone() }),
        By::From => (0, e.from.clone()),
        // Numbers are in order already; all of one kind of text belongs together.
        _ => match e.fact(by) {
            Some(f) if by.most_first() || by == By::Track => (f.2, f.1.clone()),
            Some(f) => (0, f.1.clone()),
            None => (i64::MIN, tr("Not known").into()),
        },
    }
}
/// Pictures, the newest first: each of the last days by itself, and before that every month.
pub fn days(v: &mut [Entry], today: Date) {
    v.sort_by(|a, b| b.shot().cmp(&a.shot()).then_with(|| natural(&b.name, &a.name)).then_with(|| a.path.cmp(&b.path)));
    for e in v {
        let d = Date::of(e.shot());
        e.group = match today.days() - d.days() {
            0 => tr("Today").into(),
            1 => tr("Yesterday").into(),
            2..31 => crate::i18n::capital(&crate::i18n::long_date(d)),
            _ => crate::i18n::month_year(d),
        };
    }
}
/// The headings of a list, and how many things stand under each. Nothing if there are none.
pub fn headings(v: &[Entry]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = vec![];
    for e in v {
        match out.last_mut() {
            Some(l) if l.0 == e.group => l.1 += 1,
            _ => out.push((e.group.clone(), 1)),
        }
    }
    if out.iter().all(|g| g.0.is_empty()) {
        out.clear();
    }
    out
}

/// What was found out about a file, and what was asked for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub ratio: f32,
    pub facts: Vec<(By, String, i64)>,
    pub by: Vec<By>,
}
/// `*` stands for anything, `?` for one letter.
fn fits(name: &[char], mask: &[char]) -> bool {
    match mask {
        [] => name.is_empty(),
        ['*', rest @ ..] => (0..=name.len()).any(|n| fits(&name[n..], rest)),
        ['?', rest @ ..] => !name.is_empty() && fits(&name[1..], rest),
        [c, rest @ ..] => name.first() == Some(c) && fits(&name[1..], rest),
    }
}
/// Every word somewhere in the name, or all of the name if there are stars in what is looked for.
pub fn matches(name: &str, query: &str) -> bool {
    let n = name.to_lowercase();
    if query.contains(['*', '?']) {
        let mut mask: Vec<char> = query.trim().to_lowercase().chars().collect();
        // Two in a row say no more than one, and would take ages.
        mask.dedup_by(|a, b| *a == '*' && *b == '*');
        return fits(&n.chars().collect::<Vec<_>>(), &mask);
    }
    query.split_whitespace().all(|w| n.contains(&w.to_lowercase()))
}

/// Where a file manager can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Folder(String),
    Bin,
    /// What is pinned, and what was used last.
    Home,
    /// The disks.
    Pc,
    /// Other computers.
    Net,
    /// All pictures and films.
    Gallery,
}
pub const GALLERY: &str = "::{E88865EA-0E1C-4E20-9AA6-EDCD0212C87C}";
pub const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
pub const HOME: &str = "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}";
pub const PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const NET: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
impl Place {
    /// By the name Windows has for it. Nothing means the start page.
    pub fn of(path: &str) -> Place {
        let is = |x: &str| path.eq_ignore_ascii_case(x);
        match path {
            _ if path.is_empty() || is(HOME) => Place::Home,
            _ if is(BIN) => Place::Bin,
            _ if is(PC) => Place::Pc,
            _ if is(NET) => Place::Net,
            _ if is(GALLERY) => Place::Gallery,
            _ if path.ends_with(':') => Place::Folder(format!("{path}\\")),
            _ => Place::Folder(path.into()),
        }
    }
    pub fn path(&self) -> &str {
        match self {
            Place::Folder(p) => p,
            Place::Bin => BIN,
            Place::Home => HOME,
            Place::Pc => PC,
            Place::Net => NET,
            Place::Gallery => GALLERY,
        }
    }
    pub fn up(&self) -> Option<Place> {
        let Place::Folder(p) = self else { return None };
        Some(match parent(p) {
            Some(p) => Place::Folder(p),
            None => match p.trim_end_matches('\\').strip_prefix(r"\\") {
                // A share is on a computer, and that is on the network.
                Some(s) => s.split_once('\\').map_or(Place::Net, |(c, _)| Place::Folder(format!(r"\\{c}"))),
                None => Place::Pc,
            },
        })
    }
    pub fn is(&self, other: &Place) -> bool {
        match (self, other) {
            (Place::Folder(a), Place::Folder(b)) => same(a, b),
            (a, b) => a == b,
        }
    }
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
    pub fn turn_round(&mut self, n: usize) {
        self.on = (0..n).filter(|i| !self.on.contains(i)).collect();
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

/// The names of several things that are renamed at once: `Trip (1).jpg`, `Trip (2).jpg`. Every one keeps its ending. What is there
/// already is left out of the count.
pub fn numbered(to: &str, first_folder: bool, all: &[(String, bool)], taken: impl Fn(&str) -> bool) -> Vec<String> {
    let base: String = to.chars().take(stem(to, first_folder)).collect();
    let mut n = 0;
    all.iter()
        .map(|(name, folder)| {
            let end: String = name.chars().skip(stem(name, *folder)).collect();
            loop {
                n += 1;
                let new = format!("{base} ({n}){end}");
                if !taken(&new) || all.iter().any(|a| a.0.eq_ignore_ascii_case(&new)) {
                    return new;
                }
            }
        })
        .collect()
}
/// What can be unpacked, by its ending.
pub fn packed(ext: &str) -> bool {
    matches!(ext, "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" | "zst" | "tzst")
}
/// The beginning of a file as text, if that is what it is.
pub fn words(b: &[u8]) -> Option<String> {
    let s = match b {
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        _ if b.contains(&0) => return None,
        // The end may be in the middle of a character. Old files are not in Unicode at all.
        _ => match std::str::from_utf8(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)) {
            Ok(s) => s.into(),
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
            Err(_) => b.iter().map(|c| *c as char).collect(),
        },
    };
    let s = s.replace('\r', "").replace('\t', "    ");
    (!s.trim().is_empty()).then_some(s)
}

/// So many letters from the start of a line.
pub fn first(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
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
    /// The first thing in every row.
    pub first: Vec<usize>,
    /// Which rows begin below a heading, and which one that is.
    pub heads: Vec<(usize, usize)>,
    pub total: f32,
    /// Left edge and width of each, where they are not all alike.
    pub spans: Vec<(f32, f32)>,
}
impl Sheet {
    /// Pictures that keep their shape: every row is as wide as the page, and at most `high`.
    pub fn shaped(groups: &[usize], head: f32, width: f32, high: f32, gap: f32, ratio: impl Fn(usize) -> f32) -> Sheet {
        let mut s = Sheet { cols: 2, cell: high, gap, ..Default::default() };
        let mut y = 0.0;
        for (n, many) in groups.iter().enumerate().filter(|g| *g.1 > 0) {
            if head > 0.0 {
                s.heads.push((s.rows.len(), n));
                y += head;
            }
            let end = s.count + many;
            while s.count < end {
                let (from, mut sum, mut h) = (s.count, 0.0, high);
                while s.count < end {
                    sum += ratio(s.count).clamp(0.5, 2.6);
                    s.count += 1;
                    let room = width - gap * (s.count - from - 1) as f32;
                    if sum * high >= room {
                        h = (room / sum).max(1.0);
                        break;
                    }
                }
                let mut x = 0.0;
                for i in from..s.count {
                    let w = ratio(i).clamp(0.5, 2.6) * h;
                    s.spans.push((x, w));
                    x += w + gap;
                }
                s.rows.push((y, h));
                s.first.push(from);
                s.total = y + h;
                y += h + gap;
            }
            y += gap;
        }
        s
    }
    /// `need`: the height one item wants in a cell of the width it is given.
    pub fn new(count: usize, width: f32, least: f32, gap: f32, between: f32, need: impl Fn(usize, f32) -> f32) -> Sheet {
        Sheet::under(&[count], 0.0, width, least, gap, between, need)
    }
    /// The same under headings of a height: every group begins with a row of its own.
    pub fn under(groups: &[usize], head: f32, width: f32, least: f32, gap: f32, between: f32, need: impl Fn(usize, f32) -> f32) -> Sheet {
        let cols = Sheet::fits(width, least, gap);
        let cell = (width - gap * (cols - 1) as f32) / cols as f32;
        let mut s = Sheet { cols, cell, gap, ..Default::default() };
        let mut y = 0.0;
        for (n, many) in groups.iter().enumerate() {
            if head > 0.0 && *many > 0 {
                s.heads.push((s.rows.len(), n));
                y += head;
            }
            let end = s.count + many;
            while s.count < end {
                let row = s.count..(s.count + cols).min(end);
                let h = row.clone().map(|i| need(i, cell)).fold(0.0, f32::max);
                s.rows.push((y, h));
                s.first.push(s.count);
                s.total = y + h;
                y += h + between;
                s.count = row.end;
            }
        }
        s
    }
    pub fn fits(width: f32, least: f32, gap: f32) -> usize {
        if least <= 0.0 {
            1
        } else {
            (((width + gap) / (least + gap)) as usize).max(1)
        }
    }
    /// What stands in a row.
    pub fn items(&self, row: usize) -> std::ops::Range<usize> {
        let end = self.first.get(row + 1).copied().unwrap_or(self.count);
        self.first.get(row).copied().unwrap_or(end)..end
    }
    pub fn row_of(&self, i: usize) -> usize {
        self.first.partition_point(|f| *f <= i).saturating_sub(1)
    }
    pub fn rect(&self, i: usize) -> Rect {
        let row = self.row_of(i);
        let (y, h) = self.rows.get(row).copied().unwrap_or_default();
        if let Some((x, w)) = self.spans.get(i) {
            return crate::rect(*x, y, *w, h);
        }
        crate::rect((i - self.first.get(row).copied().unwrap_or(i)) as f32 * (self.cell + self.gap), y, self.cell, h)
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.near(y, y).flat_map(|r| self.items(r)).find(|i| self.rect(*i).contains(x, y))
    }
    /// Some rows up or down with the arrow keys, in the same column if there is something.
    pub fn step(&self, i: usize, rows: isize) -> usize {
        let from = self.row_of(i);
        let to = from.saturating_add_signed(rows).min(self.rows.len().saturating_sub(1));
        let r = self.items(to);
        if to == from || r.is_empty() {
            i
        } else if !self.spans.is_empty() {
            // The one that is nearest from side to side.
            let x = self.rect(i).cx();
            r.min_by(|a, b| (self.rect(*a).cx() - x).abs().total_cmp(&(self.rect(*b).cx() - x).abs())).unwrap_or(i)
        } else {
            (r.start + i - self.items(from).start).min(r.end - 1)
        }
    }
    /// The rows with any part between two heights.
    pub fn near(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let a = self.rows.partition_point(|r| r.0 + r.1 < top);
        a..self.rows.partition_point(|r| r.0 <= bottom).max(a)
    }
    /// Everything a frame drawn with the mouse touches.
    pub fn touched(&self, a: Rect) -> BTreeSet<usize> {
        let rows = self.near(a.y, a.bottom());
        rows.flat_map(|r| self.items(r))
            .filter(|i| {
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

/// Words longer than this may be broken anywhere.
pub const LONG_WORD: usize = 12;
/// After these a name may go on in the next line.
pub fn breaks_after(c: char) -> bool {
    c.is_whitespace() || "_-.,+()[]".contains(c)
}
/// How many lines a name takes in this width, from how wide its letters are. To ask Windows about each name is exact, but
/// takes seconds when there are tens of thousands.
pub fn lines_in(name: &str, width: f32, wide: impl Fn(char) -> f32) -> usize {
    let (mut lines, mut x) = (1, 0.0);
    for part in name.split_inclusive(breaks_after) {
        // A space at the end of a line may stick out.
        let whole: f32 = part.trim_end().chars().map(&wide).sum();
        if part.chars().count() <= LONG_WORD && x > 0.0 && x + whole > width {
            (lines, x) = (lines + 1, 0.0);
        }
        for c in part.chars() {
            let w = wide(c);
            if x > 0.0 && x + w > width && !c.is_whitespace() {
                (lines, x) = (lines + 1, 0.0);
            }
            x += w;
        }
    }
    lines
}

/// How things in a folder are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    Largest,
    Large,
    Medium,
    Small,
    List,
    Details,
    Tiles,
    /// One below the other over the whole width, with the most important facts.
    Content,
    /// Only the pictures, each in its shape.
    Photos,
}
impl View {
    /// From small to big, for the wheel.
    pub const ALL: [View; 8] = [View::Content, View::Tiles, View::Details, View::List, View::Small, View::Medium, View::Large, View::Largest];
    pub fn next(self, bigger: bool) -> View {
        let at = View::ALL.iter().position(|v| *v == self).unwrap_or(0);
        View::ALL[if bigger { (at + 1).min(View::ALL.len() - 1) } else { at.saturating_sub(1) }]
    }
    /// Pictures with a name below them.
    pub fn pictures(self) -> bool {
        matches!(self, View::Largest | View::Large | View::Medium | View::Photos)
    }
}

/// How one folder is shown. Each keeps its own, as in Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Way {
    pub view: View,
    pub by: By,
    pub down: bool,
    pub group: Option<By>,
}
impl Way {
    pub const PLAIN: Way = Way { view: View::Details, by: By::Name, down: false, group: None };
    pub const PICTURES: Way = Way { view: View::Large, ..Way::PLAIN };
    /// What came last stands on top, under the day it came.
    pub const DOWNLOADS: Way = Way { by: By::Date, down: true, group: Some(By::Date), ..Way::PLAIN };
}
/// The columns everybody knows, by the number Windows has for them.
pub fn by_number(n: u32) -> Option<By> {
    Some(match n {
        10 => By::Name,
        14 => By::Date,
        15 => By::Created,
        16 => By::Accessed,
        12 => By::Size,
        4 => By::Kind,
        _ => return None,
    })
}
/// What Windows has written down about the order of a folder: 16 bytes of nothing that may be left out, how many columns, and for each its set, its number
/// and the direction. Only the first counts.
pub fn order_kept(b: &[u8]) -> Option<(By, bool)> {
    let b = b.strip_prefix(&[0; 16]).unwrap_or(b);
    let n = |at: usize| b.get(at..at + 4).map(|v| i32::from_le_bytes(v.try_into().unwrap()));
    let usual = b.get(4..20)? == USUAL;
    (usual && n(0)? > 0).then_some(())?;
    Some((by_number(n(20)? as u32)?, n(24)? < 0))
}
/// `{B725F130-47EF-101A-A5F1-02608C9EEBAC}`, as it lies in the memory.
const USUAL: [u8; 16] = [0x30, 0xf1, 0x25, 0xb7, 0xef, 0x47, 0x1a, 0x10, 0xa5, 0xf1, 0x02, 0x60, 0x8c, 0x9e, 0xeb, 0xac];

/// How the file manager was left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manner {
    /// What there was before there were more than two ways.
    pub list: bool,
    pub view: Option<View>,
    pub by: By,
    pub down: bool,
    pub group: Option<By>,
    /// The folders that somebody has changed, and how they are shown. The last one changed is at the end.
    pub own: Vec<(String, Way)>,
    /// More about what is chosen, beside the list.
    pub pane: bool,
    /// What is inside of it, in the same place.
    pub preview: bool,
    /// How wide the columns are, in the order of `COLUMNS`, and which are not wanted.
    pub columns: [f32; 3],
    pub without: Vec<By>,
    /// The columns somebody has chosen, in their order. It takes the place of the two before.
    pub shown: Option<Vec<(By, f32)>>,
    /// The same in the Recycle Bin.
    pub bin: Vec<(By, f32)>,
    /// How what was found is shown.
    pub sought: Option<View>,
    /// How high the pictures of the gallery are, and the folders they come from.
    pub photo: f32,
    pub albums: Vec<String>,
    /// Only pictures there, or only films.
    pub photos: Option<bool>,
    /// What was looked for, the last first.
    pub searches: Vec<String>,
    pub width: f32,
    pub height: f32,
    pub zoomed: bool,
}
impl Default for Manner {
    fn default() -> Self {
        Manner {
            list: false,
            view: None,
            by: By::Name,
            down: false,
            group: None,
            own: vec![],
            pane: false,
            preview: false,
            columns: WIDE,
            without: vec![],
            shown: None,
            bin: vec![(By::From, 220.0), (By::Date, 158.0), (By::Kind, 150.0), (By::Size, 82.0)],
            sought: None,
            photo: 150.0,
            albums: vec![],
            photos: None,
            searches: vec![],
            width: 1080.0,
            height: 700.0,
            zoomed: false,
        }
    }
}
/// The columns beside the name.
pub const COLUMNS: [By; 3] = [By::Date, By::Kind, By::Size];
const WIDE: [f32; 3] = [158.0, 150.0, 82.0];
/// No column gets narrower than this.
const NARROW: f32 = 64.0;
/// The name keeps this much, and columns that would take from it are not shown.
const NAMED: f32 = 190.0;
impl Manner {
    pub fn way(&self) -> Way {
        Way { view: self.view(), by: self.by, down: self.down, group: self.group }
    }
    pub fn take_way(&mut self, w: Way) {
        (self.view, self.list) = (Some(w.view), w.view == View::Details);
        (self.by, self.down, self.group) = (w.by, w.down, w.group);
    }
    pub fn own_way(&self, path: &str) -> Option<Way> {
        self.own.iter().rfind(|o| same(&o.0, path)).map(|o| o.1)
    }
    /// What is shown now is how this folder wants it.
    pub fn keep_way(&mut self, path: &str) {
        const MOST: usize = 1000;
        self.own.retain(|o| !same(&o.0, path));
        self.own.push((path.into(), self.way()));
        self.own.drain(..self.own.len().saturating_sub(MOST));
    }
    pub fn view(&self) -> View {
        self.view.unwrap_or(if self.list { View::Details } else { View::Large })
    }
    /// The columns that are wanted.
    pub fn wanted(&self) -> Vec<(By, f32)> {
        match &self.shown {
            Some(v) => v.clone(),
            None => COLUMNS.into_iter().zip(self.columns).filter(|c| !self.without.contains(&c.0)).collect(),
        }
    }
    /// The width of the name, and the columns that have room beside it. Of the usual ones the date goes last.
    pub fn table(&self, w: f32) -> (f32, Vec<(By, f32)>) {
        let mut v: Vec<(By, f32)> = self.wanted().into_iter().map(|c| (c.0, c.1.clamp(NARROW, 2000.0))).collect();
        let sum = |v: &[(By, f32)]| v.iter().map(|c| c.1).sum::<f32>();
        if v.len() > COLUMNS.len() && w - sum(&v) < NAMED {
            // Whoever wants many columns wants to see them, if narrower.
            let part = (w - NAMED).max(0.0) / sum(&v);
            v.iter_mut().for_each(|c| c.1 = (c.1 * part).floor().max(NARROW));
        }
        while w - sum(&v) < NAMED {
            let last = v.iter().rposition(|c| !COLUMNS.contains(&c.0)).or_else(|| [By::Kind, By::Size, By::Date].into_iter().find_map(|by| v.iter().position(|c| c.0 == by)));
            let Some(n) = last else { break };
            v.remove(n);
        }
        (w - sum(&v), v)
    }
    /// The left edge of a column was pulled: it and its neighbour share what they have.
    pub fn pull(&mut self, w: f32, by: By, to: f32) {
        let (name, mut v) = self.table(w);
        let Some(n) = v.iter().position(|c| c.0 == by) else { return };
        let (left, before) = if n == 0 { (NAMED, name) } else { (NARROW, v[n - 1].1) };
        let both = before + v[n].1;
        v[n].1 = (v[n].1 - to).clamp(NARROW, (both - left).max(NARROW));
        if n > 0 {
            v[n - 1].1 = both - v[n].1;
        }
        self.widen(&v);
    }
    /// These get the widths they have here; the rest stays.
    pub fn widen(&mut self, to: &[(By, f32)]) {
        let mut all = self.wanted();
        for c in &mut all {
            c.1 = to.iter().find(|t| t.0 == c.0).map_or(c.1, |t| t.1.max(NARROW));
        }
        self.shown = Some(all);
    }
    /// Show a column, or no longer.
    pub fn turn_column(&mut self, by: By) {
        let mut all = self.wanted();
        match all.iter().position(|c| c.0 == by) {
            Some(n) => drop(all.remove(n)),
            None => all.push((by, by.wide())),
        }
        self.shown = Some(all);
    }
    /// One place to the left or to the right.
    pub fn shift_column(&mut self, by: By, left: bool) {
        let mut all = self.wanted();
        if let Some(n) = all.iter().position(|c| c.0 == by) {
            let to = if left { n.saturating_sub(1) } else { (n + 1).min(all.len() - 1) };
            all.swap(n, to);
        }
        self.shown = Some(all);
    }
    /// What was looked for, for another time.
    pub fn remember(&mut self, q: &str) {
        self.searches.retain(|s| !s.eq_ignore_ascii_case(q));
        self.searches.insert(0, q.into());
        self.searches.truncate(10);
    }
}

/// What takes back something that was done.
#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    /// Where things are now, and where they were.
    Move(Vec<(String, String)>),
    /// Copies and new folders go to the Recycle Bin.
    Remove(Vec<String>),
    /// These come back from there: the names they have in it, and where they were.
    Restore(Vec<(String, String)>),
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
        assert_eq!(names(&v), "b10 b009x B9 a z Y");
        sort(&mut v, By::Size, true);
        assert_eq!(names(&v), "B9 a b10 b009x Y z", "what is equal goes by its name");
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
    fn lines_of_a_name() {
        let lines = |s: &str, w: f32| lines_in(s, w, |_| 1.0);
        assert_eq!((lines("", 9.0), lines("letter", 9.0), lines("letter", 6.0)), (1, 1, 1));
        assert_eq!(lines("one two three", 7.0), 2, "the space does not count");
        assert_eq!(lines("one two three", 6.0), 3);
        assert_eq!(lines("a_long-name.txt", 8.0), 2, "after a mark");
        assert_eq!(lines(&"x".repeat(30), 10.0), 3, "a long word anywhere");
        assert_eq!(lines(&format!("ab {}", "x".repeat(17)), 10.0), 2, "which begins on the line there is");
        assert_eq!(lines("abc", 0.5), 3, "and it always ends");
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
        assert_eq!((s.step(1, 1), s.step(4, 1), s.step(6, 1), s.step(6, -1), s.step(5, -9)), (4, 6, 6, 3, 2));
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
    #[test]
    fn every_heading_begins_a_row() {
        let s = Sheet::under(&[2, 0, 4], 30.0, 320.0, 100.0, 10.0, 5.0, |_, _| 50.0);
        assert_eq!((s.cols, s.first.clone(), s.heads.clone()), (3, vec![0, 2, 5], vec![(0, 0), (1, 2)]));
        assert_eq!((s.rows[0], s.rows[1], s.total), ((30.0, 50.0), (115.0, 50.0), 220.0));
        assert_eq!((s.rect(2).x, s.at(5.0, 120.0), s.at(5.0, 90.0)), (0.0, Some(2), None));
        assert_eq!((s.step(1, 1), s.step(4, -1), s.step(4, 1)), (3, 1, 5));
        assert_eq!(s.touched(rect(0.0, 0.0, 320.0, 116.0)).len(), 5);
    }
    #[test]
    fn under_headings() {
        // They are in the language that is set, which other tests change.
        let _alone = crate::i18n::tests::alone();
        crate::i18n::set_language("en");
        let today = Date::new(2026, 12, 27);
        let on = |name: &str, d: Date, size: u64| Entry { modified: d.at(60), ..e(name, false, size) };
        let mut v = vec![on("a", today, 5 << 20), on("b", today.add(-40), 1), on("c", today.add(-1), 2), on("7", today.add(-1), 3 << 30)];
        group(&mut v, Some(By::Date), (By::Name, false), today, 0);
        assert_eq!(names(&v), "a c 7 b");
        assert_eq!(headings(&v).iter().map(|h| h.1).collect::<Vec<_>>(), [1, 2, 1]);
        group(&mut v, Some(By::Date), (By::Date, false), today, 0);
        assert_eq!(names(&v), "a c 7 b", "today stays on top");
        group(&mut v, Some(By::Size), (By::Name, false), today, 0);
        assert_eq!(names(&v), "7 a c b");
        group(&mut v, Some(By::Name), (By::Name, false), today, 0);
        assert_eq!(names(&v), "7 a b c");
        group(&mut v, None, (By::Name, false), today, 0);
        assert!(headings(&v).is_empty());
    }
    #[test]
    fn days_are_called_as_in_windows() {
        let _alone = crate::i18n::tests::alone();
        crate::i18n::set_language("en");
        // A Thursday.
        let today = Date::new(2026, 12, 24);
        let said = |y, m, d| ago(Date::new(y, m, d), today, 0).1;
        assert_eq!([said(2026, 12, 25), said(2026, 12, 24), said(2026, 12, 23), said(2026, 12, 21)], ["Today", "Today", "Yesterday", "Earlier this week"]);
        assert_eq!([said(2026, 12, 20), said(2026, 12, 14), said(2026, 12, 13)], ["Last week", "Last week", "Earlier this month"]);
        assert_eq!([said(2026, 11, 30), said(2026, 10, 31), said(2025, 12, 31)], ["Last month", "Earlier this year", "A long time ago"]);
        assert_eq!(ago(Date::new(2026, 12, 20), today, 6).1, "Earlier this week", "where weeks begin with Sunday");
        assert_eq!(ago(Date::new(2026, 12, 15), Date::new(2027, 1, 20), 0).1, "Last month", "over the turn of the year");
    }
    #[test]
    fn what_windows_wrote_down_about_an_order() {
        let kept = |n: u32, way: i32| [&[0; 16][..], &1u32.to_le_bytes(), &USUAL, &n.to_le_bytes(), &way.to_le_bytes()].concat();
        assert_eq!([order_kept(&kept(14, -1)), order_kept(&kept(10, 1)), order_kept(&kept(99, 1))], [Some((By::Date, true)), Some((By::Name, false)), None]);
        assert_eq!(order_kept(&kept(14, -1)[16..]), Some((By::Date, true)));
        assert_eq!([order_kept(&[]), order_kept(&[0; 44]), order_kept(&kept(14, -1)[..40])], [None; 3]);
    }
    #[test]
    fn every_folder_keeps_its_own_way() {
        let mut m = Manner::default();
        m.take_way(Way::DOWNLOADS);
        m.keep_way(r"C:\A");
        m.take_way(Way::PLAIN);
        assert_eq!((m.own_way(r"c:\a"), m.own_way(r"C:\B"), m.way()), (Some(Way::DOWNLOADS), None, Way::PLAIN));
        m.keep_way(r"C:\a");
        assert_eq!((m.own_way(r"C:\A"), m.own.len()), (Some(Way::PLAIN), 1));
    }
    #[test]
    fn places_and_the_way_up_from_them() {
        assert_eq!((Place::of(""), Place::of(&PC.to_lowercase()), Place::of("D:")), (Place::Home, Place::Pc, Place::Folder("D:\\".into())));
        let up = |p: &str| Place::of(p).up();
        assert_eq!((up(r"C:\a"), up("C:\\"), up(PC)), (Some(Place::of("C:")), Some(Place::Pc), None));
        assert_eq!((up(r"\\nas\films"), up(r"\\nas")), (Some(Place::of(r"\\nas")), Some(Place::Net)));
        for p in [Place::Home, Place::Pc, Place::Net, Place::Bin, Place::Gallery, Place::of(r"C:\x")] {
            assert_eq!(Place::of(p.path()), p);
        }
    }
    #[test]
    fn many_names_at_once() {
        let all = [("a.JPG".to_string(), false), ("b.txt".into(), false), ("c.d".into(), true)];
        assert_eq!(numbered("Trip.jpg", false, &all, |_| false), ["Trip (1).JPG", "Trip (2).txt", "Trip (3)"]);
        assert_eq!(numbered("Trip", true, &all[..1], |n| n == "Trip (1).JPG"), ["Trip (2).JPG"]);
    }
    #[test]
    fn columns_share_the_room() {
        let mut m = Manner::default();
        assert_eq!(m.table(1000.0), (610.0, vec![(By::Date, 158.0), (By::Kind, 150.0), (By::Size, 82.0)]));
        assert_eq!(m.table(450.0).1.iter().map(|c| c.0).collect::<Vec<_>>(), [By::Date, By::Size]);
        assert_eq!(m.table(200.0).1, []);
        m.pull(1000.0, By::Kind, 40.0);
        assert_eq!(m.table(1000.0), (610.0, vec![(By::Date, 198.0), (By::Kind, 110.0), (By::Size, 82.0)]));
        m.pull(1000.0, By::Date, -9000.0);
        assert_eq!(m.table(1000.0).0, NAMED);
        assert_eq!((View::Content.next(false), View::Largest.next(true), View::List.next(true)), (View::Content, View::Largest, View::Small));
        assert_eq!(serde_json::from_str::<Manner>(r#"{"list": true}"#).unwrap().view(), View::Details);
    }
    #[test]
    fn columns_of_ones_own() {
        let mut m = Manner { without: vec![By::Kind], ..Default::default() };
        let names = |m: &Manner, w: f32| m.table(w).1.iter().map(|c| c.0).collect::<Vec<_>>();
        m.turn_column(By::Taken);
        m.turn_column(By::Rating);
        assert_eq!(names(&m, 1000.0), [By::Date, By::Size, By::Taken, By::Rating]);
        assert_eq!(names(&m, 560.0).len(), 4, "narrower, but there");
        assert_eq!(names(&m, 400.0), [By::Date, By::Size, By::Taken]);
        m.shift_column(By::Rating, true);
        m.shift_column(By::Date, true);
        m.turn_column(By::Size);
        assert_eq!(names(&m, 1000.0), [By::Date, By::Rating, By::Taken]);
        [By::Date, By::Rating, By::Taken].into_iter().for_each(|b| m.turn_column(b));
        assert_eq!(names(&m, 1000.0), [], "none at all is a choice, too");
        for q in ["a", "b", "A"] {
            m.remember(q);
        }
        assert_eq!(m.searches, ["A", "b"]);
    }
    #[test]
    fn pictures_keep_their_shape() {
        let ratios = [1.5, 1.5, 1.0, 0.5, 9.0, 1.5];
        let s = Sheet::shaped(&[5, 1], 30.0, 400.0, 100.0, 10.0, |i| ratios[i]);
        assert_eq!(s.first, [0, 3, 5]);
        // 1.5 + 1.5 + 1 share 380.
        assert_eq!((s.rows[0], s.rect(1)), ((30.0, 95.0), rect(152.5, 30.0, 142.5, 95.0)));
        assert!((s.rect(2).right() - 400.0).abs() < 0.01);
        assert_eq!(s.rect(4).w, 260.0, "a panorama is cut");
        assert_eq!(s.rows[2].1, 100.0, "one alone is not blown up");
        assert_eq!((s.step(0, 1), s.step(2, 1), s.step(5, -1)), (3, 4, 3));
        assert_eq!(s.at(200.0, 50.0), Some(1));
    }
    #[test]
    fn days_and_months() {
        let _alone = crate::i18n::tests::alone();
        crate::i18n::set_language("en");
        let today = Date::new(2026, 12, 27);
        let on = |name: &str, d: Date| Entry { modified: d.at(60), ..e(name, false, 1) };
        let mut v = vec![on("old", today.add(-100)), on("a", today), on("older", today.add(-101)), on("c", today.add(-1))];
        v[2].facts.push((By::Taken, String::new(), today.add(-1).at(90)));
        days(&mut v, today);
        assert_eq!((names(&v).as_str(), headings(&v).len()), ("a older c old", 3));
    }
    #[test]
    fn sorted_by_what_is_in_them() {
        let with = |name: &str, n: i64, s: &str| Entry { facts: vec![(By::Length, s.into(), n)], ..e(name, false, 1) };
        let mut v = [with("a", 90, "1:30"), e("none", false, 1), with("b", 600, "10:00")];
        sort(&mut v, By::Length, true);
        assert_eq!(names(&v), "b a none");
    }
    #[test]
    fn stars_stand_for_anything() {
        assert!(matches("Holiday 1.JPG", "*.jpg") && matches("a.txt", "?.t*") && matches("Holiday 1.jpg", "1 holi"));
        assert!(!matches("a.jpg.txt", "*.jpg") && !matches("ab.txt", "?.txt"));
        assert!(!matches(&"a".repeat(200), "**********b"));
    }
    #[test]
    fn is_it_text() {
        assert_eq!(words("\u{feff}caf\u{e9}\r\n".as_bytes()).as_deref(), Some("caf\u{e9}\n"));
        assert_eq!(words(&"caf\u{e9}".as_bytes()[..4]).as_deref(), Some("caf"), "cut in the middle of a letter");
        assert_eq!(words(b"caf\xe9 au lait").as_deref(), Some("caf\u{e9} au lait"));
        assert_eq!(words(&[0xff, 0xfe, b'h', 0, b'i', 0]).as_deref(), Some("hi"));
        assert!(words(b"MZ\0\x01").is_none() && words(b"  ").is_none());
    }
}
