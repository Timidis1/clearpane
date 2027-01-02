//! Looking for things, the gallery, the columns somebody wants, and what a closer look into files tells.
use super::menu::{self, Item};
use super::view::{glyph, Spot, HEAD, MARGIN, NAME};
use super::{work, Act, App, What};
use crate::ui::{self, g};
use smooth_core::ask::{self, Ask, Clock, How, Key};
use smooth_core::date::Date;
use smooth_core::files::{self, By, Chosen, Entry, Known, Manner, Place, View};
use smooth_core::i18n::tr;
use smooth_core::saved::{self, Saved};
use smooth_core::sieve::{Big, Kin, Reach, Sieve, When};
use smooth_core::{rect, store, Rect};
use smooth_platform::fileop::{self, Job};
use smooth_platform::folder::{self, Habits};
use smooth_platform::{inner, places, util};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::SeqCst;

/// How low and how high pictures can be.
const LOW: f32 = 70.0;
const HIGH: f32 = 230.0;
const PILL: f32 = 28.0;
/// All that the gallery needs to know.
const PHOTO: [By; 3] = [By::Dimensions, By::Taken, By::Length];

/// A file that has changed since is another one.
pub fn key_of(e: &Entry) -> String {
    format!("{} {}", e.path, e.modified)
}
pub fn kin(k: Kin) -> &'static str {
    match k {
        Kin::Folder => tr("Folders"),
        Kin::Picture => tr("Pictures"),
        Kin::Video => tr("Videos"),
        Kin::Music => tr("Music"),
        Kin::Document => tr("Documents"),
        Kin::Program => tr("Programs"),
        Kin::Archive => tr("Archives"),
        Kin::Mail => tr("Emails"),
        Kin::Link => tr("Links"),
    }
}
fn when(w: When) -> String {
    match w {
        When::Between(a, b) if a == b => folder::short_date(a),
        When::Between(a, b) => format!("{} \u{2013} {}", folder::short_date(a), folder::short_date(b)),
        w => w.label().into(),
    }
}
fn read_search(path: &str) -> Option<Saved> {
    // Some are written with two bytes for each letter.
    let b = std::fs::read(path).ok().filter(|b| b.len() < 1 << 20)?;
    saved::read(&files::words(&b)?, &util::to_local)
}
/// The searches that were saved, as far as they can be opened here.
fn kept() -> Vec<String> {
    let Ok(all) = std::fs::read_dir(folder::searches()) else { return vec![] };
    let mut v: Vec<String> = all.flatten().map(|f| f.path().to_string_lossy().into_owned()).filter(|p| p.to_lowercase().ends_with(".search-ms") && read_search(p).is_some()).take(12).collect();
    v.sort_by_key(|p| p.to_lowercase());
    v
}
pub fn any_kept() -> bool {
    !kept().is_empty()
}
fn name_of(p: &str) -> &str {
    let n = files::last(p);
    n.rsplit_once('.').map_or(n, |n| n.0)
}
fn reach(r: Reach) -> &'static str {
    match r {
        Reach::Below => tr("This folder"),
        Reach::Here => tr("Without subfolders"),
        Reach::Everywhere => tr("Whole PC"),
    }
}

impl App {
    /// Is something being looked for, or about to be?
    pub fn seeking(&self) -> bool {
        self.found.is_some() || self.edit.as_ref().is_some_and(|e| e.what == What::Search)
    }
    pub fn in_gallery(&self) -> bool {
        self.found.is_none() && *self.trail.here() == Place::Gallery
    }
    pub fn today(&self) -> Date {
        Date::of(util::local_now())
    }

    // ---- The order of things

