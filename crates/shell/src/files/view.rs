//! What the file manager looks like: where everything is, and how it is drawn.
use super::frame::{self, MAP};
use super::work::Want;
use super::{Act, App, Hover, What};
use crate::ui::{self, g, Role, Ui};
use crate::uia;
use smooth_compose::glass::fade;
use smooth_compose::parts::{glide, soft_edges, Caret, Frame};
use smooth_compose::{Align, Bitmap, Gfx, Glass, Layer, Painter, Shape};
use smooth_core::color::Palette;
use smooth_core::files::{self, By, Entry, Place, Sheet, View};
use smooth_core::i18n::{pair, plural, tr};
use smooth_core::{rect, Rect};
use smooth_platform::folder;
use smooth_platform::sight::Sight;
use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

pub const CORNER: f32 = 22.0;
/// Between the edge and the list of places.
pub const MARGIN: f32 = 13.0;
/// Room around the things in the list, for the ring and the highlight.
pub const AIR: f32 = 8.0;
const SOFT: f32 = 14.0;
pub const NAME: f32 = 13.0;
const LINE: f32 = 18.0;
/// In a folder with more than this the heights of the names are not measured but worked out from their letters, as long as
/// those are among the first ones, which look the same beside any other.
const MANY: usize = 3000;
pub const LETTERS: usize = 0x250;
/// The row of tabs with the way below it, the row of buttons, the line at the bottom, a heading in the list.
pub const HEAD: f32 = 86.0;
const BAR: f32 = 42.0;
pub const FOOT: f32 = 30.0;
const TITLE: f32 = 38.0;
/// A day in the gallery.
const DAY: f32 = 46.0;
/// What is known about the chosen thing, at the right.
const PANE: f32 = 282.0;
/// How much of its height shows the inside of a file while the details are below it.
const SHARE: f32 = 0.56;
/// How wide the facts are in the contents.
const FACTS: f32 = 236.0;
/// So many lines of a text are shown beside the list.
const LINES: usize = 6000;

pub mod glyph {
    pub const FORWARD: char = '\u{E72A}';
    pub const UP: char = '\u{E74A}';
    pub const GRID: char = '\u{E8A9}';
    pub const LIST: char = '\u{E8FD}';
    pub const CUT: char = '\u{E8C6}';
    pub const RENAME: char = '\u{E8AC}';
    pub const SHARE: char = '\u{E72D}';
    pub const OPEN: char = '\u{E8E5}';
    pub const OPEN_WITH: char = '\u{E7AC}';
    pub const MOVE: char = '\u{E8DE}';
    pub const NEW_FOLDER: char = '\u{E8F4}';
    pub const UNDO: char = '\u{E7A7}';
    pub const SORT: char = '\u{E8CB}';
    pub const TERMINAL: char = '\u{E756}';
    pub const NEW_WINDOW: char = '\u{E78B}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const SMALLER: char = '\u{E923}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const REDO: char = '\u{E7A6}';
    pub const GROUP: char = '\u{F168}';
    pub const PANE: char = '\u{E90D}';
    pub const PREVIEW: char = '\u{E8FF}';
    pub const ZIP: char = '\u{F012}';
    pub const EJECT: char = '\u{F847}';
    pub const SELECT: char = '\u{E8B3}';
    pub const TILES: char = '\u{F0E2}';
    pub const NEW: char = '\u{E710}';
    pub const WIDTH: char = '\u{E9A6}';
}

/// Something to press outside of the list.
#[derive(Clone, Debug)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    pub label: String,
    pub radius: f32,
    pub on: bool,
    pub alive: bool,
    /// Drawn in it, with the label beside it, and a small arrow for a menu.
    pub glyph: Option<char>,
    pub text: bool,
    pub arrow: bool,
    /// How far a folder in the tree is moved in.
    pub dent: f32,
    /// One of the round buttons above what was found: 1 as it is, 2 when something was chosen, 3 the cross in it.
    pub pill: u8,
}
impl Spot {
    /// Says its name when the pointer rests on it, because it does not show it.
    pub fn quiet(&self) -> bool {
        !self.text && (self.glyph.is_some() && !matches!(self.act, Act::Minimize | Act::Maximize | Act::Close | Act::Unfold(_)) || matches!(self.act, Act::Tab(_)) && self.r.w < 50.0)
    }
}

struct Row {
    layer: Layer,
    look: u64,
    edge: (f32, f32),
}

pub struct Scene {
    pub glass: Glass,
    here: Frame,
    glow: Frame,
    focus: Frame,
    top: Layer,
    side: Layer,
    head: Layer,
    view: ContainerVisual,
    clip: InsetClip,
    pub scroller: ContainerVisual,
    hover: Frame,
    drop: Frame,
    rows: HashMap<usize, Row>,
    rows_box: ContainerVisual,
    pub band: Frame,
    bar: Frame,
    empty: Layer,
    toast: Layer,
    foot: Layer,
    pane: Layer,
    tip: Layer,
    /// A question above everything else.
    ask: Layer,
    pub field: ContainerVisual,
    field_layer: Layer,
    caret: Caret,
}

impl Scene {
    pub fn new(gfx: &Rc<Gfx>, pal: &Palette, size: (f32, f32), k: f32) -> Result<Scene> {
        let glass = Glass::new(gfx, size)?;
        let c = &gfx.compositor;
        // Bigger than any screen, so that it never has to follow the window.
        let all = (16000.0, 16000.0);
        let frame = |line: f32, col| Frame::new(gfx, all, line * k, col);
        let (view, scroller, rows_box, field) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let clip = c.CreateInsetClip()?;
        view.SetClip(&clip)?;
        let s = Scene {
            glass,
            here: frame(0.0, pal.raised)?,
            glow: frame(0.0, pal.glow)?,
            focus: frame(2.0, pal.accent)?,
            top: gfx.layer()?,
            side: gfx.layer()?,
            head: gfx.layer()?,
            hover: frame(0.0, pal.glow)?,
            drop: frame(2.5, pal.accent)?,
            band: frame(0.0, pal.accent.alpha(0.22))?,
            bar: frame(0.0, pal.text.alpha(0.28))?,
            rows: HashMap::new(),
            empty: gfx.layer()?,
            toast: gfx.layer()?,
            foot: gfx.layer()?,
            pane: gfx.layer()?,
            tip: gfx.layer()?,
            ask: gfx.layer()?,
            field_layer: gfx.layer()?,
            caret: Caret::new(gfx, pal.accent)?,
            view,
            clip,
            scroller,
            rows_box,
            field,
        };
        let on = |to: &ContainerVisual, v: &dyn Fn() -> Result<Visual>| -> Result<()> { to.Children()?.InsertAtTop(&v()?) };
        on(&s.field, &|| s.field_layer.visual.cast())?;
        on(&s.field, &|| s.caret.visual.cast())?;
        on(&s.scroller, &|| s.hover.visual.cast())?;
        on(&s.scroller, &|| s.rows_box.cast())?;
        on(&s.scroller, &|| s.drop.visual.cast())?;
        on(&s.scroller, &|| s.band.visual.cast())?;
        on(&s.view, &|| s.empty.visual.cast())?;
        on(&s.view, &|| s.scroller.cast())?;
        for v in [
            s.here.visual.cast::<Visual>()?,
            s.glow.visual.cast()?,
            s.view.cast()?,
            s.head.visual.cast()?,
            s.top.visual.cast()?,
            s.side.visual.cast()?,
            s.foot.visual.cast()?,
            s.pane.visual.cast()?,
            s.bar.visual.cast()?,
            s.focus.visual.cast()?,
            s.toast.visual.cast()?,
            s.tip.visual.cast()?,
            s.ask.visual.cast()?,
        ] {
            s.glass.content.Children()?.InsertAtTop(&v)?;
        }
        s.toast.visual.SetOpacity(0.0)?;
        s.tip.visual.SetOpacity(0.0)?;
        Ok(s)
    }
    fn at(v: &impl Interface, x: f32, y: f32, k: f32) -> Result<()> {
        glide(v, (x * k).round(), (y * k).round(), None)
    }
}

/// Could the name take more than one line? A guess that errs on the safe side and costs nothing.
fn short(s: &str, w: f32) -> bool {
    let em: f32 = s
        .chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | 'I' | '.' | ',' | '\'' | ' ' | '-' | '(' | ')' => 0.42,
            'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.0,
            'a'..='z' | '0'..='9' => 0.63,
            'A'..='Z' => 0.78,
            _ if c.is_ascii() => 0.72,
            _ => 1.1,
        })
        .sum();
    em * NAME < w
}

/// Long words may be broken anywhere, best after a mark. Otherwise a name like `IMG_2026_final_v2` would be cut off.
fn breakable(s: &str) -> Cow<'_, str> {
    use files::{breaks_after, LONG_WORD};
    if s.split_whitespace().all(|w| w.chars().count() <= LONG_WORD) {
        return Cow::Borrowed(s);
    }
    let mut out = String::new();
    for part in s.split_inclusive(breaks_after) {
        let long = part.chars().count() > LONG_WORD;
        for c in part.chars() {
            out.push(c);
            if long {
                out.push('\u{200B}');
            }
        }
        out.push('\u{200B}');
    }
    Cow::Owned(out)
}
/// The arrow that opens a branch of the tree. It comes before the row it is in, because it is pressed instead.
fn fold(v: &mut Vec<Spot>, row: Rect, path: &str, open: bool, name: &str) {
    let r = rect(row.right() - 31.0, row.y + (row.h - 24.0) / 2.0, 24.0, 24.0);
    v.push(Spot {
        r,
        act: Act::Unfold(path.into()),
        label: name.into(),
        radius: 7.0,
        on: false,
        alive: true,
        glyph: Some(if open { g::DOWN } else { g::RIGHT }),
        text: false,
        arrow: false,
        dent: 0.0,
        pill: 0,
    });
}
/// Small ones are rounded up: only what is empty has nothing.
pub fn size(n: u64) -> String {
    ui::bytes(if n < 1_000_000 { n.div_ceil(1024) * 1024 } else { n })
}
pub fn view_glyph(v: View) -> char {
    match v {
        View::Details | View::List | View::Small | View::Content => glyph::LIST,
        View::Tiles => glyph::TILES,
        _ => glyph::GRID,
    }
}
/// The keys that do the same.
fn key_of(a: &Act) -> &'static str {
    match a {
        Act::Back => "Alt+\u{2190}",
        Act::Forward => "Alt+\u{2192}",
        Act::Up => "Alt+\u{2191}",
        Act::Refresh => "F5",
        Act::NewTab => "Ctrl+T",
        Act::CloseTab(_) => "Ctrl+W",
        Act::Cut => "Ctrl+X",
        Act::Copy => "Ctrl+C",
        Act::Paste => "Ctrl+V",
        Act::Rename => "F2",
        Act::Delete => "Del",
        Act::Pane => "Alt+Shift+P",
        Act::Preview => "Alt+P",
        Act::Unseek => "Esc",
        _ => "",
    }
}
/// Something that is likely to have a picture in it.
fn visual(e: &Entry) -> bool {
    !e.folder
        && matches!(
            e.ext().as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "jfif"
                | "bmp"
                | "gif"
                | "tif"
                | "tiff"
                | "webp"
                | "heic"
                | "heif"
                | "avif"
                | "svg"
                | "psd"
                | "dds"
                | "raw"
                | "cr2"
                | "nef"
                | "arw"
                | "dng"
                | "mp4"
                | "mkv"
                | "mov"
                | "avi"
                | "wmv"
                | "webm"
                | "m4v"
                | "mpg"
                | "mpeg"
                | "pdf"
        )
}

fn picture(p: &Painter, b: &Bitmap, a: Rect, inside: bool, shade: f32, air: f32) {
    if inside && b.w.min(b.h) >= 90 {
        p.image(b, a, 11.0, shade);
    } else {
        // Small ones are not blown up.
        let (w, h) = (b.w as f32 / p.scale, b.h as f32 / p.scale);
        let r = a.inset(air, air);
        p.image_fit(b, if w < r.w && h < r.h { a.center(w, h) } else { r }, shade);
    }
}