    /// What the list is sorted and grouped by. What was found comes as it was found.
    pub fn order(&self) -> (Option<(By, bool)>, Option<By>) {
        if self.found.is_some() {
            (self.seek_by, self.seek_group)
        } else {
            (Some((self.manner.by, self.manner.down)), self.manner.group)
        }
    }
    pub fn put_in_order(&self, v: &mut [Entry]) {
        if !self.late().is_empty() {
            for e in v.iter_mut() {
                if let Some(k) = self.known.get(&key_of(e)) {
                    (e.ratio, e.facts) = (k.ratio, k.facts.clone());
                }
            }
        }
        if self.in_gallery() {
            files::days(v, self.today());
        } else if self.free() {
            let (by, group) = self.order();
            if let Some((by, down)) = by {
                files::sort(v, by, down);
            }
            files::group(v, group, by.unwrap_or((By::Name, false)), self.today(), self.first_day());
        } else if *self.trail.here() == Place::Net {
            files::sort(v, By::Name, false);
        }
    }
    pub fn sort_by(&mut self, by: By) {
        let down = match self.order().0 {
            Some((was, down)) if was == by => !down,
            _ => by.most_first(),
        };
        if self.found.is_some() {
            self.seek_by = Some((by, down));
        } else {
            (self.manner.by, self.manner.down) = (by, down);
            self.keep_way();
        }
        self.again();
    }
    pub fn group_by(&mut self, by: Option<By>) {
        if self.found.is_some() {
            self.seek_group = by;
        } else {
            self.manner.group = by;
            self.keep_way();
        }
        self.again();
    }
    /// The same things in another order.
    fn again(&mut self) {
        let (v, busy) = (self.entries.clone(), self.busy);
        self.listed(v);
        self.busy = busy;
        self.keep();
    }
    /// What one may want to sort by here.
    fn orders(&self) -> Vec<By> {
        let mut v = vec![By::Name, By::Date, By::Kind, By::Size];
        for (by, _) in self.table().wanted() {
            if !v.contains(&by) {
                v.push(by);
            }
        }
        v
    }
    pub fn sort_menu(&mut self, all: bool, at: Option<(i32, i32)>) {
        let now = self.order().0;
        let few = self.orders();
        let row = |b: By| {
            let mark = now.filter(|n| n.0 == b).map(|n| if n.1 { g::DOWN } else { g::UP });
            Item::Row { glyph: mark, pic: None, label: self.column(b).into(), key: "", act: Act::Sort(b) }
        };
        let mut m: Vec<Item> = if all { By::ALL.into_iter().filter(|b| !few.contains(b)).map(row).collect() } else { few.iter().map(|b| row(*b)).collect() };
        if !all {
            if *self.trail.here() != Place::Bin {
                m.push(Item::row(g::MORE, tr("More"), menu::MORE, Act::SortAll));
            }
            if let Some((by, down)) = now {
                // The same once more turns it around.
                let way = |on: bool, label| Item::choice(on, label, if on { Act::None } else { Act::Sort(by) });
                m.extend([Item::Line, way(!down, tr("Ascending")), way(down, tr("Descending"))]);
            }
            m.extend([Item::Line, Item::row(glyph::GROUP, tr("Group by"), menu::MORE, Act::GroupMenu)]);
        }
        self.open_menu(m, at, false);
    }
    pub fn group_menu(&mut self, at: Option<(i32, i32)>) {
        let now = self.order().1;
        let mut m: Vec<Item> = self.orders().into_iter().map(|b| Item::choice(now == Some(b), self.column(b), Act::Group(Some(b)))).collect();
        m.extend([Item::Line, Item::choice(now.is_none(), tr("No groups"), Act::Group(None))]);
        self.open_menu(m, at, false);
    }

    // ---- Columns