/// What the details say in words, as much of it as there is room for.
fn write_about(p: &Painter, pal: &Palette, a: Rect, (name, kind, facts): &(String, String, Vec<(String, String)>)) {
    let (x, room, bottom) = (a.x, a.w, a.bottom());
    let mut at = a.y;
    let wrapped = |size, weight, col, align| smooth_compose::TextStyle { wrap: true, ..Ui::style(size, weight, col, align) };
    let t = breakable(name);
    let high = p.height(&t, 15.0, 600, room);
    p.text(&t, rect(x, at, room, high + 1.0), wrapped(15.0, 600, pal.text, Align::Left));
    at += high + 2.0;
    if !kind.is_empty() {
        let high = p.height(kind, 12.5, 400, room);
        p.text(kind, rect(x, at, room, high + 1.0), wrapped(12.5, 400, pal.dim, Align::Left));
        at += high;
    }
    at += 12.0;
    let half = (room * 0.42).round();
    for (name, value) in facts {
        let (l, v) = (breakable(name), breakable(value));
        let high = p.height(&l, 12.0, 400, half - 8.0).max(p.height(&v, 12.0, 400, room - half));
        // Only what is there as a whole.
        if at + high > bottom {
            break;
        }
        p.text(&l, rect(x, at, half - 8.0, high + 1.0), wrapped(12.0, 400, pal.dim, Align::Left));
        p.text(&v, rect(x + half, at, room - half, high + 1.0), wrapped(12.0, 400, pal.text, Align::Left));
        at += high + 7.0;
    }
}
fn draw_tick(p: &Painter, pal: &Palette, r: Rect, on: bool) {
    if on {
        p.fill(r, 6.0, pal.accent);
        p.icon(g::CHECK, r, 11.0, pal.on_accent);
    } else {
        p.fill(r, 6.0, pal.solid.alpha(0.55));
        p.stroke(r.inset(0.6, 0.6), 5.4, 1.2, pal.text.alpha(0.6));
    }
}

impl App {
    pub fn name_height(&self, s: &str, w: f32) -> f32 {
        if short(s, w) {
            return LINE;
        }
        if self.entries.len() > MANY && s.chars().all(|c| (c as usize) < LETTERS) {
            return self.rough_height(s, w);
        }
        self.exact_height(s, w)
    }
    fn exact_height(&self, s: &str, w: f32) -> f32 {
        if short(s, w) {
            return LINE;
        }
        let key = (s.to_string(), w.to_bits());
        if let Some(h) = self.heights.borrow().get(&key) {
            return *h;
        }
        let h = self.gfx.shared.measure(&breakable(s), NAME, 600, Some(w)).1.ceil().max(LINE);
        let mut all = self.heights.borrow_mut();
        // More than there are in the folder, or it would begin anew each time.
        if all.len() > 20_000.max(3 * self.entries.len()) {
            all.clear();
        }
        all.insert(key, h);
        h
    }
    /// Nearly the same without asking Windows about the whole name, only once about each letter.
    fn rough_height(&self, s: &str, w: f32) -> f32 {
        let mut all = self.letters.borrow_mut();
        let mut size = |c: char| -> (f32, f32) { *all[c as usize].get_or_insert_with(|| self.gfx.shared.measure(c.encode_utf8(&mut [0; 4]), NAME, 600, None)) };
        let high = size('x').1;
        s.chars().for_each(|c| {
            size(c);
        });
        // Rather a little too much room than a line that is cut off.
        let lines = files::lines_in(s, w - 2.0, |c| all[c as usize].map_or(0.0, |l| l.0));
        (lines as f32 * high).ceil().max(LINE)
    }
    /// The start page and the disks always look the same; what was found needs room for where it is.
    pub fn view(&self) -> View {
        match self.trail.here() {
            _ if self.found.is_some() => self.manner.sought.unwrap_or(View::Details),
            Place::Gallery => View::Photos,
            Place::Home | Place::Pc | Place::Net => View::Tiles,
            _ => self.manner.view(),
        }
    }
    /// Can it be shown and sorted in other ways?
    pub fn free(&self) -> bool {
        self.found.is_some() || matches!(self.trail.here(), Place::Folder(_) | Place::Bin)
    }
    pub fn unit(&self) -> (f32, f32) {
        (self.size.0 as f32 / self.k, self.size.1 as f32 / self.k)
    }
    fn side_width(&self) -> f32 {
        let p = &self.places;
        let all = p.home.iter().chain(&p.disks).map(|p| p.1.as_str()).chain([p.bin.as_str(), p.pc.as_str(), p.home_name.as_str(), p.net.as_str(), p.gallery.as_str()]);
        let w = all.map(|s| self.gfx.shared.measure(s, NAME, 600, None).0).fold(0.0, f32::max);
        (w.ceil() + 44.0 + 34.0).clamp(168.0, 250.0)
    }
    /// There is only room for it beside a list that is wide enough.
    pub fn pane_width(&self) -> f32 {
        if self.folded() {
            return 0.0;
        }
        let room = self.unit().0 - self.side_w;
        if room - PANE > 330.0 && self.manner.preview {
            // To look inside of something takes more room.
            (room * 0.42).min(room - 331.0).clamp(PANE, 620.0).round()
        } else if room - PANE > 330.0 && self.manner.pane {
            PANE
        } else {
            0.0
        }
    }
    /// Where the list is seen, in the window.
    pub fn area(&self) -> Rect {
        let (w, h) = self.unit();
        let x = MARGIN + self.side_w + 20.0 - AIR;
        let table = self.view() == View::Details && !self.entries.is_empty();
        let y = HEAD + BAR + if table { 28.0 } else { 0.0 };
        rect(x, y, (w - x - self.pane_width()).max(1.0), (h - y - self.foot()).max(1.0))
    }
    /// The least width of a cell, the space between two, and how high a picture is where nothing has more to show than an icon.
    fn cells(&self) -> (f32, f32, f32) {
        match self.view() {
            View::Largest => (250.0, 16.0, 150.0),
            View::Large => (148.0, 13.0, 92.0),
            View::Medium => (104.0, 10.0, 62.0),
            View::Small => (164.0, 8.0, 0.0),
            View::List => (210.0, 8.0, 0.0),
            View::Tiles => (236.0, 10.0, 0.0),
            View::Details | View::Photos | View::Content => (0.0, 0.0, 0.0),
        }
    }
    /// How big an icon is.
    fn icon_size(&self) -> f32 {
        match self.view() {
            View::Largest => 118.0,
            View::Large => 72.0,
            View::Medium => 46.0,
            View::Tiles => 40.0,
            View::Details if self.habits.compact => 20.0,
            View::Details => 26.0,
            View::Content => 40.0,
            View::Small => 17.0,
            View::List if self.habits.compact => 17.0,
            View::List => 20.0,
            View::Photos => 48.0,
        }
    }
    /// The height of the picture in a cell.
    fn thumb(&self, cell: f32, tall: bool) -> f32 {
        if tall {
            (cell * 0.795).round()
        } else {
            self.cells().2
        }
    }
    fn picture_height(&self, i: usize, cell: f32) -> f32 {
        self.thumb(cell, self.tall.get(i).copied().unwrap_or(true))
    }
    /// The width of the name in a table, and the columns beside it.
    pub fn columns(&self, w: f32) -> (f32, Vec<(By, f32)>) {
        self.table().table(w - self.lead() - 8.0)
    }
    fn below(&self, e: &Entry) -> Option<String> {
        self.found.as_ref()?;
        let up = files::parent(&e.path)?;
        let Place::Folder(root) = self.trail.here() else { return Some(up) };
        let rest = up.get(root.trim_end_matches('\\').len()..).unwrap_or("").trim_start_matches('\\');
        (!rest.is_empty()).then(|| rest.replace('\\', " \u{203A} "))
    }
    /// The height of a name. Most fit on one line, which is known without asking again for every width.
    fn label_height(&self, i: usize, w: f32) -> f32 {
        let s = self.entries[i].label();
        if self.entries.len() > MANY {
            return self.name_height(s, w);
        }
        let mut all = self.widths.borrow_mut();
        all.resize(self.entries.len(), f32::NAN);
        if all[i].is_nan() {
            all[i] = if short(s, 100.0) { 100.0 } else { self.gfx.shared.measure(s, NAME, 600, None).0 };
        }
        if all[i] < w {
            LINE
        } else {
            // While a window is being resized every width would be a new one. A little less room is never too little.
            self.name_height(s, (w / 8.0).floor() * 8.0)
        }
    }
    /// How high a place at the side is, and how much of that is no text.
    fn side_row(&self) -> f32 {
        if self.habits.compact {
            28.0
        } else {
            36.0
        }
    }
    fn title_height(&self) -> f32 {
        if self.view() == View::Photos {
            DAY
        } else {
            TITLE
        }
    }
    pub fn arrange(&mut self) {
        self.side_w = self.side_width();
        // Whatever is at the top stays there.
        let was = self.scroll.target();
        let first = self.sheet.near(was, was).start;
        let top = (was > 0.0 && !self.sheet.rows.is_empty()).then(|| {
            let row = first.min(self.sheet.rows.len() - 1);
            (self.sheet.items(row).start, was - self.sheet.rows[row].0)
        });
        let a = self.area();
        let w = a.w - 2.0 * AIR - 14.0;
        let n = self.entries.len();
        let view = self.view();
        let heads = files::headings(&self.entries);
        let (groups, title) = if heads.is_empty() { (vec![n], 0.0) } else { (heads.iter().map(|h| h.1).collect(), self.title_height()) };
        let (tight, pad) = (self.habits.compact, self.pad());
        self.heads = heads;
        let (least, gap, _) = self.cells();
        self.sheet = match view {
            View::Details => {
                let name = self.columns(w).0;
                Sheet::under(&groups, title, w, 0.0, 0.0, 2.0, |i, _| {
                    let e = &self.entries[i];
                    let sub = self.below(e).map_or(0.0, |s| self.name_height(&s, name));
                    (self.label_height(i, name) + sub + if tight { 7.0 } else { 16.0 }).max(if tight { 26.0 } else { 36.0 })
                })
            }
            View::Content => Sheet::under(&groups, title, w, 0.0, 0.0, 3.0, |i, _| {
                let e = &self.entries[i];
                let wide = self.content_name(w);
                let more = self.line_below(e).map_or(0.0, |s| self.name_height(&s, wide));
                (self.label_height(i, wide) + more + 20.0).max(62.0)
            }),
            View::List | View::Small => {
                Sheet::under(&groups, title, w, least, gap, 2.0, |i, cell| (self.label_height(i, cell - 48.0 - pad) + if tight { 5.0 } else { 14.0 }).max(if tight { 24.0 } else { 32.0 }))
            }
            View::Photos => Sheet::shaped(&groups, title, w, self.manner.photo, 7.0, |i| Some(self.entries[i].ratio).filter(|r| *r > 0.0).unwrap_or(1.5)),
            View::Tiles => Sheet::under(&groups, title, w, least, gap, 8.0, |i, cell| {
                let e = &self.entries[i];
                let more = if e.space.is_some() { 26.0 } else { self.line_below(e).map_or(0.0, |s| self.name_height(&s, cell - 74.0)) };
                (self.label_height(i, cell - 74.0 - pad) + more + 20.0).max(62.0)
            }),
            _ => {
                // A row of folders does without the room for pictures.
                let cols = Sheet::fits(w, least, gap);
                let mut from = 0;
                self.tall = vec![];
                for many in &groups {
                    for row in self.entries[from..from + many].chunks(cols) {
                        self.tall.extend(vec![row.iter().any(visual); row.len()]);
                    }
                    from += many;
                }
                Sheet::under(&groups, title, w, least, gap, 14.0, |i, cell| self.thumb(cell, self.tall[i]) + 10.0 + self.label_height(i, cell))
            }
        };
        let to = top.map_or(0.0, |(i, by)| self.sheet.rect(i.min(n.saturating_sub(1))).y + by).clamp(0.0, self.most());
        if to != was {
            self.scroll.set(to);
            if let Some(s) = &self.scene {
                let _ = glide(&s.scroller, 0.0, -(to * self.k).round(), None);
            }
        }
        self.spots();
    }
    pub fn total(&self) -> f32 {
        self.sheet.total + AIR + 18.0
    }
    pub fn most(&self) -> f32 {
        (self.total() - self.area().h).max(0.0)
    }
    /// From the window to the list, as it is scrolled now.
    pub fn inside(&self, x: f32, y: f32) -> (f32, f32) {
        let a = self.area();
        (x - a.x - AIR, y - a.y - AIR + self.scroll.value(Instant::now()))
    }

    /// Everything around the list.
    pub fn spots(&mut self) {
        let (w, h) = self.unit();
        let mut v: Vec<Spot> = vec![];
        let picks = self.picker.is_some();
        let spot = |r, act, label: &str, alive| Spot { r, act, label: label.into(), radius: 9.0, on: false, alive, glyph: None, text: false, arrow: false, dent: 0.0, pill: 0 };
        let icon = |r, act, glyph, label: &str, alive| Spot { glyph: Some(glyph), ..spot(r, act, label, alive) };
        let here = self.trail.here().clone();
        // The window.
        let mut x = w - 12.0 - 32.0;
        let size = if self.zoomed { (glyph::SMALLER, tr("Restore")) } else { (glyph::MAXIMIZE, tr("Maximize")) };
        let all = [(Act::Close, glyph::CLOSE, tr("Close")), (Act::Maximize, size.0, size.1), (Act::Minimize, glyph::MINIMIZE, tr("Minimize"))];
        for (act, g, label) in all.into_iter().take(if picks { 1 } else { 3 }) {
            v.push(icon(rect(x, 8.0, 32.0, 32.0), act, g, label, true));
            x -= 32.0;
        }
        // The tabs. With too many, only the one in front keeps its name.
        let room = x - 12.0 - 40.0;
        let names: Vec<String> = (0..self.tabs.len()).map(|n| self.tab_title(n)).collect();
        let wide = |s: &str, close: bool| (self.gfx.shared.measure(s, NAME, 600, None).0.ceil() + 38.0 + if close { 30.0 } else { 14.0 }).clamp(96.0, 236.0);
        let named: Vec<f32> = names.iter().map(|s| wide(s, true) + 4.0).collect();
        let all = named.iter().sum::<f32>() <= room;
        let mut x = 12.0;
        for (n, name) in names.iter().enumerate().filter(|_| !picks) {
            let on = n == self.tab;
            let tw = if all || on { named[n] - 4.0 } else { 34.0 };
            if x + tw > 12.0 + room + 1.0 && !on {
                continue;
            }
            let a = rect(x, 8.0, tw, 32.0);
            if all || on {
                v.push(icon(rect(a.right() - 27.0, 13.0, 22.0, 22.0), Act::CloseTab(n), g::CLOSE, tr("Close tab"), true));
            }
            v.push(Spot { on, radius: 10.0, ..spot(a, Act::Tab(n), name, true) });
            x += tw + 4.0;
        }
        if !picks {
            v.push(icon(rect(x, 8.0, 32.0, 32.0), Act::NewTab, glyph::NEW, tr("New tab"), true));
        }
        // The way.
        let mut steps = [
            (Act::Back, g::BACK, tr("Back"), self.trail.can(false) || self.found.is_some()),
            (Act::Forward, glyph::FORWARD, tr("Forward"), self.trail.can(true)),
            (Act::Up, glyph::UP, tr("Up"), here.up().is_some()),
            (Act::Refresh, g::REFRESH, tr("Refresh"), true),
        ];
        if picks {
            // Here it has the places of Windows: where one was, and the other button behind the lane.
            steps.swap(2, 3);
            steps[2] = (Act::WhereMenu, g::DOWN, tr("Recent"), self.picker.as_ref().is_some_and(|p| p.been()));
        }
        for (n, (act, g, label, alive)) in steps.into_iter().enumerate() {
            v.push(icon(rect(12.0 + n as f32 * 34.0, 47.0, 32.0, 32.0), act, g, label, alive));
        }
        let seek = if here == Place::Bin { 0.0 } else { (w * 0.24).clamp(150.0, 260.0) };
        self.seek = rect(w - 14.0 - seek, 47.0, seek, 32.0);
        let left = 12.0 + 4.0 * 34.0 + 8.0;
        let mut right = if seek > 0.0 { self.seek.x - 8.0 } else { w - 14.0 };
        if picks {
            right -= 36.0;
            v.push(icon(rect(right + 2.0, 47.0, 32.0, 32.0), Act::Refresh, g::REFRESH, tr("Refresh"), true));
        }
        self.lane = rect(left, 47.0, (right - left).max(40.0), 32.0);
        let names: Vec<(String, String)> = match &here {
            Place::Folder(p) => {
                let known: Vec<_> = self.places.known.iter().chain(&self.places.disks).cloned().collect();
                let mut c = files::crumbs(p, &known);
                if let (Some(l), Some(t)) = (c.last_mut(), &self.title) {
                    l.0 = t.clone();
                }
                c
            }
            _ => vec![(self.title.clone().unwrap_or_default(), String::new())],
        };
        let wide = |s: &str| self.gfx.shared.measure(s, NAME, 600, None).0.ceil();
        let sum = |c: &[(String, String)]| c.iter().map(|c| wide(&c.0) + 22.0).sum::<f32>() - 22.0;
        let mut from = 0;
        while from + 1 < names.len() && sum(&names[from..]) + 30.0 + if from > 0 { 44.0 } else { 0.0 } > self.lane.w - 26.0 {
            from += 1;
        }
        self.crumb_icon = rect(left + 11.0, 54.0, 18.0, 18.0);
        let mut x = left + 38.0;
        self.crumbs = vec![];
        if from > 0 {
            let r = rect(x - 4.0, 50.0, 26.0, 26.0);
            v.push(spot(r, Act::CrumbMenu(names[..from].to_vec()), tr("Up"), true));
            self.crumbs.push((String::new(), r));
            x += 44.0;
        }
        let last = names.len() - 1;
        let edge = self.lane.right() - 10.0;
        for (n, (name, path)) in names.into_iter().enumerate().skip(from) {
            let r = rect(x, 46.0, wide(&name).min(edge - x), 34.0);
            let act = if n == last { Act::Path } else { Act::Go(Place::Folder(path)) };
            v.push(Spot { r: r.inset(-7.0, 4.0), radius: 8.0, ..spot(r, act, &name, true) });
            x += r.w + 22.0;
            self.crumbs.push((name, r));
        }
        // The rest of the lane is for typing.
        v.push(Spot { radius: 10.0, ..spot(self.lane, Act::Path, tr("Folder"), true) });
        if seek > 0.0 {
            if self.found.is_some() {
                v.push(icon(rect(self.seek.right() - 29.0, 50.0, 26.0, 26.0), Act::Unseek, g::CLOSE, tr("Stop searching"), true));
            }
            v.push(Spot { radius: 10.0, ..spot(self.seek, Act::Search, tr("Search"), true) });
        }
        if picks {
            self.choosing_spots(&mut v);
        }
        if self.folded() {
        } else if self.seeking() {
            self.pills(&mut v);
        } else if self.in_gallery() {
            self.gallery_row(&mut v);
        } else if !picks {
            self.buttons(&mut v);
        }
        // The line at the bottom.
        let y = h - FOOT + 1.0;
        if picks {
        } else if self.packing.is_some() {
            let x = MARGIN + self.side_w + 20.0 + self.foot_text().1 + 4.0;
            v.push(icon(rect(x, y, 26.0, 26.0), Act::Stop, g::CLOSE, tr("Stop"), true));
        } else if self.free() {
            let on = self.view();
            for (n, (view, g, label)) in [(View::Large, glyph::GRID, tr("Large icons")), (View::Details, glyph::LIST, tr("Details"))].into_iter().enumerate() {
                v.push(Spot { on: on == view, radius: 7.0, ..icon(rect(w - 42.0 - n as f32 * 30.0, y, 26.0, 26.0), Act::View(view), g, label, true) });
            }
        }
        // The places.
        let top = self.side_top();
        let mut y = top + 4.0;
        let mut side = vec![];
        for place in self.side().into_iter().filter(|_| !self.folded()) {
            let Some((to, name, deep, folds)) = place else {
                y += 12.0;
                continue;
            };
            let dent = (deep as f32 * 14.0).min(70.0);
            let high = self.exact_height(&name, self.side_w - 44.0 - 34.0 - dent) + self.side_row() - LINE;
            let a = rect(MARGIN, y, self.side_w, high);
            if let (true, Place::Folder(p)) = (folds, &to) {
                let open = self.tree.contains_key(&p.to_lowercase());
                fold(&mut side, a, p, open, &name);
            }
            side.push(Spot { on: to.is(&here), radius: 11.0, dent, ..spot(a, Act::Go(to), &name, true) });
            y += high + 2.0;
        }
        self.side_total = (y + MARGIN - top).max(self.side_high());
        self.side_scroll = self.side_scroll.clamp(0.0, self.side_total - self.side_high());
        for s in &mut side {
            s.r.y -= self.side_scroll;
        }
        // The columns.
        if self.view() == View::Details && !self.entries.is_empty() && !self.folded() {
            let a = self.area();
            let w = a.w - 2.0 * AIR - 14.0;
            let (name, all) = self.columns(w);
            let x = a.x + AIR + self.lead();
            let y = a.y - 27.0;
            if self.habits.boxes {
                let on = self.chosen.on.len() == self.entries.len();
                v.push(Spot { on, radius: 6.0, ..spot(rect(a.x + AIR + 9.0, y + 3.0, 18.0, 18.0), Act::Whole, tr("Select all"), true) });
            }
            let mut to = x + name;
            for (by, w) in &all {
                v.push(Spot { radius: 3.0, ..spot(rect(to - 4.0, y + 3.0, 7.0, 18.0), Act::Edge(*by), "", true) });
                to += w;
            }
            v.push(Spot { radius: 7.0, ..spot(rect(x - 8.0, y, name, 24.0), Act::Sort(By::Name), tr("Name"), true) });
            let mut to = x + name;
            for (by, w) in all {
                v.push(Spot { radius: 7.0, ..spot(rect(to, y, w - 2.0, 24.0), Act::Sort(by), self.column(by), true) });
                to += w;
            }
        }
        self.question_spots(&mut v);
        self.side_from = v.len();
        v.extend(side);
        self.spots = v;
        self.tell_window();
    }
    /// The row of buttons above the list. They lose their names before they run out of room.
    fn buttons(&self, v: &mut Vec<Spot>) {
        let left = MARGIN + self.side_w + 20.0 - 6.0;
        let right = self.unit().0 - 14.0;
        let y = HEAD + 3.0;
        let c = self.can();
        // What it does, whether it is named, whether a menu opens, and whether something can come of it now. Nothing: a space.
        type Button = Option<(Act, char, &'static str, bool, bool, bool)>;
        let mut all: Vec<Button> = vec![];
        let bin = *self.trail.here() == Place::Bin;
        if bin {
            all.push(Some((Act::EmptyBin, g::DELETE, tr("Empty Recycle Bin"), true, false, !self.entries.is_empty())));
            all.push(Some((Act::RestoreAll, glyph::UNDO, tr("Restore all"), true, false, !self.entries.is_empty())));
            all.push(Some((Act::Restore, glyph::UNDO, tr("Restore"), true, false, c.some)));
            all.push(Some((Act::Delete, g::DELETE, tr("Delete for good"), false, false, c.some)));
        } else {
            all.push(Some((Act::NewMenu, glyph::NEW, tr("New"), true, true, c.make)));
            all.push(None);
            all.extend([
                Some((Act::Cut, glyph::CUT, tr("Cut"), false, false, c.change)),
                Some((Act::Copy, g::COPY, tr("Copy"), false, false, c.copy)),
                Some((Act::Paste, g::PASTE, tr("Paste"), false, false, c.make && c.clip)),
                Some((Act::Rename, glyph::RENAME, tr("Rename"), false, false, c.change)),
                Some((Act::Share, glyph::SHARE, tr("Share"), false, false, c.share)),
                Some((Act::Delete, g::DELETE, tr("Delete"), false, false, c.change)),
            ]);
        }
        all.push(None);
        all.push(Some((Act::SortMenu, glyph::SORT, tr("Sort by"), true, true, self.free())));
        all.push(Some((Act::ViewMenu, view_glyph(self.view()), tr("View"), true, true, true)));
        if c.unpack {
            all.push(Some((Act::Unpack, glyph::ZIP, tr("Extract All"), true, false, true)));
        }
        all.push(Some((Act::RestMenu, g::MORE, tr("Menu"), false, false, true)));
        let wide = |b: &Button, named: bool| match b {
            None => 13.0,
            Some((_, _, l, text, arrow, _)) if *text && named => 45.0 + self.gfx.shared.measure(l, NAME, 400, None).0.ceil() + if *arrow { 18.0 } else { 0.0 },
            Some((.., arrow, _)) => 34.0 + if *arrow { 12.0 } else { 0.0 },
        };
        let mut ends: Vec<Button> = vec![];
        if self.unit().0 - self.side_w - PANE > 330.0 {
            ends.push(Some((Act::Preview, glyph::PREVIEW, tr("Preview"), true, false, true)));
            ends.push(Some((Act::Pane, glyph::PANE, tr("Details"), true, false, true)));
        }
        // What is in the menu of a file as well goes first.
        for spare in [Act::Share, Act::Rename] {
            if all.iter().chain(&ends).map(|b| wide(b, false) + 1.0).sum::<f32>() + 8.0 > right - left {
                all.retain(|b| b.as_ref().is_none_or(|b| b.0 != spare));
            }
        }
        let named = all.iter().chain(&ends).map(|b| wide(b, true) + 1.0).sum::<f32>() + 16.0 <= right - left;
        let mut put = |b: &Button, x: f32| {
            let w = wide(b, named);
            if let Some((act, g, label, text, arrow, alive)) = b {
                let on = *act == Act::Pane && self.manner.pane || *act == Act::Preview && self.manner.preview;
                v.push(Spot {
                    r: rect(x, y, w, 32.0),
                    act: act.clone(),
                    label: label.to_string(),
                    radius: 9.0,
                    on,
                    alive: *alive,
                    glyph: Some(*g),
                    text: *text && named,
                    arrow: *arrow,
                    dent: 0.0,
                    pill: 0,
                });
            }
            w
        };
        let mut x = left;
        for b in &all {
            x += put(b, x) + 1.0;
        }
        let mut x = right;
        for b in ends.iter().rev() {
            x -= wide(b, named);
            put(b, x);
            x -= 2.0;
        }
    }
    /// Windows asks about these while we may be busy.
    fn tell_window(&self) {
        let k = self.k;
        let main = self.win;
        let a = self.area();
        let mut drops: Vec<(Rect, String)> = vec![];
        for s in &self.spots {
            match &s.act {
                Act::Go(Place::Folder(p)) => drops.push((s.r.scale(k), p.clone())),
                Act::Tab(n) => {
                    if let Place::Folder(p) = self.tab_place(*n) {
                        drops.push((s.r.scale(k), p.clone()));
                    }
                }
                _ => {}
            }
        }
        let (_, top) = self.inside(a.x, a.y);
        for r in self.sheet.near(top, top + a.h) {
            for i in self.sheet.items(r) {
                let e = &self.entries[i];
                let r = self.sheet.rect(i).offset(a.x + AIR, a.y - top);
                if e.folder && r.bottom() > a.y && *self.trail.here() != Place::Bin {
                    let y = r.y.max(a.y);
                    drops.push((rect(r.x, y, r.w, r.bottom() - y).scale(k), e.path.clone()));
                }
            }
        }
        let solid = self.spots.iter().filter(|s| s.act != Act::Maximize).map(|s| s.r.scale(k)).collect();
        let maximize = self.spots.iter().find(|s| s.act == Act::Maximize).map(|s| s.r.scale(k)).unwrap_or_default();
        let here = match self.trail.here() {
            Place::Folder(p) if self.found.is_none() => Some(p.clone()),
            _ => None,
        };
        MAP.set(frame::Map { scale: k, main, top: HEAD, solid, maximize, drops, here, ..Default::default() });
    }

    fn icon_of(&self, path: &str, px: f32) -> Option<Rc<Bitmap>> {
        self.pics.get(&self.want_icon(path, px)).and_then(|p| p.0.clone())
    }
    pub fn want_icon(&self, path: &str, px: f32) -> Want {
        Want { key: path.into(), from: path.into(), inside: false, px: (px * self.k).round() as i32, page: None }
    }
    /// The picture of a thing: what is in it, or what stands for its kind.
    fn wants(&self, e: &Entry, px: f32, inside: bool) -> (Option<Want>, Want) {
        let ext = e.ext();
        let own = e.special || matches!(ext.as_str(), "exe" | "lnk" | "url" | "ico" | "cur" | "msc" | "scr" | "cpl" | "appref-ms");
        let mut icon = self.want_icon(&e.path, px);
        if !own {
            icon.key = if e.folder { "*\\".into() } else { format!("*.{ext}") };
        }
        let cell = match self.view() {
            View::Tiles | View::Content => 72.0,
            // In steps, so that the slider does not ask for all of them again and again.
            View::Photos => ((self.manner.photo * 1.7 * self.k / 256.0).ceil() * 256.0) / self.k,
            _ => self.sheet.cell * 1.35,
        };
        let cell = (cell * self.k).round().clamp(64.0, 768.0) as i32;
        ((inside && !e.folder).then(|| Want { key: super::seek::key_of(e), from: e.path.clone(), inside: true, px: cell, page: None }), icon)
    }

    pub fn paint(&mut self) -> Result<()> {
        let (w, h) = self.unit();
        let k = self.k;
        let Some(scene) = self.scene.take() else { return Ok(()) };
        let mut s = scene;
        let r = self.paint_all(&mut s, w, h, k);
        self.scene = Some(s);
        r
    }
    fn paint_all(&mut self, s: &mut Scene, w: f32, h: f32, k: f32) -> Result<()> {
        let px = (self.size.0 as f32, self.size.1 as f32);
        s.glass.resize_overlay(px.0, px.1)?;
        s.glass.move_to(Shape { rect: rect(0.0, 0.0, px.0, px.1), radius: if self.zoomed { 0.0 } else { CORNER * k } }, None)?;
        let pal = self.pal;
        let mut asked: Vec<Want> = vec![];
        let can = self.can();
        if can != self.could {
            self.could = can;
            self.spots();
            (self.stale.top, self.stale.foot, self.stale.pane, self.stale.head) = (true, true, true, true);
        }
        let tabs: Vec<Want> = (0..self.tabs.len()).map(|n| self.want_icon(self.tab_place(n).path(), 18.0)).collect();
        // The rows at the top.
        if std::mem::take(&mut self.stale.top) {
            let icons: Vec<_> = tabs.iter().map(|w| self.pics.get(w).and_then(|p| p.0.clone())).collect();
            let what = self.edit.as_ref().map(|e| e.what);
            s.top.paint(w, HEAD + BAR, k, |p| {
                let faint = pal.faint.alpha(pal.faint.a * 0.6);
                if let Some(c) = &self.picker {
                    p.icon(c.glyph(), rect(14.0, 9.0, 28.0, 32.0), 15.0, pal.text);
                    p.text(c.title(), rect(50.0, 9.0, w - 110.0, 32.0), Ui::style(13.5, 600, pal.text, Align::Left));
                }
                // Where one can type.
                p.fill(self.lane, 10.0, pal.raised.alpha(pal.raised.a * 0.55));
                if self.seek.w > 0.0 {
                    p.fill(self.seek, 10.0, pal.raised.alpha(pal.raised.a * 0.55));
                    if what != Some(What::Search) {
                        p.icon(g::SEARCH, rect(self.seek.x + 6.0, self.seek.y, 26.0, self.seek.h), 13.0, pal.dim);
                        let (said, col) = match &self.found {
                            Some(q) => (q.as_str(), pal.text),
                            None => (tr("Search"), pal.dim),
                        };
                        let more = if self.found.is_some() { 24.0 } else { 0.0 };
                        let long = p.measure(said, NAME, 400) > self.seek.w - 44.0 - more;
                        p.text(said, rect(self.seek.x + 34.0, self.seek.y, self.seek.w - 42.0 - more, self.seek.h), Ui::style(if long { 10.0 } else { NAME }, 400, col, Align::Left));
                    }
                }
                // The tab in front first: the button that closes it lies on it.
                if let Some(x) = self.spots.iter().find(|x| x.on && matches!(x.act, Act::Tab(_))) {
                    p.fill(x.r, x.radius, pal.raised);
                }
                for x in self.spots[..self.side_from].iter().filter(|x| x.pill == 1 || x.pill == 2) {
                    let on = x.pill == 2;
                    p.fill(x.r, x.radius, if on { pal.accent } else { pal.raised });
                    p.text(&x.label, rect(x.r.x + 13.0, x.r.y, x.r.w - 30.0, x.r.h), Ui::style(NAME, 600, if on { pal.on_accent } else { pal.text }, Align::Left));
                    if x.arrow {
                        p.icon(g::DOWN, rect(x.r.right() - 25.0, x.r.y + 1.0, 14.0, x.r.h), 8.0, pal.dim);
                    }
                }
                if let Some((t, r)) = self.count.as_ref().filter(|_| self.seeking()) {
                    p.text(t, *r, Ui::style(12.5, 400, pal.dim, Align::Left));
                }
                if self.slide.w > 0.0 && self.in_gallery() && !self.seeking() {
                    let line = rect(self.slide.x, self.slide.cy() - 2.0, self.slide.w, 4.0);
                    let at = line.x + 7.0 + (line.w - 14.0) * self.photo_part();
                    p.fill(line, 2.0, pal.track);
                    p.fill(Rect { w: at - line.x, ..line }, 2.0, pal.accent);
                    p.fill(rect(at - 7.0, line.cy() - 7.0, 14.0, 14.0), 7.0, smooth_core::color::rgb(0xffffff));
                }
                for x in self.spots[..self.side_from].iter().filter(|x| x.pill != 1 && x.pill != 2) {
                    let col = if x.pill == 3 {
                        pal.on_accent
                    } else if x.alive {
                        pal.text
                    } else {
                        faint
                    };
                    if let Act::Tab(n) = x.act {
                        let narrow = x.r.w < 50.0;
                        if let Some(b) = icons.get(n).and_then(|b| b.as_ref()) {
                            p.image_fit(b, if narrow { x.r.center(18.0, 18.0) } else { rect(x.r.x + 11.0, x.r.cy() - 9.0, 18.0, 18.0) }, 1.0);
                        }
                        if !narrow {
                            let a = rect(x.r.x + 37.0, x.r.y, x.r.w - 37.0 - 28.0, x.r.h);
                            let weight = if x.on { 600 } else { 400 };
                            let col = if x.on { pal.text } else { pal.dim };
                            if p.measure(&x.label, NAME, 600) > a.w {
                                // One very long name: smaller, over two lines.
                                let t = breakable(&x.label);
                                let high = p.height(&t, 10.0, weight, a.w).min(a.h);
                                p.text(&t, rect(a.x, a.cy() - high / 2.0, a.w, high + 1.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(10.0, weight, col, Align::Left) });
                            } else {
                                p.text(&x.label, rect(a.x, a.y, a.w + 2.0, a.h), Ui::style(NAME, weight, col, Align::Left));
                            }
                        }
                        continue;
                    }
                    if x.act == Act::Organize {
                        p.text(&x.label, rect(x.r.x + 12.0, x.r.y, x.r.w - 12.0, x.r.h), Ui::style(NAME, 400, col, Align::Left));
                        p.icon(g::DOWN, rect(x.r.right() - 22.0, x.r.y + 1.0, 14.0, x.r.h), 8.0, pal.dim);
                        continue;
                    }
                    let Some(g) = x.glyph.filter(|_| x.r.y < HEAD + BAR) else { continue };
                    if x.on {
                        p.fill(x.r, x.radius, pal.raised);
                    }
                    let size = match x.act {
                        Act::Minimize | Act::Maximize | Act::Close => 10.5,
                        Act::CloseTab(_) | Act::Unseek | Act::WhereMenu => 9.5,
                        Act::Bigger(false) => 12.0,
                        Act::Bigger(true) => 18.0,
                        _ if x.pill == 3 => 9.5,
                        _ => 15.0,
                    };
                    if x.text {
                        p.icon(g, rect(x.r.x + 9.0, x.r.y, 20.0, x.r.h), size, col);
                        p.text(&x.label, rect(x.r.x + 35.0, x.r.y, x.r.w - 36.0, x.r.h), Ui::style(NAME, 400, col, Align::Left));
                    } else {
                        p.icon(g, rect(x.r.x, x.r.y, x.r.w - if x.arrow { 12.0 } else { 0.0 }, x.r.h), size, col);
                    }
                    if x.arrow {
                        p.icon(g::DOWN, rect(x.r.right() - 22.0, x.r.y + 1.0, 14.0, x.r.h), 8.0, if x.alive { pal.dim } else { faint });
                    }
                }
                if what == Some(What::Path) {
                    return;
                }
                match icons.get(self.tab).and_then(|b| b.as_ref()) {
                    Some(b) => p.image_fit(b, self.crumb_icon, 1.0),
                    None => p.icon(g::FOLDER, self.crumb_icon, 15.0, pal.dim),
                }
                let last = self.crumbs.len().saturating_sub(1);
                for (n, (name, r)) in self.crumbs.iter().enumerate() {
                    if name.is_empty() {
                        p.icon(g::MORE, *r, 14.0, pal.dim);
                    } else if self.gfx.shared.measure(name, NAME, 600, None).0 > r.w + 1.0 {
                        p.text(&breakable(name), rect(r.x, r.y, r.w, r.h), smooth_compose::TextStyle { wrap: true, ..Ui::style(10.0, 600, pal.text, Align::Left) });
                    } else {
                        p.text(name, rect(r.x, r.y, r.w + 4.0, r.h), Ui::style(NAME, if n == last { 600 } else { 400 }, pal.text, Align::Left));
                    }
                    if n < last {
                        p.icon(g::RIGHT, rect(r.right(), r.y, 22.0, r.h), 9.0, pal.dim);
                    }
                }
            })?;
        }
        asked.extend(tabs);
        // The places.
        let side: Vec<Spot> = self.spots[self.side_from..].to_vec();
        let icon = |x: &Spot| match &x.act {
            Act::Go(p) => Some(p.path().to_string()),
            _ => None,
        };
        asked.extend(side.iter().filter(|x| x.r.bottom() > 0.0 && x.r.y < h).filter_map(icon).map(|x| self.want_icon(&x, 22.0)));
        if std::mem::take(&mut self.stale.side) {
            let top = self.side_top();
            Scene::at(&s.side.visual, 0.0, top, k)?;
            s.side.paint(MARGIN + self.side_w, self.side_high(), k, |p| {
                for x in &side {
                    let r = x.r.offset(0.0, -top);
                    let Some(path) = icon(x) else {
                        p.icon(x.glyph.unwrap_or(g::RIGHT), r, 9.0, pal.dim);
                        continue;
                    };
                    if let Some(b) = self.icon_of(&path, 22.0) {
                        p.image_fit(&b, rect(r.x + 11.0 + x.dent, r.cy() - 11.0, 22.0, 22.0), 1.0);
                    }
                    p.text(
                        &breakable(&x.label),
                        rect(r.x + 44.0 + x.dent, r.y + (self.side_row() - LINE) / 2.0, r.w - 44.0 - 32.0 - x.dent, r.h),
                        smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, if x.dent > 0.0 { 400 } else { 600 }, pal.text, Align::Left) },
                    );
                }
            })?;
            match side.iter().find(|x| x.on && x.r.bottom() > top && x.r.y >= top && x.r.y < top + self.side_high()) {
                Some(x) => s.here.go(x.r.scale(k), x.radius * k, self.motion.follow(), self.motion.content_in())?,
                None => s.here.hide(self.motion.content_out())?,
            }
        }
        let bare = !self.folded();
        s.view.SetIsVisible(bare)?;
        s.side.visual.SetIsVisible(bare)?;
        s.head.visual.SetIsVisible(bare)?;
        self.paint_foot(s, w, h, k)?;
        self.paint_ask(s, w, h, k)?;
        self.paint_pane(s, w, h, k, &mut asked)?;
        self.paint_tip(s, w, k)?;
        self.paint_list(s, k, &mut asked)?;
        self.paint_field(s, k)?;
        // What the pointer is on.
        let spot = match self.hover {
            Hover::Spot(n) => {
                self.spots.get(n).filter(|x| x.alive && !x.on && !self.questioned() && x.act != Act::Accept && !(self.edit.is_some() && matches!(x.act, Act::Path | Act::Search | Act::Name)))
            }
            _ => None,
        };
        match spot {
            Some(x) => s.glow.go(x.r.scale(k), x.radius * k, self.motion.feedback(), self.motion.content_in())?,
            None => s.glow.hide(self.motion.content_out())?,
        }
        match self.focus.and_then(|n| self.spots.get(n)) {
            Some(x) => s.focus.go(x.r.scale(k), x.radius * k, self.motion.follow(), self.motion.content_in())?,
            None => s.focus.hide(self.motion.content_out())?,
        }
        if std::mem::take(&mut self.stale.toast) {
            if let Some(t) = &self.toast {
                let wide = (w - 80.0).min(520.0);
                let (tw, th) = self.gfx.shared.measure(t, NAME, 400, Some(wide - 36.0));
                let (bw, bh) = (tw.ceil() + 36.0, th.ceil() + 22.0);
                s.toast.paint(bw, bh, k, |p| {
                    p.fill(p.area(), 16.0, pal.solid);
                    p.stroke(p.area().inset(0.5, 0.5), 15.5, 1.0, pal.line);
                    p.text(t, rect(18.0, 11.0, bw - 34.0, bh), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, 400, pal.text, Align::Left) });
                })?;
                Scene::at(&s.toast.visual, (w - bw) / 2.0, h - bh - 18.0 - if self.picker.is_some() { self.foot() - 8.0 } else { 0.0 }, k)?;
            }
            fade(&s.toast.visual, None, self.toast.is_some() as u8 as f32, self.motion.content_in(), Duration::ZERO)?;
        }
        let mut twice = std::collections::HashSet::new();
        asked.retain(|w| !self.pics.contains_key(w) && twice.insert(w.clone()));
        if asked != self.asked {
            self.asked = asked.clone();
            self.pool.ask(asked);
        }
        self.publish();
        Ok(())
    }

    fn paint_list(&mut self, s: &mut Scene, k: f32, asked: &mut Vec<Want>) -> Result<()> {
        let pal = self.pal;
        let a = self.area();
        let (vw, vh) = ((a.w * k).round(), (a.h * k).round());
        Scene::at(&s.view, a.x, a.y, k)?;
        s.view.SetSize(Vector2 { X: vw, Y: vh })?;
        s.clip.SetRightInset(0.0)?;
        // The heading of the columns.
        let view = self.view();
        let listed = view == View::Details;
        if std::mem::take(&mut self.stale.head) {
            let on = listed && !self.entries.is_empty();
            s.head.visual.SetIsVisible(on)?;
            if on {
                Scene::at(&s.head.visual, a.x, a.y - 27.0, k)?;
                s.head.paint(a.w, 26.0, k, |p| {
                    for x in &self.spots {
                        if x.act == Act::Whole {
                            draw_tick(p, &pal, x.r.offset(-a.x, 27.0 - a.y), x.on);
                        }
                        if let Act::Sort(by) = &x.act {
                            let r = x.r.offset(-a.x, 27.0 - a.y);
                            let order = self.order().0.filter(|o| o.0 == *by);
                            let on = order.is_some();
                            let right = by.right();
                            let col = if on { pal.text } else { pal.dim };
                            let tw = p.measure(&x.label, 12.0, 400);
                            if tw + if on { 18.0 } else { 0.0 } > r.w - 10.0 {
                                // Better small than cut off.
                                self.narrow(p, &x.label, rect(r.x + 8.0, r.y, r.w - 12.0, r.h), &pal, Align::Left);
                                continue;
                            }
                            let at = if right { r.right() - 8.0 - tw } else { r.x + 8.0 };
                            p.text(&x.label, rect(at, r.y, tw + 4.0, r.h), Ui::style(12.0, 400, col, Align::Left));
                            if on {
                                let arrow = if order.is_some_and(|o| o.1) { g::DOWN } else { g::UP };
                                p.icon(arrow, rect(if right { at - 18.0 } else { at + tw + 2.0 }, r.y, 16.0, r.h), 9.0, pal.dim);
                            }
                        }
                    }
                })?;
            }
        }
        // Only what can be seen, or soon will be.
        let now = self.scroll.value(Instant::now());
        let to = self.scroll.target();
        let near = self.sheet.near(now.min(to) - a.h * 0.4 - AIR, now.max(to) + a.h * 1.4);
        s.rows.retain(|n, r| {
            let keep = near.contains(n);
            if !keep {
                let _ = s.rows_box.Children().and_then(|c| c.Remove(&r.layer.visual));
            }
            keep
        });
        let seen = self.sheet.near(to - AIR, to + a.h);
        let edge = (vh, (self.total() * k).round());
        let renamed = match &self.edit {
            Some(e) => match e.what {
                What::Rename(i) => Some(i),
                _ => None,
            },
            None => None,
        };
        let mut order: Vec<usize> = seen.clone().collect();
        order.extend(near.clone().filter(|n| !seen.contains(n)));
        self.clock += 1;
        for n in order {
            let items = self.sheet.items(n);
            let title = self.sheet.heads.iter().find(|h| h.0 == n).and_then(|h| self.heads.get(h.1));
            // The heading is painted with the row below it.
            let lift = if title.is_some() { self.title_height() } else { 0.0 };
            let mut look = std::hash::DefaultHasher::new();
            // The box to tick is there as long as the pointer is.
            let lit = match self.hover {
                Hover::Item(i) if items.contains(&i) && (self.habits.boxes || view == View::Photos) => Some(i),
                _ => None,
            };
            (lit, (!self.sheet.spans.is_empty()).then(|| items.clone().map(|i| self.sheet.rect(i).w.to_bits()).collect::<Vec<_>>())).hash(&mut look);
            (self.paints, view, title, self.tall.get(items.start).copied(), self.columns_look(), self.sheet.cell.to_bits(), self.sheet.rows[n].1.to_bits(), renamed.filter(|i| items.contains(i)))
                .hash(&mut look);
            let mut pics = vec![];
            for i in items.clone() {
                let e = &self.entries[i];
                let (inside, icon) = self.wants(e, self.icon_size(), view.pictures() || matches!(view, View::Tiles | View::Content));
                let mut found: Option<(Rc<Bitmap>, bool)> = None;
                for w in [inside, Some(icon)].into_iter().flatten() {
                    match self.pics.get_mut(&w) {
                        Some((b, used)) => {
                            *used = self.clock;
                            if let Some(b) = b.as_ref().filter(|_| found.is_none()) {
                                found = Some((b.clone(), w.inside));
                            }
                        }
                        None => asked.push(w),
                    }
                }
                (&e.path, &e.shown, &e.facts, e.modified, e.size, e.space, &e.note, self.chosen.has(i), self.cut.contains(&e.path), found.as_ref().map(|f| (Rc::as_ptr(&f.0) as usize, f.1)))
                    .hash(&mut look);
                pics.push(found);
            }
            let look = look.finish();
            let fresh = !s.rows.contains_key(&n);
            if fresh {
                let layer = self.gfx.layer()?;
                s.rows_box.Children()?.InsertAtTop(&layer.visual)?;
                s.rows.insert(n, Row { layer, look: !look, edge: (0.0, 0.0) });
            }
            let Some(row) = s.rows.get_mut(&n) else { continue };
            let (y, rh) = self.sheet.rows[n];
            if row.look != look || row.layer.stale() {
                row.look = look;
                let base = y;
                row.layer.paint(a.w, lift + rh + 2.0 * AIR, k, |p| {
                    if let Some((name, many)) = title {
                        let y = if n == 0 { 4.0 } else { 9.0 } + if view == View::Photos { 0.0 } else { 6.0 };
                        if view == View::Photos {
                            let tw = p.measure(name, 20.0, 600);
                            p.text(name, rect(AIR, y + 4.0, a.w - 40.0, 30.0), Ui::style(20.0, 600, pal.text, Align::Left));
                            p.text(&many.to_string(), rect(AIR + 10.0 + tw, y + 7.0, 80.0, 28.0), Ui::style(13.0, 400, pal.faint, Align::Left));
                        }
                        let small = if view == View::Photos { "" } else { name.as_str() };
                        let many = if small.is_empty() { String::new() } else { many.to_string() };
                        let tw = p.measure(small, NAME, 600);
                        p.text(small, rect(AIR + 10.0, y, a.w - 40.0, 24.0), Ui::style(NAME, 600, pal.text, Align::Left));
                        p.text(&many, rect(AIR + 20.0 + tw, y, 60.0, 24.0), Ui::style(12.0, 400, pal.faint, Align::Left));
                    }
                    for (i, pic) in items.clone().zip(&pics) {
                        let r = self.sheet.rect(i).offset(AIR, AIR + lift - base);
                        match view {
                            View::Details => self.draw_line(p, &pal, i, r, pic),
                            View::List | View::Small => self.draw_name(p, &pal, i, r, pic),
                            View::Content => self.draw_content(p, &pal, i, r, pic),
                            View::Tiles => self.draw_tile(p, &pal, i, r, pic),
                            View::Photos => self.draw_photo(p, &pal, i, r, pic),
                            _ => self.draw_cell(p, &pal, i, r, pic, renamed == Some(i)),
                        }
                        let on = self.chosen.has(i);
                        if let Some(b) = self.tick_box(r).filter(|_| on || lit == Some(i)) {
                            draw_tick(p, &pal, b, on);
                        }
                    }
                })?;
            }
            let at = ((y - lift) * k).round();
            glide(&row.layer.visual, 0.0, at, None)?;
            if row.edge != edge || fresh {
                row.edge = edge;
                soft_edges(&self.gfx, &row.layer, &s.scroller.cast()?, at, edge.0, edge.1, SOFT * k)?;
            }
        }
        // Whatever has not been seen for the longest time. Big pictures count for more.
        let weight = |b: &Option<Rc<Bitmap>>| 1 + b.as_ref().map_or(0, |b| (b.w * b.h) as usize / 40_000);
        if self.pics.values().map(|p| weight(&p.0)).sum::<usize>() > 1400 {
            let mut old: Vec<(u64, usize)> = self.pics.values().map(|p| (p.1, weight(&p.0))).collect();
            old.sort_unstable_by(|a, b| b.cmp(a));
            let mut room = 900usize;
            let line = old.iter().find(|o| {
                room = room.saturating_sub(o.1);
                room == 0
            });
            // Never what is on the screen now.
            let line = line.map_or(0, |l| l.0).min(self.clock.saturating_sub(1));
            self.pics.retain(|_, p| p.1 >= line);
        }
        match self.hover {
            Hover::Item(i) if i < self.entries.len() && !self.chosen.has(i) && view != View::Photos => {
                let r = self.sheet.rect(i);
                let r = if view.pictures() { r.inset(-6.0, -6.0) } else { r };
                s.hover.go(r.offset(AIR, AIR).scale(k), if view.pictures() { 15.0 } else { 10.0 } * k, None, self.motion.content_in())?;
            }
            _ => s.hover.hide(self.motion.content_out())?,
        }
        match self.over.filter(|i| *i < self.entries.len()) {
            Some(i) => s.drop.go(self.sheet.rect(i).inset(-4.0, -4.0).offset(AIR, AIR).scale(k), 14.0 * k, self.motion.follow(), self.motion.content_in())?,
            None => s.drop.hide(self.motion.content_out())?,
        }
        // The bar beside it.
        let most = self.most();
        if most > 0.5 {
            let b = self.bar();
            s.bar.go(b.scale(k), 2.0 * k, self.motion.follow().filter(|_| self.gliding), self.motion.content_in())?;
        } else {
            s.bar.hide(Duration::ZERO)?;
        }
        if std::mem::take(&mut self.stale.empty) {
            let text = match &self.trouble {
                Some(t) => Some((g::INFO, t.clone())),
                None if !self.entries.is_empty() || self.busy => None,
                None if self.found.is_some() || *self.trail.here() == Place::Gallery => Some((g::SEARCH, tr("Nothing found").to_string())),
                None if *self.trail.here() == Place::Bin => Some((g::DELETE, tr("The Recycle Bin is empty").to_string())),
                None => Some((g::FOLDER, tr("This folder is empty").to_string())),
            };
            s.empty.paint(a.w, a.h, k, |p| {
                let Some((g, t)) = &text else { return };
                let wide = (a.w - 60.0).min(380.0);
                let y = a.h * 0.42;
                p.icon(*g, rect(0.0, y - 44.0, a.w - 22.0, 30.0), 26.0, pal.faint);
                p.text(t, rect((a.w - 22.0 - wide) / 2.0, y, wide, 90.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME + 0.5, 400, pal.dim, Align::Center) });
            })?;
        }
        Ok(())
    }
    /// The part of the bar that can be pulled.
    pub fn bar(&self) -> Rect {
        let a = self.area();
        let h = a.h - 14.0;
        let part = (a.h / self.total()).min(1.0);
        let len = (h * part).max(30.0).min(h);
        let most = self.most();
        let t = if most > 0.0 { self.scroll.target() / most } else { 0.0 };
        rect(a.right() - 10.0, a.y + 2.0 + (h - len) * t, 4.0, len)
    }
    fn draw_cell(&self, p: &Painter, pal: &Palette, i: usize, r: Rect, pic: &Option<(Rc<Bitmap>, bool)>, renamed: bool) {
        let e = &self.entries[i];
        let on = self.chosen.has(i);
        let shade = if self.cut.contains(&e.path) || e.hidden { 0.5 } else { 1.0 };
        let a = rect(r.x, r.y, r.w, self.picture_height(i, r.w));
        let covers = pic.as_ref().is_some_and(|(b, inside)| *inside && b.w.min(b.h) >= 90);
        if on && !covers {
            p.fill(a, 11.0, pal.raised);
        }
        if let Some((b, inside)) = pic {
            picture(p, b, a, *inside, shade, if a.h < 70.0 { 8.0 } else { 12.0 });
        }
        if on {
            p.stroke(a.inset(-3.2, -3.2), 14.0, 2.4, pal.accent);
        }
        if !renamed {
            let t = smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, if on { 600 } else { 400 }, pal.text.alpha(pal.text.a * shade), Align::Center) };
            p.text(&breakable(e.label()), rect(a.x, a.bottom() + 9.0, a.w, r.bottom() - a.bottom() - 6.0), t);
        }
    }
    fn draw_line(&self, p: &Painter, pal: &Palette, i: usize, r: Rect, pic: &Option<(Rc<Bitmap>, bool)>) {
        let e = &self.entries[i];
        let shade = if self.cut.contains(&e.path) || e.hidden { 0.5 } else { 1.0 };
        if self.chosen.has(i) {
            p.fill(r, 10.0, pal.raised);
        }
        let pad = self.pad();
        if let Some((b, _)) = pic {
            let z = self.icon_size();
            p.image_fit(b, rect(r.x + pad + 23.0 - z / 2.0, r.cy() - z / 2.0, z, z), shade);
        }
        let (name, all) = self.columns(r.w);
        let text = pal.text.alpha(pal.text.a * shade);
        let sub = self.below(e);
        let h = self.label_height(i, name);
        let low = sub.as_ref().map_or(0.0, |s| self.name_height(s, name));
        let y = r.cy() - (h + low) / 2.0;
        p.text(&breakable(e.label()), rect(r.x + 48.0 + pad, y, name, h + 2.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, 600, text, Align::Left) });
        if let Some(s) = sub {
            p.text(&breakable(&s), rect(r.x + 48.0 + pad, y + h, name, low + 2.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME - 1.0, 400, pal.dim, Align::Left) });
        }
        let mut x = r.x + 48.0 + pad + name;
        for (by, w) in all {
            let a = rect(x + 8.0, r.y, w - 16.0, r.h);
            let s = self.cell(e, by);
            if !s.is_empty() {
                p.text(&s, a, Ui::style(12.5, 400, pal.dim, if by.right() { Align::Right } else { Align::Left }));
            }
            x += w;
        }
    }
    /// A heading or a fact that may have too little room: over two lines, and smaller if it has to be.
    fn narrow(&self, p: &Painter, s: &str, a: Rect, pal: &Palette, align: Align) {
        if p.measure(s, 12.5, 400) <= a.w {
            return p.text(s, a, Ui::style(12.5, 400, pal.dim, align));
        }
        let t = breakable(s);
        let size = [11.0, 10.0, 9.0].into_iter().find(|z| p.height(&t, *z, 400, a.w) <= a.h).unwrap_or(8.0);
        let high = p.height(&t, size, 400, a.w).min(a.h);
        p.text(&t, rect(a.x, a.cy() - high / 2.0, a.w, high + 1.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(size, 400, pal.dim, align) });
    }
    fn columns_look(&self) -> Vec<(By, u32)> {
        self.table().wanted().iter().map(|c| (c.0, c.1.to_bits())).collect()
    }
    fn draw_name(&self, p: &Painter, pal: &Palette, i: usize, r: Rect, pic: &Option<(Rc<Bitmap>, bool)>) {
        let e = &self.entries[i];
        let shade = if self.cut.contains(&e.path) || e.hidden { 0.5 } else { 1.0 };
        if self.chosen.has(i) {
            p.fill(r, 10.0, pal.raised);
        }
        let pad = self.pad();
        if let Some((b, _)) = pic {
            let z = self.icon_size();
            p.image_fit(b, rect(r.x + pad + 20.0 - z / 2.0, r.cy() - z / 2.0, z, z), shade);
        }
        let h = self.label_height(i, r.w - 48.0 - pad);
        p.text(
            &breakable(e.label()),
            rect(r.x + 38.0 + pad, r.cy() - h / 2.0, r.w - 48.0 - pad, h + 2.0),
            smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, 400, pal.text.alpha(pal.text.a * shade), Align::Left) },
        );
    }
    /// Said below the name in a tile.
    fn line_below(&self, e: &Entry) -> Option<String> {
        match e.space {
            Some((free, all)) => Some(tr("{} free of {}").replacen("{}", &ui::bytes(free), 1).replacen("{}", &ui::bytes(all), 1)),
            None if !e.note.is_empty() => Some(e.note.clone()),
            None if e.kind.is_empty() => None,
            None => Some(e.kind.clone()),
        }
    }
    fn draw_tile(&self, p: &Painter, pal: &Palette, i: usize, r: Rect, pic: &Option<(Rc<Bitmap>, bool)>) {
        let e = &self.entries[i];
        let shade = if self.cut.contains(&e.path) || e.hidden { 0.5 } else { 1.0 };
        p.fill(r, 12.0, if self.chosen.has(i) { pal.raised } else { pal.raised.alpha(pal.raised.a * 0.4) });
        if self.chosen.has(i) {
            p.stroke(r, 12.0, 1.6, pal.accent);
        }
        if let Some((b, inside)) = pic {
            let a = rect(r.x + 11.0, r.cy() - 21.0, 42.0, 42.0);
            if *inside {
                p.image(b, a, 7.0, shade);
            } else {
                p.image_fit(b, a, shade);
            }
        }
        let a = rect(r.x + 64.0, r.y, r.w - 74.0, r.h);
        let h = self.label_height(i, a.w - self.pad());
        let below = self.line_below(e);
        let more = if e.space.is_some() { 26.0 } else { below.as_ref().map_or(0.0, |s| self.name_height(s, a.w)) };
        let y = r.cy() - (h + more) / 2.0;
        let wrapped = |size, weight, col| smooth_compose::TextStyle { wrap: true, ..Ui::style(size, weight, col, Align::Left) };
        p.text(&breakable(e.label()), rect(a.x, y, a.w - self.pad(), h + 2.0), wrapped(NAME, 600, pal.text.alpha(pal.text.a * shade)));
        let Some(s) = below else { return };
        match e.space {
            Some((free, all)) => {
                let used = 1.0 - (free as f64 / all as f64) as f32;
                let bar = rect(a.x, y + h + 3.0, a.w, 5.0);
                p.fill(bar, 2.5, pal.line);
                p.fill(Rect { w: (bar.w * used).max(5.0), ..bar }, 2.5, if used > 0.9 { pal.warn } else { pal.accent });
                p.text(&s, rect(a.x, y + h + 9.0, a.w + 8.0, 17.0), Ui::style(11.5, 400, pal.dim, Align::Left));
            }
            None => p.text(&breakable(&s), rect(a.x, y + h, a.w, more + 2.0), wrapped(12.0, 400, pal.dim)),
        }
    }
    /// How wide a name is where the facts stand at the end of its line.
    fn content_name(&self, w: f32) -> f32 {
        (w - 74.0 - self.pad() - if w > 420.0 { FACTS } else { 0.0 }).max(60.0)
    }
    fn draw_content(&self, p: &Painter, pal: &Palette, i: usize, r: Rect, pic: &Option<(Rc<Bitmap>, bool)>) {
        let e = &self.entries[i];
        let shade = if self.cut.contains(&e.path) || e.hidden { 0.5 } else { 1.0 };
        if self.chosen.has(i) {
            p.fill(r, 10.0, pal.raised);
        } else {
            p.fill(rect(r.x + 10.0, r.bottom() + 1.0, r.w - 20.0, 1.0), 0.0, pal.line.alpha(pal.line.a * 0.6));
        }
        let pad = self.pad();
        if let Some((b, inside)) = pic {
            let a = rect(r.x + 11.0 + pad, r.cy() - 21.0, 42.0, 42.0);
            if *inside {
                p.image(b, a, 7.0, shade);
            } else {
                p.image_fit(b, a, shade);
            }
        }
        let wide = self.content_name(r.w);
        let below = self.line_below(e);
        let (h, more) = (self.label_height(i, wide), below.as_ref().map_or(0.0, |s| self.name_height(s, wide)));
        let (x, y) = (r.x + 64.0 + pad, r.cy() - (h + more) / 2.0);
        let wrapped = |size, weight, col| smooth_compose::TextStyle { wrap: true, ..Ui::style(size, weight, col, Align::Left) };
        p.text(&breakable(e.label()), rect(x, y, wide, h + 2.0), wrapped(NAME, 600, pal.text.alpha(pal.text.a * shade)));
        if let Some(s) = below {
            p.text(&breakable(&s), rect(x, y + h, wide, more + 2.0), wrapped(12.0, 400, pal.dim));
        }
        if r.w <= 420.0 {
            return;
        }
        let facts: Vec<_> = [(tr("Date modified"), self.cell(e, By::Date)), (tr("Size"), self.cell(e, By::Size))].into_iter().filter(|f| !f.1.is_empty()).collect();
        let mut y = r.cy() - facts.len() as f32 * 9.0;
        for (name, value) in facts {
            self.narrow(p, &pair(name, value), rect(r.right() - FACTS, y, FACTS - 14.0, 18.0), pal, Align::Left);
            y += 18.0;
        }
    }
    fn draw_photo(&self, p: &Painter, pal: &Palette, i: usize, r: Rect, pic: &Option<(Rc<Bitmap>, bool)>) {
        let e = &self.entries[i];
        let shade = if self.cut.contains(&e.path) || e.hidden { 0.5 } else { 1.0 };
        match pic {
            Some((b, true)) => p.image(b, r, 10.0, shade),
            _ => {
                p.fill(r, 10.0, pal.raised.alpha(pal.raised.a * 0.5));
                if let Some((b, _)) = pic {
                    p.image_fit(b, r.center(48.0, 48.0), 0.5);
                }
            }
        }
        if let Some((_, t, _)) = e.fact(By::Length) {
            let w = p.measure(t, 11.5, 600).ceil() + 14.0;
            let a = rect(r.right() - w - 7.0, r.bottom() - 27.0, w, 20.0);
            p.fill(a, 7.0, smooth_core::color::rgb(0).alpha(0.6));
            p.text(t, a, Ui::style(11.5, 600, smooth_core::color::rgb(0xffffff), Align::Center));
        }
        if self.chosen.has(i) {
            p.stroke(r.inset(1.3, 1.3), 9.0, 2.6, pal.accent);
        }
    }
    pub fn when(&self, t: i64) -> String {
        if t <= 0 {
            return String::new();
        }
        let d = smooth_core::date::Date::of(t);
        format!("{}  {}", folder::short_date(d), smooth_core::date::clock(smooth_core::date::minutes(t), self.h24))
    }

    /// Where the field is: over a name in the list, or in the row at the top.
    pub fn field_rect(&self) -> Rect {
        let Some(e) = &self.edit else { return Rect::default() };
        let need = self.gfx.shared.measure(&e.t.display_text(), NAME, 400, None).0 + 26.0;
        match e.what {
            What::Rename(i) => {
                let a = self.area();
                let r = self.sheet.rect(i).offset(AIR, AIR);
                let most = a.w - 2.0 * AIR - 6.0;
                if self.view() == View::Photos {
                    let w = need.max(180.0).min(most);
                    rect((r.cx() - w / 2.0).clamp(AIR - 4.0, (AIR + most - w).max(AIR - 4.0)), r.bottom() - 36.0, w, 30.0)
                } else if !self.view().pictures() {
                    let (x, name) = match self.view() {
                        View::Details => (38.0 + self.pad(), self.columns(r.w).0),
                        View::List | View::Small => (28.0 + self.pad(), r.w - 40.0 - self.pad()),
                        View::Content => (54.0 + self.pad(), self.content_name(r.w)),
                        _ => (54.0, r.w - 66.0),
                    };
                    let w = need.max(name * 0.6).min(name + 8.0);
                    rect(r.x + x, r.cy() - 15.0, w, 30.0)
                } else {
                    let w = need.max(r.w).min(most);
                    let x = (r.cx() - w / 2.0).clamp(AIR - 4.0, (AIR + most - w).max(AIR - 4.0));
                    rect(x, r.y + self.picture_height(i, r.w) + 4.0, w, 30.0)
                }
            }
            What::Search => self.seek,
            What::Path => self.lane,
            What::Name => self.name_rect(),
        }
    }
    fn paint_field(&mut self, s: &mut Scene, k: f32) -> Result<()> {
        if !std::mem::take(&mut self.stale.field) {
            return Ok(());
        }
        if let Ok(p) = s.field.Parent() {
            p.Children()?.Remove(&s.field)?;
        }
        let r = self.field_rect();
        let Some(e) = &mut self.edit else { return Ok(()) };
        let over = matches!(e.what, What::Rename(_));
        let to: ContainerVisual = if over { s.scroller.clone() } else { s.glass.content.clone() };
        to.Children()?.InsertAtTop(&s.field)?;
        Scene::at(&s.field, r.x, r.y, k)?;
        let pal = self.pal;
        let sh = &self.gfx.shared;
        let text = e.t.display_text();
        let wide = |n: usize| sh.measure(&text.chars().take(n).collect::<String>(), NAME, 400, None).0;
        let room = r.w - 24.0;
        let caret = wide(e.t.display_caret());
        e.from = e.from.min(caret).max(caret - room).min((wide(usize::MAX) - room).max(0.0)).max(0.0);
        let from = e.from;
        let (sel, pre) = (e.t.selection(), e.t.preedit_range());
        let hint = match e.what {
            What::Search => tr("Search"),
            _ => "",
        };
        s.field_layer.paint(r.w, r.h, k, |p| {
            let a = p.area();
            p.fill(a, 10.0, pal.solid.alpha(if over { 0.92 } else { 0.35 }));
            p.stroke(a.inset(0.75, 0.75), 9.5, 1.5, pal.accent);
            p.clip(rect(11.0, 0.0, room + 2.0, r.h));
            if text.is_empty() {
                p.text(hint, rect(12.0, 0.0, room, r.h), Ui::style(NAME, 400, pal.faint, Align::Left));
            }
            let part = |(a, b): (usize, usize)| rect(12.0 - from + wide(a), 6.0, wide(b) - wide(a), r.h - 12.0);
            if sel.0 != sel.1 && pre.is_none() {
                p.fill(part(sel), 3.0, pal.accent.alpha(0.38));
            }
            p.text(&text, rect(12.0 - from, 0.0, wide(usize::MAX) + 20.0, r.h), Ui::style(NAME, 400, pal.text, Align::Left));
            if let Some(x) = pre {
                let u = part(x);
                p.fill(rect(u.x, r.h - 7.0, u.w, 1.0), 0.0, pal.text);
            }
        })?;
        let c = rect(12.0 - from + caret, 7.0, 1.4, r.h - 14.0);
        s.caret.place(c.scale(k))?;
        let (ox, oy) = if over { (self.area().x, self.area().y - self.scroll.target()) } else { (0.0, 0.0) };
        crate::win::caret(self.win, ((ox + r.x + c.x) * k) as i32, ((oy + r.y + c.y) * k) as i32, (c.h * k) as i32);
        Ok(())
    }

    /// Tell screen readers what is there.
    fn publish(&self) {
        if !uia::listening() {
            return;
        }
        let k = self.k;
        let (x, y, ..) = frame::client(self.win);
        let group = |id: usize, name: &str, r: Rect| uia::Node { id, name: name.into(), r: r.scale(k), ..Default::default() };
        let (w, h) = self.unit();
        let mut nodes = vec![group(1, tr("Folder"), rect(0.0, 0.0, w, h)), group(2, tr("Files"), self.area())];
        for (n, s) in self.spots.iter().enumerate().take(880).filter(|s| s.1.alive) {
            nodes.push(uia::Node { id: 10 + n, parent: 1, name: s.label.clone(), role: Some(if s.on { Role::Radio(true) } else { Role::Button }), r: s.r.scale(k), ..Default::default() });
        }
        let a = self.area();
        let to = self.scroll.target();
        for n in self.sheet.near(to - AIR, to + a.h) {
            for i in self.sheet.items(n) {
                let r = self.sheet.rect(i).offset(a.x + AIR, a.y + AIR - to);
                nodes.push(uia::Node { id: 1000 + i, parent: 2, name: self.entries[i].label().into(), role: Some(Role::Radio(self.chosen.has(i))), r: r.scale(k), ..Default::default() });
            }
        }
        if let Some(e) = &self.edit {
            let r = self.field_rect();
            let r = if matches!(e.what, What::Rename(_)) { r.offset(a.x, a.y - to) } else { r };
            let name = match e.what {
                What::Search => tr("Search"),
                What::Name => tr("File name:"),
                _ => tr("Name"),
            };
            nodes.push(uia::Node { id: 9, parent: 1, name: name.into(), role: Some(Role::Field), r: r.scale(k), text: Some(e.t.text.clone()), ..Default::default() });
        }
        let mut focus = match (&self.edit, self.focus) {
            (Some(_), _) => 9,
            (_, Some(n)) => 10 + n,
            _ if self.chosen.has(self.chosen.at) => 1000 + self.chosen.at,
            _ => 0,
        };
        if let Some(m) = &self.menu {
            nodes.push(group(3, tr("Menu"), Rect::default()));
            for (n, (_, _, label)) in m.spots.iter().enumerate() {
                nodes.push(uia::Node { id: 900 + n, parent: 3, name: label.clone(), role: Some(Role::Button), ..Default::default() });
            }
            focus = m.at.map_or(focus, |n| 900 + n);
        }
        uia::show(self.win, uia::Snap { origin: (x, y), nodes, focus });
    }

    /// Bring something into view, or scroll to a height.
    pub fn show(&mut self, i: usize) {
        let to = self.sheet.show(i, self.scroll.target() - AIR, self.area().h - AIR, 14.0) + AIR;
        let to = if to <= AIR + 1.0 { 0.0 } else { to };
        self.scroll_to(to, true);
    }
    pub fn scroll_to(&mut self, y: f32, glides: bool) {
        let y = y.clamp(0.0, self.most());
        let now = Instant::now();
        let view = self.area().h;
        if (y - self.scroll.value(now)).abs() > 2.5 * view {
            // Only the last bit of a long way.
            let near = y - view * (y - self.scroll.value(now)).signum();
            self.scroll.set(near);
            if let Some(s) = &self.scene {
                let _ = glide(&s.scroller, 0.0, -(near * self.k).round(), None);
            }
        }
        let on = self.motion.feedback().filter(|_| glides);
        self.gliding = on.is_some();
        self.scroll.go(now, y, on);
        if let Some(s) = &self.scene {
            let _ = glide(&s.scroller, 0.0, -(y * self.k).round(), on);
        }
        self.tell_window();
        self.dirty = true;
    }

    // ---- Below and beside the list

    /// What the line at the bottom says, and how wide that is.
    fn foot_text(&self) -> (String, f32) {
        let mut v = vec![];
        if let Some((name, part)) = &self.packing {
            v.push(format!("{name}  {}", smooth_core::i18n::percent((part * 100.0) as u32)));
        } else if !self.busy && self.trouble.is_none() {
            v.push(plural(self.entries.len() as u64, "item", "items"));
            let chosen: Vec<&Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).collect();
            if !chosen.is_empty() {
                v.push(tr("{} selected").replace("{}", &chosen.len().to_string()));
                if chosen.iter().all(|e| !e.folder) {
                    v.push(size(chosen.iter().map(|e| e.size).sum()));
                }
            }
        }
        let s = v.join("      ");
        let w = self.gfx.shared.measure(&s, 12.0, 400, None).0.ceil();
        (s, w)
    }
    fn paint_foot(&mut self, s: &mut Scene, w: f32, h: f32, k: f32) -> Result<()> {
        if !std::mem::take(&mut self.stale.foot) {
            return Ok(());
        }
        if self.picker.is_some() {
            Scene::at(&s.foot.visual, 0.0, h - self.foot(), k)?;
            return s.foot.paint(w, self.foot(), k, |p| self.paint_choosing(p, w));
        }
        let pal = self.pal;
        let x = MARGIN + self.side_w + 20.0;
        Scene::at(&s.foot.visual, x, h - FOOT, k)?;
        let (text, _) = self.foot_text();
        s.foot.paint(w - x, FOOT, k, |p| {
            p.text(&text, rect(2.0, 0.0, w - x - 90.0, FOOT - 2.0), Ui::style(12.0, 400, pal.dim, Align::Left));
            for b in self.spots[..self.side_from].iter().filter(|s| s.r.y >= h - FOOT) {
                let r = b.r.offset(-x, FOOT - h);
                if b.on {
                    p.fill(r, b.radius, pal.raised);
                }
                if let Some(g) = b.glyph {
                    p.icon(g, r, if b.act == Act::Stop { 10.0 } else { 14.0 }, if b.on { pal.text } else { pal.dim });
                }
            }
        })
    }
    fn paint_ask(&mut self, s: &mut Scene, w: f32, h: f32, k: f32) -> Result<()> {
        let on = self.questioned();
        s.ask.visual.SetIsVisible(on)?;
        if on {
            s.ask.paint(w, h, k, |p| self.paint_question(p))?;
        }
        Ok(())
    }
    /// How high the places at the side are.
    pub fn side_high(&self) -> f32 {
        (self.unit().1 - self.side_top() - self.taken_below()).max(1.0)
    }
    /// Where they begin. The buttons of a window that asks for a file go all the way across.
    pub fn side_top(&self) -> f32 {
        HEAD + if self.picker.is_some() { BAR } else { 0.0 }
    }
    /// What goes off everything above the part with the name, if there is one.
    fn taken_below(&self) -> f32 {
        if self.picker.is_some() {
            self.foot()
        } else {
            0.0
        }
    }
    /// A picture, the name, and everything Windows knows.
    fn paint_pane(&mut self, s: &mut Scene, w: f32, h: f32, k: f32, asked: &mut Vec<Want>) -> Result<()> {
        let wide = self.pane_width();
        let h = h - self.taken_below();
        s.pane.visual.SetIsVisible(wide > 0.0)?;
        if wide == 0.0 {
            return Ok(());
        }
        let both = self.manner.preview && self.manner.pane;
        if self.manner.preview {
            let sight = self.chosen.on.first().filter(|_| self.chosen.on.len() == 1).and_then(|i| self.entries.get(*i)).filter(|e| !e.folder).map(|e| self.sight.as_ref().filter(|s| s.0 == e.path));
            match sight {
                // What is there stays until it is known what comes.
                Some(None) if both => return Ok(()),
                // For the rest the details have the icon or the picture.
                None | Some(Some((_, Sight::None))) if both => {}
                _ => return self.paint_sight(s, wide, w, h, k, asked),
            }
        }
        let one = if self.chosen.on.len() == 1 { self.chosen.on.first().and_then(|i| self.entries.get(*i)).cloned() } else { None };
        let place = self.trail.here().path().to_string();
        let mut wants = vec![];
        match &one {
            Some(e) => {
                if !e.folder {
                    wants.push(Want { key: format!("{} {}", e.path, e.modified), from: e.path.clone(), inside: true, px: (wide * k * 1.2) as i32, page: None });
                }
                wants.push(self.want_icon(&e.path, 96.0));
            }
            None => wants.push(self.want_icon(&place, 96.0)),
        }
        asked.extend(wants.clone());
        if !std::mem::take(&mut self.stale.pane) {
            return Ok(());
        }
        let pic = wants.iter().find_map(|w| self.pics.get(w).and_then(|p| p.0.clone()).map(|b| (b, w.inside)));
        let about = one.as_ref().and_then(|e| self.about.as_ref().filter(|a| a.0 == e.path)).map(|a| &a.1);
        let told = self.told(one.as_ref());
        let pal = self.pal;
        let y = HEAD + BAR;
        Scene::at(&s.pane.visual, w - wide, y, k)?;
        let text = about.and_then(|a| a.text.clone()).filter(|_| pic.as_ref().is_none_or(|p| !p.1));
        s.pane.paint(wide, h - y, k, |p| {
            let (x, room) = (12.0, wide - 28.0);
            let bottom = h - y - 14.0;
            p.fill(rect(0.0, 2.0, 1.0, bottom - 4.0), 0.0, pal.line);
            let mut at = 4.0;
            let show = if both { bottom * SHARE } else { (bottom * 0.42).min(190.0) };
            if let Some(t) = &text {
                let a = rect(x, at, room, show);
                p.fill(a, 11.0, pal.raised.alpha(pal.raised.a * 0.6));
                p.clip(a.inset(11.0, 9.0));
                let mut y = a.y + 9.0;
                for line in t.lines() {
                    if y > a.bottom() {
                        break;
                    }
                    let part: String = line.chars().take(400).collect();
                    let high = p.height(&part, 10.5, 400, a.w - 22.0).max(14.0);
                    p.text(&part, rect(a.x + 11.0, y, a.w - 22.0, high + 1.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(10.5, 400, pal.dim, Align::Left) });
                    y += high;
                }
                p.unclip();
                at += show + 14.0;
            } else if let Some((b, inside)) = &pic {
                let a = if *inside && b.w.min(b.h) >= 90 {
                    let high = (room * b.h as f32 / b.w as f32).min(show);
                    let a = rect(x, at, room, high).center((high * b.w as f32 / b.h as f32).min(room), high);
                    p.image(b, a, 11.0, 1.0);
                    rect(x, at, room, high)
                } else {
                    let a = rect(x, at + 10.0, room, 96.0);
                    p.image_fit(b, a.center(96.0, 96.0), 1.0);
                    Rect { h: 104.0, ..a }
                };
                at = a.bottom() + 14.0;
            }
            write_about(p, &pal, rect(x, at, room, bottom - at), &told);
        })
    }
    /// The name, the kind and the rest of what the details say.
    fn told(&self, one: Option<&Entry>) -> (String, String, Vec<(String, String)>) {
        let about = one.and_then(|e| self.about.as_ref().filter(|a| a.0 == e.path)).map(|a| &a.1);
        let (name, kind) = match one {
            Some(e) => (e.label().to_string(), e.kind.clone()),
            None if self.chosen.on.len() > 1 => (tr("{} selected").replace("{}", &self.chosen.on.len().to_string()), String::new()),
            None => (self.tab_title(self.tab), plural(self.entries.len() as u64, "item", "items")),
        };
        let mut facts: Vec<(String, String)> = about.map_or(vec![], |a| a.facts.clone());
        if self.chosen.on.len() > 1 {
            let v: Vec<&Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).collect();
            if v.iter().all(|e| !e.folder) {
                facts.push((tr("Size").into(), size(v.iter().map(|e| e.size).sum())));
            }
        }
        (name, kind, facts)
    }
    /// How far down one can go in what is inside of a file.
    pub fn sight_most(&self) -> f32 {
        let seen = self.sight_seen(self.unit().1 - self.taken_below());
        self.sight_rows.1.last().map_or(0.0, |all| (all - seen).max(0.0))
    }
    /// The details are below it if they are on as well.
    fn sight_seen(&self, h: f32) -> f32 {
        let all = h - HEAD - BAR - FOOT;
        if self.manner.pane {
            (all * SHARE).round()
        } else {
            all
        }
    }
    /// The width of what is inside of a file, in a pane this wide.
    fn sight_room(wide: f32) -> f32 {
        wide - 30.0
    }
    fn paint_sight(&mut self, s: &mut Scene, wide: f32, w: f32, h: f32, k: f32, asked: &mut Vec<Want>) -> Result<()> {
        let one = if self.chosen.on.len() == 1 { self.chosen.on.first().and_then(|i| self.entries.get(*i)).cloned() } else { None };
        let sight = one.as_ref().and_then(|e| self.sight.as_ref().filter(|s| s.0 == e.path)).map(|s| s.1.clone());
        let room = Self::sight_room(wide);
        let (y, seen) = (HEAD + BAR, self.sight_seen(h));
        // Where each line or page begins, and at last where all of it ends.
        if self.sight_rows.0 != room || self.sight_rows.1.is_empty() {
            let mut at = 0.0;
            let mut rows = vec![0.0];
            match &sight {
                Some(Sight::Text(t)) => {
                    let sh = &self.gfx.shared;
                    for line in t.lines().take(LINES) {
                        let part = files::first(line, 2000);
                        // Nearly all of them fit, which is known without measuring.
                        at += if part.is_empty() || part.is_ascii() && part.len() as f32 * 11.0 < room - 24.0 { 17.0 } else { sh.measure(part, 12.0, 400, Some(room - 24.0)).1.max(17.0) };
                        rows.push(at);
                    }
                    // The room above and below them.
                    if let Some(last) = rows.last_mut() {
                        *last += 18.0;
                    }
                }
                Some(Sight::Pages(v)) => {
                    for (pw, ph) in v {
                        at += (room * ph / pw).round() + 10.0;
                        rows.push(at);
                    }
                }
                _ => {}
            }
            self.sight_rows = (room, rows);
        }
        self.sight_at = self.sight_at.min(self.sight_most());
        let rows = self.sight_rows.1.clone();
        let top = self.sight_at;
        let shown = |n: usize| rows[n + 1] > top && rows[n] < top + seen;
        let mut wants = vec![];
        if let Some(e) = &one {
            let key = format!("{} {}", e.path, e.modified);
            match &sight {
                Some(Sight::Pages(v)) => {
                    wants.extend((0..v.len()).filter(|n| shown(*n)).map(|n| Want { key: key.clone(), from: e.path.clone(), inside: true, px: (room * k).round() as i32, page: Some(n as u32) }))
                }
                Some(Sight::None) if !e.folder => wants.push(Want { key, from: e.path.clone(), inside: true, px: (room * k * 1.2) as i32, page: None }),
                _ => {}
            }
        }
        asked.extend(wants.clone());
        if !std::mem::take(&mut self.stale.pane) {
            return Ok(());
        }
        let told = self.manner.pane.then(|| self.told(one.as_ref()));
        let pics: Vec<_> = wants.iter().map(|w| (w.page, self.pics.get(w).map(|p| p.0.clone()))).collect();
        let pal = self.pal;
        Scene::at(&s.pane.visual, w - wide, y, k)?;
        s.pane.paint(wide, h - y, k, |p| {
            let a = rect(12.0, 0.0, room, seen);
            p.fill(rect(0.0, 2.0, 1.0, h - y - FOOT - 4.0), 0.0, pal.line);
            if let Some(t) = &told {
                let at = seen + 14.0;
                write_about(p, &pal, rect(a.x, at, room, h - y - 14.0 - at), t);
            }
            let words = |t: &str| p.text(t, rect(a.x, a.y + a.h * 0.42, a.w, 40.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, 400, pal.dim, Align::Center) });
            match (&one, &sight) {
                (None, _) => words(tr("Select a file to preview.")),
                (Some(e), _) if e.folder => words(tr("No preview available.")),
                // It takes a moment to look.
                (_, None) => {}
                (_, Some(Sight::Text(t))) => {
                    p.fill(a, 11.0, pal.raised.alpha(pal.raised.a * 0.6));
                    p.clip(a.inset(12.0, 9.0));
                    for (n, line) in t.lines().take(LINES).enumerate().filter(|(n, _)| shown(*n)) {
                        let r = rect(a.x + 12.0, a.y + 9.0 + rows[n] - top, a.w - 24.0, rows[n + 1] - rows[n] + 1.0);
                        p.text(files::first(line, 2000), r, smooth_compose::TextStyle { wrap: true, ..Ui::style(12.0, 400, pal.text, Align::Left) });
                    }
                    p.unclip();
                }
                (_, Some(Sight::Pages(_))) => {
                    p.clip(a);
                    for (n, b) in &pics {
                        let n = n.unwrap_or(0) as usize;
                        let r = rect(a.x, a.y + rows[n] - top, a.w, rows[n + 1] - rows[n] - 10.0);
                        p.fill(r, 6.0, smooth_core::color::rgb(0xffffff));
                        if let Some(Some(b)) = b {
                            p.image(b, r, 6.0, 1.0);
                        }
                    }
                    p.unclip();
                }
                (_, Some(Sight::None)) => match pics.first() {
                    Some((_, Some(Some(b)))) => {
                        let (bw, bh) = (b.w as f32, b.h as f32);
                        let z = (a.w / bw).min(a.h / bh).min(1.0 / k * 1.5);
                        p.image(b, a.center((bw * z).round(), (bh * z).round()), 11.0, 1.0);
                    }
                    Some((_, None)) => {}
                    _ => words(tr("No preview available.")),
                },
            }
            let all = rows.last().copied().unwrap_or(0.0);
            if all > seen && sight.is_some() {
                let len = (seen * seen / all).max(30.0);
                p.fill(rect(wide - 9.0, (seen - len) * top / (all - seen), 4.0, len), 2.0, pal.faint);
            }
        })
    }
    /// The name of a button that shows only a picture.
    fn paint_tip(&mut self, s: &mut Scene, w: f32, k: f32) -> Result<()> {
        if !std::mem::take(&mut self.stale.tip) {
            return Ok(());
        }
        let spot = self.tip.and_then(|n| self.spots.get(n)).filter(|x| x.quiet());
        if let Some(x) = spot {
            let pal = self.pal;
            let key = key_of(&x.act);
            let (tw, kw) = (self.gfx.shared.measure(&x.label, 12.0, 400, None).0.ceil(), self.gfx.shared.measure(key, 11.0, 400, None).0.ceil());
            let bw = tw + 22.0 + if key.is_empty() { 0.0 } else { kw + 12.0 };
            s.tip.paint(bw, 28.0, k, |p| {
                p.fill(p.area(), 9.0, pal.solid);
                p.stroke(p.area(), 9.0, 1.0, pal.line);
                p.text(&x.label, rect(11.0, 0.0, tw + 3.0, 28.0), Ui::style(12.0, 400, pal.text, Align::Left));
                p.text(key, rect(23.0 + tw, 0.0, kw + 3.0, 28.0), Ui::style(11.0, 400, pal.faint, Align::Left));
            })?;
            let y = if x.r.y > self.unit().1 - 60.0 { x.r.y - 32.0 } else { x.r.bottom() + 5.0 };
            Scene::at(&s.tip.visual, (x.r.cx() - bw / 2.0).clamp(6.0, (w - bw - 6.0).max(6.0)), y, k)?;
        }
        fade(&s.tip.visual, None, spot.is_some() as u8 as f32, if spot.is_some() { self.motion.content_in() } else { Duration::from_millis(60) }, Duration::ZERO)
    }
}