    /// The columns there are here. The bin has its own.
    pub fn table(&self) -> Cow<'_, Manner> {
        if *self.trail.here() == Place::Bin {
            Cow::Owned(Manner { shown: Some(self.manner.bin.clone()), ..Default::default() })
        } else {
            Cow::Borrowed(&self.manner)
        }
    }
    pub fn with_table(&mut self, f: impl FnOnce(&mut Manner)) {
        if *self.trail.here() == Place::Bin {
            let mut m = self.table().into_owned();
            f(&mut m);
            self.manner.bin = m.wanted();
        } else {
            f(&mut self.manner);
        }
    }
    pub fn column(&self, by: By) -> &'static str {
        match by {
            By::Name => tr("Name"),
            By::Date if *self.trail.here() == Place::Bin => tr("Date deleted"),
            By::Date => tr("Date modified"),
            By::Kind => tr("Type"),
            By::Size => tr("Size"),
            By::Created => tr("Date created"),
            By::Accessed => tr("Date opened"),
            By::Taken => tr("Date taken"),
            By::Dimensions => tr("Dimensions"),
            By::Length => tr("Length"),
            By::Title => tr("Title"),
            By::Artist => tr("Artists"),
            By::Album => tr("Album"),
            By::Track => tr("Track"),
            By::Author => tr("Authors"),
            By::Tags => tr("Tags"),
            By::Rating => tr("Rating"),
            By::Version => tr("File version"),
            By::Company => tr("Company"),
            By::From => tr("Original location"),
        }
    }
    /// What stands in a column.
    pub fn cell(&self, e: &Entry, by: By) -> String {
        match by {
            By::Name => e.label().into(),
            By::Date => self.when(e.modified),
            By::Kind => e.kind.clone(),
            By::Size if e.folder => String::new(),
            By::Size => super::view::size(e.size),
            By::Created => self.when(e.created),
            By::Accessed => self.when(e.accessed),
            By::From => e.from.clone(),
            By::Taken => e.fact(by).map_or(String::new(), |f| self.when(f.2)),
            _ => e.fact(by).map_or(String::new(), |f| f.1.clone()),
        }
    }
    pub fn column_menu(&mut self, by: Option<By>, at: (i32, i32)) {
        let bin = *self.trail.here() == Place::Bin;
        let on: Vec<By> = self.table().wanted().iter().map(|c| c.0).collect();
        let mut m = vec![];
        if let Some(by) = by.filter(|b| on.contains(b)) {
            m.push(Item::row(glyph::WIDTH, tr("Fit this column"), "", Act::Fit(Some(by))));
        }
        m.push(Item::row(glyph::WIDTH, tr("Fit all columns"), "", Act::Fit(None)));
        if let Some((by, n)) = by.and_then(|b| on.iter().position(|x| *x == b).map(|n| (b, n))) {
            if n > 0 {
                m.push(Item::row(g::BACK, tr("Move to the left"), "", Act::Shift(by, true)));
            }
            if n + 1 < on.len() {
                m.push(Item::row(glyph::FORWARD, tr("Move to the right"), "", Act::Shift(by, false)));
            }
        }
        m.push(Item::Line);
        // Nobody can look into what is in the bin.
        let all = if bin { vec![By::From, By::Date, By::Kind, By::Size] } else { By::ALL[1..].to_vec() };
        m.extend(all.into_iter().map(|b| Item::choice(on.contains(&b), self.column(b), Act::Column(b))));
        self.open_menu(m, Some(at), false);
    }
    pub fn change_columns(&mut self, f: impl FnOnce(&mut Manner)) {
        self.with_table(f);
        self.relay();
        self.look_closer();
        self.keep();
    }
    /// As wide as what is in them.
    pub fn fit(&mut self, one: Option<By>) {
        let wide = |s: &str, size: f32| self.gfx.shared.measure(s, size, 400, None).0.ceil();
        let mut v = vec![];
        for (by, _) in self.table().wanted() {
            if one.is_none_or(|o| o == by) {
                let all = self.entries.iter().take(3000).map(|e| wide(&self.cell(e, by), 12.5)).fold(0.0, f32::max);
                v.push((by, all.max(wide(self.column(by), 12.0) + 18.0).min(420.0) + 18.0));
            }
        }
        self.change_columns(|m| m.widen(&v));
    }

    // ---- What only a look into the files tells

    fn late(&self) -> Vec<By> {
        if self.in_gallery() {
            return PHOTO.into();
        }
        if self.found.is_none() && !matches!(self.trail.here(), Place::Folder(_)) {
            return vec![];
        }
        let (by, group) = self.order();
        let mut v: Vec<By> = vec![];
        if self.view() == View::Details {
            v.extend(self.manner.wanted().iter().map(|c| c.0));
        }
        v.extend(by.map(|b| b.0).into_iter().chain(group));
        v.retain(|b| b.late());
        v.sort_by_key(|b| *b as u8);
        v.dedup();
        v
    }
    pub fn look_closer(&mut self) {
        let wanted = self.late();
        if wanted.is_empty() {
            return;
        }
        if (self.closer.0, &self.closer.1) != (self.turn, &wanted) {
            self.closer = (self.turn, wanted.clone(), HashSet::new());
        }
        let mut v = vec![];
        for e in self.entries.iter().filter(|e| !e.folder) {
            let key = key_of(e);
            if self.known.get(&key).is_none_or(|k| wanted.iter().any(|b| !k.by.contains(b))) && self.closer.2.insert(key.clone()) {
                v.push((key, e.path.clone()));
            }
        }
        if !v.is_empty() {
            work::look(&self.link, &self.turns, self.turn, v, wanted);
        }
    }
    pub fn looked(&mut self, turn: u64, wanted: &[By], v: Vec<(String, inner::Look)>) {
        for (key, l) in v {
            let k = self.known.entry(key).or_default();
            if l.ratio > 0.0 {
                k.ratio = l.ratio;
            }
            k.facts.retain(|f| !wanted.contains(&f.0));
            k.facts.extend(l.facts);
            k.by.retain(|b| !wanted.contains(b));
            k.by.extend(wanted);
        }
        if turn == self.turn && !self.late().is_empty() {
            self.again();
        }
    }
    /// The picture itself knows its shape best where Windows does not say.
    pub fn shaped(&mut self, key: &str, ratio: f32) {
        let Some(k) = self.known.get_mut(key).filter(|k| k.ratio == 0.0) else { return };
        k.ratio = ratio;
        if self.in_gallery() {
            self.after(super::Tick::Shape, 200);
        }
    }
    fn album() -> std::path::PathBuf {
        util::data_dir().join("gallery.json")
    }
    /// So that the gallery is right at once the next time.
    pub fn keep_album(&self) {
        if self.album_read {
            let v: HashMap<&String, &Known> = self.known.iter().filter(|k| PHOTO.iter().all(|b| k.1.by.contains(b))).take(50_000).collect();
            let _ = store::save(&Self::album(), &v);
        }
    }
    pub fn read_album(&mut self) {
        if !std::mem::replace(&mut self.album_read, true) {
            let old: HashMap<String, Known> = store::load(&Self::album());
            self.known.extend(old);
        }
    }

    // ---- The gallery

    /// The folders it shows.
    pub fn albums(&self) -> Vec<String> {
        if self.manner.albums.is_empty() {
            vec![folder::pictures()]
        } else {
            self.manner.albums.clone()
        }
    }
    /// Those of them that are looked at now.
    pub fn open_albums(&self) -> Vec<String> {
        self.album.clone().map_or_else(|| self.albums(), |a| vec![a])
    }
    pub fn album_menu(&mut self, at: Option<(i32, i32)>) {
        let all = self.albums();
        let name = |p: &str| self.places.known.iter().find(|k| files::same(&k.0, p)).map_or_else(|| files::last(p).to_string(), |k| k.1.clone());
        let mut m = vec![Item::choice(self.album.is_none(), tr("All folders"), Act::Album(None))];
        m.extend(all.iter().map(|p| Item::choice(self.album.as_ref() == Some(p), &name(p), Act::Album(Some(p.clone())))));
        m.extend([Item::Line, Item::row(g::ADD, tr("Add a folder"), "", Act::AddAlbum)]);
        if let Some(p) = self.album.clone().filter(|_| all.len() > 1) {
            m.push(Item::row(g::CLOSE, tr("Leave this folder out"), "", Act::DropAlbum(p)));
        }
        self.open_menu(m, at, false);
    }
    pub fn set_albums(&mut self, v: Vec<String>) {
        self.manner.albums = v;
        self.album = None;
        self.keep();
        if self.in_gallery() {
            self.moved();
        }
    }
    /// How far the button of the slider is: 0 to 1.
    pub fn photo_part(&self) -> f32 {
        ((self.manner.photo - LOW) / (HIGH - LOW)).clamp(0.0, 1.0)
    }
    pub fn set_photo(&mut self, part: f32) {
        let to = (LOW + part.clamp(0.0, 1.0) * (HIGH - LOW)).round();
        if to != self.manner.photo {
            self.manner.photo = to;
            self.relay();
        }
    }

    // ---- Boxes to tick

    /// How far the names of a table are from its left edge.
    pub fn lead(&self) -> f32 {
        48.0 + self.pad()
    }
    pub fn pad(&self) -> f32 {
        if self.habits.boxes {
            24.0
        } else {
            0.0
        }
    }
    /// The box of a thing that takes up this much.
    pub fn tick_box(&self, r: Rect) -> Option<Rect> {
        match self.view() {
            View::Photos => Some(rect(r.x + 8.0, r.y + 8.0, 20.0, 20.0)),
            _ if !self.habits.boxes => None,
            View::Details | View::List | View::Small => Some(rect(r.x + 9.0, r.cy() - 9.0, 18.0, 18.0)),
            View::Tiles => Some(rect(r.right() - 26.0, r.y + 7.0, 18.0, 18.0)),
            View::Content => Some(rect(r.x + 9.0, r.cy() - 9.0, 18.0, 18.0)),
            _ => Some(rect(r.x + 6.0, r.y + 6.0, 20.0, 20.0)),
        }
    }
    pub fn on_tick(&self, i: usize, x: f32, y: f32) -> bool {
        let (x, y) = self.inside(x, y);
        self.tick_box(self.sheet.rect(i)).is_some_and(|b| b.inset(-5.0, -5.0).contains(x, y))
    }
    pub fn set_habits(&mut self, now: Habits) {
        let was = self.habits;
        places::set_habits(was, now);
        self.habits = now;
        if (was.hidden, was.system, was.endings) != (now.hidden, now.system, now.endings) {
            self.tree.clear();
            if self.found.is_some() {
                return self.look_again();
            }
            self.forget();
            self.ask();
        }
        self.paints += 1;
        self.relay();
    }

    // ---- Looking for something

    pub fn look_for(&mut self) {
        self.look(false);
    }
    pub fn look_again(&mut self) {
        self.look(true);
    }
    fn look(&mut self, again: bool) {
        let typed = self.edit.as_ref().filter(|e| e.what == What::Search).map(|e| e.t.text.trim().to_string());
        let Some(q) = typed.or_else(|| self.found.clone()) else { return };
        let sieve = self.sieve;
        let Some(dirs) = self.reached() else { return };
        let empty = q.is_empty() && !sieve.any();
        if !again && self.looked_for == (!empty).then(|| (q.clone(), sieve)) {
            return;
        }
        self.turn += 1;
        self.turns.store(self.turn, SeqCst);
        self.chosen = Chosen::default();
        self.forget();
        self.trouble = None;
        self.busy = true;
        self.scroll_to(0.0, false);
        if empty {
            (self.found, self.looked_for) = (None, None);
            // Back to what is in the folder; the field stays.
            self.look_out();
            self.ask();
        } else {
            self.found = Some(q.clone());
            self.looked_for = Some((q.clone(), sieve));
            let clock = self.clock();
            let quest = folder::Quest { dirs, ask: ask::parse(&q, clock), query: q, sieve, today: clock.today, first: clock.first, habits: self.habits };
            work::search(&self.link, &self.turns, self.turn, quest);
        }
        self.relay();
    }
    /// The folders a search goes through.
    fn reached(&self) -> Option<Vec<String>> {
        // From the start page through everything of one's own, from the disks through all of them.
        let disks = || self.places.disks.iter().map(|d| d.0.clone()).collect();
        Some(match self.trail.here() {
            Place::Bin => return None,
            _ if self.sieve.reach == Reach::Everywhere => disks(),
            Place::Folder(dir) => vec![dir.clone()],
            Place::Home => vec![folder::profile()],
            Place::Pc => disks(),
            Place::Gallery => self.open_albums(),
            Place::Net => return None,
        })
    }
    fn first_day(&self) -> usize {
        self.cfg.general.week.first(smooth_platform::util::first_day())
    }
    fn clock(&self) -> Clock {
        Clock { today: self.today(), first: self.first_day(), month_first: folder::month_first() }
    }
    /// Keep what is being looked for, in a file of the kind Windows has for it.
    pub fn save_search(&mut self) {
        let (Some((query, sieve)), Some(dirs)) = (self.looked_for.clone(), self.reached()) else { return };
        let clock = self.clock();
        let mut asks = match ask::parse(&query, clock) {
            Some(a) => vec![a],
            None if query.contains(['*', '?']) => vec![Ask::Text(Key::Name, How::Is, query.clone())],
            None => query.split_whitespace().map(|w| Ask::Word(w.into())).collect(),
        };
        asks.extend(Ask::of(&sieve, clock));
        let xml = saved::write(&Saved { query: query.clone(), sieve, place: self.trail.here().path().into() }, &asks, &dirs, &util::to_utc);
        // What cannot be in a name is left out.
        let name: String = query.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = if name.is_empty() { sieve.kin.map_or(tr("Search"), kin).to_string() } else { name };
        let (link, win) = (self.link.clone(), self.win);
        fileop::alone(move || {
            let Some(p) = fileop::choose_file(win, &folder::searches(), &name, "search-ms", tr("Saved search")) else { return };
            link.send(match std::fs::write(&p, xml) {
                Ok(()) => work::Msg::Error(tr("Search saved").into()),
                Err(e) => work::Msg::Error(e.to_string()),
            });
        });
    }
    /// Whether it is one we understand. Windows opens the others.
    pub fn open_search(&mut self, path: &str) -> bool {
        let Some(s) = read_search(path) else { return false };
        self.go(Place::of(&s.place));
        self.forget_search();
        self.sieve = s.sieve;
        self.start_edit(What::Search, super::TextBox::new(&s.query));
        self.look_for();
        self.stop_edit(false);
        true
    }
    pub fn sift(&mut self, f: impl FnOnce(&mut Sieve)) {
        f(&mut self.sieve);
        if self.found.is_none() && !self.sieve.any() {
            // It counts as soon as there is something to look for.
            return self.relay();
        }
        self.look_for();
        self.relay();
    }
    pub fn forget_search(&mut self) {
        self.sieve = Sieve::default();
        (self.seek_by, self.seek_group, self.looked_for) = (None, None, None);
    }
    pub fn sieve_menu(&mut self, a: &Act, at: Option<(i32, i32)>) {
        let s = self.sieve;
        let mut m = vec![];
        match a {
            Act::KinMenu => {
                m.push(Item::choice(s.kin.is_none(), tr("Any type"), Act::Kin(None)));
                m.extend(Kin::ALL.map(|k| Item::choice(s.kin == Some(k), kin(k), Act::Kin(Some(k)))));
            }
            Act::WhenMenu => {
                self.days_at = at.unwrap_or_default();
                m.push(Item::choice(s.when.is_none(), tr("Any time"), Act::When(None)));
                m.extend(When::ALL.map(|w| Item::choice(s.when == Some(w), &when(w), Act::When(Some(w)))));
                m.push(Item::choice(matches!(s.when, Some(When::Between(..))), tr("Choose dates"), Act::Days(self.today(), None)));
            }
            Act::BigMenu => {
                m.push(Item::choice(s.big.is_none(), tr("Any size"), Act::Big(None)));
                // Up to and including.
                let ends: [u64; 7] = [0, 16 << 10, 1 << 20, 128 << 20, 1 << 30, 4 << 30, 0];
                m.extend(Big::ALL.into_iter().enumerate().map(|(n, b)| {
                    let range = match b {
                        Big::Empty => ui::bytes(0),
                        Big::Giant => format!("> {}", ui::bytes(ends[5])),
                        _ => format!("{} \u{2013} {}", ui::bytes(ends[n - 1]), ui::bytes(ends[n])),
                    };
                    Item::choice(s.big == Some(b), &format!("{}  ({range})", b.label()), Act::Big(Some(b)))
                }));
            }
            _ => {
                m.extend([Reach::Below, Reach::Here, Reach::Everywhere].map(|r| Item::choice(s.reach == r, reach(r), Act::Reach(r))));
                m.extend([Item::Line, Item::choice(s.contents, tr("File contents"), Act::Contents(!s.contents)), Item::choice(s.packed, tr("Inside archives"), Act::Packed(!s.packed))]);
            }
        }
        self.open_menu(m, at, false);
    }
    /// A month to choose a first day in, and then a last one.
    pub fn days_menu(&mut self, month: Date, from: Option<Date>) {
        let first = Date::new(month.y, month.m, 1);
        let week = self.first_day();
        let (today, start) = (self.today(), first.week_start(week));
        let on = match (from, self.sieve.when) {
            (Some(d), _) => Some((d, d)),
            (None, Some(w)) => Some(w.days(today, week)),
            _ => None,
        };
        let mut m = vec![
            Item::Head(smooth_core::i18n::month_year(first), Act::Days(first.add_months(-1), from), Act::Days(first.add_months(1), from)),
            Item::Words((0..7).map(|n| smooth_core::i18n::weekday_short(start.add(n).weekday()).into()).collect()),
        ];
        let weeks = (first.days() - start.days() + first.month_len() as i64 + 6) / 7;
        m.extend((0..weeks).map(|w| {
            Item::Cells(
                (0..7)
                    .map(|n| {
                        let d = start.add(w * 7 + n);
                        let look = match on {
                            Some((a, b)) if d == a || d == b => menu::Look::On,
                            Some((a, b)) if d > a && d < b => menu::Look::Between,
                            _ if d == today => menu::Look::Today,
                            _ if d.m != first.m => menu::Look::Faint,
                            _ => menu::Look::Plain,
                        };
                        (d.d.to_string(), Act::Day(from, d), look)
                    })
                    .collect(),
            )
        }));
        m.extend([Item::Line, Item::row(g::CALENDAR, if from.is_none() { tr("Choose the first day") } else { tr("Choose the last day") }, "", Act::Days(month, from))]);
        self.open_menu(m, Some(self.days_at), false);
    }
    pub fn recent_menu(&mut self, at: Option<(i32, i32)>) {
        let mut m: Vec<Item> = kept().into_iter().map(|p| Item::row(g::SEARCH, name_of(&p), "", Act::OpenSeek(p.clone()))).collect();
        if !self.manner.searches.is_empty() {
            if !m.is_empty() {
                m.push(Item::Line);
            }
            m.extend(self.manner.searches.iter().map(|s| Item::row(g::CLOCK, s, "", Act::Seek(s.clone()))));
            m.extend([Item::Line, Item::row(g::DELETE, tr("Forget these"), "", Act::ForgetSeeks)]);
        }
        self.open_menu(m, at, false);
    }

    // ---- The row above the list

    fn wide(&self, s: &str) -> f32 {
        self.gfx.shared.measure(s, NAME, 600, None).0.ceil()
    }
    fn plain(r: Rect, act: Act, label: &str) -> Spot {
        Spot { r, act, label: label.into(), radius: 9.0, on: false, alive: true, glyph: None, text: false, arrow: false, dent: 0.0, pill: 0 }
    }
    /// A button that opens a menu. `off`: it says what was chosen, and a cross takes that back.
    fn pill(&self, v: &mut Vec<Spot>, x: f32, label: &str, act: Act, off: Option<Act>) -> f32 {
        let r = rect(x, HEAD + 5.0, self.wide(label) + 40.0, PILL);
        let on = off.is_some();
        if let Some(off) = off {
            v.push(Spot { glyph: Some(g::CLOSE), radius: 12.0, pill: 3, ..Self::plain(rect(r.right() - 27.0, r.y + 2.0, 24.0, 24.0), off, tr("Take this filter off")) });
        }
        v.push(Spot { radius: PILL / 2.0, text: true, arrow: !on, pill: 1 + on as u8, ..Self::plain(r, act, label) });
        r.right() + 7.0
    }
    fn small(&self, v: &mut Vec<Spot>, right: f32, act: Act, glyph: char, label: &str) -> f32 {
        v.push(Spot { glyph: Some(glyph), ..Self::plain(rect(right - 32.0, HEAD + 3.0, 32.0, 32.0), act, label) });
        right - 33.0
    }
    /// What to look for, while something is being looked for.
    pub fn pills(&mut self, v: &mut Vec<Spot>) {
        let s = self.sieve;
        let mut x = MARGIN + self.side_w + 20.0;
        x = self.pill(v, x, s.kin.map_or(tr("Type"), kin), Act::KinMenu, s.kin.map(|_| Act::Kin(None)));
        x = self.pill(v, x, &s.when.map_or(tr("Date").into(), when), Act::WhenMenu, s.when.map(|_| Act::When(None)));
        x = self.pill(v, x, s.big.map_or(tr("Size"), Big::label), Act::BigMenu, s.big.map(|_| Act::Big(None)));
        let place = match s {
            Sieve { reach: Reach::Below, contents: true, .. } => tr("File contents"),
            Sieve { reach: Reach::Below, packed: true, .. } => tr("Inside archives"),
            Sieve { reach: Reach::Below, .. } => tr("Where"),
            _ => reach(s.reach),
        };
        let changed = s.reach != Reach::Below || s.contents || s.packed;
        x = self.pill(v, x, place, Act::ReachMenu, changed.then_some(Act::Reach(Reach::Below)));
        let mut right = self.unit().0 - 14.0;
        self.count = None;
        if self.found.is_some() && (!self.busy || !self.entries.is_empty()) {
            let t = tr("{} found").replace("{}", &self.entries.len().to_string());
            let w = self.gfx.shared.measure(&t, 12.5, 400, None).0.ceil() + 4.0;
            if right - w > x {
                self.count = Some((t, rect(right - w, HEAD + 5.0, w + 4.0, PILL)));
                right -= w + 10.0;
            }
        }
        let mut more = vec![];
        if self.found.is_some() {
            more.extend([(Act::RestMenu, g::MORE, tr("Menu")), (Act::ViewMenu, super::view::view_glyph(self.view()), tr("View")), (Act::SortMenu, glyph::SORT, tr("Sort by"))]);
        } else if !self.manner.searches.is_empty() || self.kept {
            more.push((Act::Recents, g::CLOCK, tr("Recent searches")));
        }
        for (act, glyph, label) in more {
            if right - 33.0 > x {
                right = self.small(v, right, act, glyph, label);
            }
        }
    }
    pub fn gallery_row(&mut self, v: &mut Vec<Spot>) {
        let mut x = MARGIN + self.side_w + 20.0;
        x = self.pill(v, x, self.manner.photos.map_or(tr("Everything"), |p| if p { tr("Pictures") } else { tr("Videos") }), Act::PhotoMenu, None);
        let folder = self.album.as_ref().map_or(tr("All folders").to_string(), |p| files::last(p).into());
        x = self.pill(v, x, &folder, Act::AlbumMenu, None);
        let right = self.unit().0 - 12.0;
        self.slide = Rect::default();
        self.count = None;
        if right - 180.0 > x {
            let end = self.small(v, right, Act::Bigger(true), g::PICTURE, tr("Bigger pictures"));
            self.slide = rect(end - 122.0, HEAD + 5.0, 120.0, PILL);
            v.push(Spot { radius: 8.0, alive: true, ..Self::plain(self.slide, Act::Size, tr("Size")) });
            let left = self.small(v, end - 128.0, Act::Bigger(false), g::PICTURE, tr("Smaller pictures"));
            if left - 33.0 > x {
                self.small(v, left - 4.0, Act::RestMenu, g::MORE, tr("Menu"));
            }
        }
    }

    // ---- Network and bin

    pub fn restore_all(&mut self) {
        let v: Vec<String> = self.entries.iter().map(|e| e.path.clone()).collect();
        if !v.is_empty() {
            self.work(Job::Restore(v));
        }
    }
    pub fn drives(&self, a: Act) {
        let (link, win) = (self.link.clone(), self.win);
        fileop::alone(move || {
            let r = match a {
                Act::Map => places::map_drive(win),
                Act::Unmap => places::unmap_drive(win),
                Act::UnmapOne(p) => places::unmap(&p),
                _ => return,
            };
            link.send(match r {
                Ok(()) => work::Msg::Drives,
                Err(e) => work::Msg::Error(e.message()),
            });
        });
    }
    pub fn drive_rows() -> [Item; 2] {
        [Item::row(g::ADD, tr("Map network drive"), "", Act::Map), Item::row(g::CLOSE, tr("Disconnect network drive"), "", Act::Unmap)]
    }
}
