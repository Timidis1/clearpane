//! What the file manager looks like: where everything is, and how it is drawn.
use super::frame::{self, MAP, TOP};
use super::work::Want;
use super::{Act, App, Hover, What};
use crate::ui::{self, g, Role, Ui};
use crate::uia;
use smooth_compose::glass::fade;
use smooth_compose::parts::{glide, soft_edges, Caret, Frame};
use smooth_compose::{Align, Bitmap, Gfx, Glass, Layer, Painter, Shape};
use smooth_core::color::Palette;
use smooth_core::files::{self, Entry, Place, Sheet};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::folder;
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
const MARGIN: f32 = 13.0;
const SIDE_ROW: f32 = 36.0;
/// Room around the things in the list, for the ring and the highlight.
const AIR: f32 = 8.0;
const SOFT: f32 = 14.0;
const NAME: f32 = 13.0;
const LINE: f32 = 18.0;
const DATE: f32 = 158.0;
const BYTES: f32 = 78.0;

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
            s.bar.visual.cast()?,
            s.focus.visual.cast()?,
            s.toast.visual.cast()?,
        ] {
            s.glass.content.Children()?.InsertAtTop(&v)?;
        }
        s.toast.visual.SetOpacity(0.0)?;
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
    const LONG: usize = 12;
    if s.split_whitespace().all(|w| w.chars().count() <= LONG) {
        return Cow::Borrowed(s);
    }
    let mut out = String::new();
    for part in s.split_inclusive(|c: char| c.is_whitespace() || "_-.,+()[]".contains(c)) {
        let long = part.chars().count() > LONG;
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

fn picture(p: &Painter, b: &Bitmap, a: Rect, inside: bool, shade: f32) {
    if inside && b.w.min(b.h) >= 90 {
        p.image(b, a, 11.0, shade);
    } else {
        // Small ones are not blown up.
        let (w, h) = (b.w as f32 / p.scale, b.h as f32 / p.scale);
        let r = a.inset(12.0, 12.0);
        p.image_fit(b, if w < r.w && h < r.h { a.center(w, h) } else { r }, shade);
    }
}

impl App {
    pub fn name_height(&self, s: &str, w: f32) -> f32 {
        if short(s, w) {
            return LINE;
        }
        let key = (s.to_string(), w.to_bits());
        if let Some(h) = self.heights.borrow().get(&key) {
            return *h;
        }
        let h = self.gfx.shared.measure(&breakable(s), NAME, 600, Some(w)).1.ceil().max(LINE);
        let mut all = self.heights.borrow_mut();
        if all.len() > 20_000 {
            all.clear();
        }
        all.insert(key, h);
        h
    }
    /// A list with dates and sizes, rather than pictures.
    pub fn as_list(&self) -> bool {
        self.manner.list || self.found.is_some()
    }
    fn unit(&self) -> (f32, f32) {
        (self.size.0 as f32 / self.k, self.size.1 as f32 / self.k)
    }
    fn side_width(&self) -> f32 {
        let all = self.places.home.iter().chain(&self.places.disks).map(|p| p.1.as_str()).chain([self.places.bin.as_str()]);
        let w = all.map(|s| self.gfx.shared.measure(s, NAME, 600, None).0).fold(0.0, f32::max);
        (w.ceil() + 44.0 + 14.0).clamp(153.0, 240.0)
    }
    /// Where the list is seen, in the window.
    pub fn area(&self) -> Rect {
        let (w, h) = self.unit();
        let x = MARGIN + self.side_w + 20.0 - AIR;
        let y = TOP - 2.0 + if self.as_list() && !self.entries.is_empty() { 30.0 } else { 0.0 };
        rect(x, y, (w - x).max(1.0), (h - y).max(1.0))
    }
    /// The height of the picture in a cell.
    fn thumb(cell: f32, tall: bool) -> f32 {
        if tall {
            (cell * 0.795).round()
        } else {
            92.0
        }
    }
    fn picture_height(&self, i: usize, cell: f32) -> f32 {
        App::thumb(cell, self.tall.get(i / self.sheet.cols.max(1)).copied().unwrap_or(true))
    }
    /// Widths of name, date and size.
    fn columns(w: f32) -> (f32, f32, f32) {
        let date = if w > 470.0 { DATE } else { 0.0 };
        (w - date - BYTES - 48.0 - 16.0, date, BYTES)
    }
    fn below(&self, e: &Entry) -> Option<String> {
        self.found.as_ref()?;
        let Place::Folder(root) = self.trail.here() else { return None };
        let up = files::parent(&e.path)?;
        let rest = up.get(root.trim_end_matches('\\').len()..).unwrap_or("").trim_start_matches('\\');
        (!rest.is_empty()).then(|| rest.replace('\\', " \u{203A} "))
    }
    /// The height of a name. Most fit on one line, which is known without asking again for every width.
    fn label_height(&self, i: usize, w: f32) -> f32 {
        let s = self.entries[i].label();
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
    pub fn arrange(&mut self) {
        self.side_w = self.side_width();
        // Whatever is at the top stays there.
        let was = self.scroll.target();
        let first = self.sheet.near(was, was).start;
        let top = (was > 0.0 && !self.sheet.rows.is_empty()).then(|| {
            let row = first.min(self.sheet.rows.len() - 1);
            (row * self.sheet.cols, was - self.sheet.rows[row].0)
        });
        let a = self.area();
        let w = a.w - 2.0 * AIR - 14.0;
        let n = self.entries.len();
        self.sheet = if self.as_list() {
            let name = App::columns(w).0;
            Sheet::new(n, w, 0.0, 0.0, 2.0, |i, _| {
                let e = &self.entries[i];
                let sub = self.below(e).map_or(0.0, |s| self.name_height(&s, name));
                (self.label_height(i, name) + sub + 18.0).max(38.0)
            })
        } else {
            let (least, gap) = (148.0, 13.0);
            let cols = (((w + gap) / (least + gap)) as usize).max(1);
            // A row of folders does without the room for pictures.
            self.tall = self.entries.chunks(cols).map(|r| r.iter().any(visual)).collect();
            Sheet::new(n, w, least, gap, 14.0, |i, cell| App::thumb(cell, self.tall[i / cols]) + 10.0 + self.label_height(i, cell))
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
    fn spots(&mut self) {
        let (w, h) = self.unit();
        let mut v: Vec<Spot> = vec![];
        let spot = |r, act, label: &str, alive| Spot { r, act, label: label.into(), radius: 9.0, on: false, alive };
        let here = self.trail.here().clone();
        let up = matches!(&here, Place::Folder(p) if files::parent(p).is_some());
        for (n, (act, label, alive)) in [(Act::Back, tr("Back"), self.trail.can(false)), (Act::Forward, tr("Forward"), self.trail.can(true)), (Act::Up, tr("Up"), up)].into_iter().enumerate() {
            v.push(spot(rect(12.0 + n as f32 * 31.0, 10.0, 32.0, 32.0), act, label, alive));
        }
        let mut x = w - 12.0 - 32.0;
        for (act, label) in [(Act::Close, tr("Close")), (Act::Maximize, if self.zoomed { tr("Restore") } else { tr("Maximize") }), (Act::Minimize, tr("Minimize"))] {
            v.push(spot(rect(x, 10.0, 32.0, 32.0), act, label, true));
            x -= 32.0;
        }
        x -= 12.0;
        let bin = here == Place::Bin;
        let mut more = vec![(Act::ViewMenu, tr("View"))];
        if bin {
            more.push((Act::EmptyBin, tr("Empty Recycle Bin")))
        } else {
            more.push((Act::Search, tr("Search")))
        }
        for (act, label) in more {
            v.push(spot(rect(x, 10.0, 32.0, 32.0), act, label, true));
            x -= 32.0;
        }
        // The way here stands in the middle, or as near to it as there is room.
        let (left, right) = (118.0, x + 24.0);
        self.lane = rect(left, 9.0, (right - left).max(40.0), 34.0);
        let names: Vec<(String, String)> = match &here {
            Place::Bin => vec![(self.places.bin.clone(), String::new())],
            Place::Folder(p) => {
                let known: Vec<_> = self.places.home.iter().chain(&self.places.disks).cloned().collect();
                let mut c = files::crumbs(p, &known);
                if let (Some(l), Some(t)) = (c.last_mut(), &self.title) {
                    l.0 = t.clone();
                }
                c
            }
        };
        let wide = |s: &str| self.gfx.shared.measure(s, NAME + 0.5, 600, None).0.ceil();
        let sum = |c: &[(String, String)]| c.iter().map(|c| wide(&c.0) + 22.0).sum::<f32>() - 22.0;
        let mut from = 0;
        let icon = 30.0;
        while from + 1 < names.len() && sum(&names[from..]) + icon + if from > 0 { 34.0 } else { 0.0 } > self.lane.w - 16.0 {
            from += 1;
        }
        let dropped = if from > 0 { 34.0 } else { 0.0 };
        let all = sum(&names[from..]) + icon + dropped;
        let mut x = ((w - all) / 2.0).clamp(left + 8.0, (right - all - 8.0).max(left + 8.0));
        self.crumb_icon = rect(x, 16.0, 20.0, 20.0);
        x += icon;
        self.crumbs = vec![];
        if from > 0 {
            v.push(spot(rect(x - 4.0, 13.0, 26.0, 26.0), Act::CrumbMenu(names[..from].to_vec()), tr("Up"), true));
            self.crumbs.push((String::new(), rect(x - 4.0, 13.0, 26.0, 26.0)));
            x += dropped;
        }
        let last = names.len() - 1;
        for (n, (name, path)) in names.into_iter().enumerate().skip(from) {
            let r = rect(x, 9.0, wide(&name).min(right - x), 34.0);
            let act = match (n == last, bin) {
                (true, false) => Act::Path,
                (true, true) => Act::None,
                _ => Act::Go(Place::Folder(path)),
            };
            if act != Act::None {
                v.push(Spot { r: r.inset(-7.0, 4.0), ..spot(r, act, &name, true) });
            }
            x += r.w + 22.0;
            self.crumbs.push((name, r));
        }
        // The places, and the disks at the bottom if everything fits.
        let height = |s: &str| self.name_height(s, self.side_w - 58.0) + SIDE_ROW - LINE;
        let row = |y: f32, name: &str, to: Place| {
            let on = match (&to, &here) {
                (Place::Folder(a), Place::Folder(b)) => files::same(a, b),
                (a, b) => a == b,
            };
            Spot { on, radius: 11.0, ..spot(rect(MARGIN, y, self.side_w, height(name)), Act::Go(to), name, true) }
        };
        let mut y = TOP + 4.0;
        let mut side = vec![];
        for (p, name) in &self.places.home {
            side.push(row(y, name, Place::Folder(p.clone())));
            y += height(name) + 3.0;
        }
        let low: Vec<(&str, Place)> =
            self.places.disks.iter().map(|(p, n)| (n.as_str(), Place::Folder(p.clone()))).chain([(self.places.bin.as_str(), Place::Bin)]).filter(|l| !l.0.is_empty()).collect();
        let need: f32 = low.iter().map(|l| height(l.0) + 3.0).sum::<f32>() + MARGIN - 3.0;
        y = (y + 14.0).max(h - need);
        for (name, to) in low {
            side.push(row(y, name, to));
            y += height(name) + 3.0;
        }
        self.side_total = (y + MARGIN - 3.0 - TOP).max(h - TOP);
        self.side_scroll = self.side_scroll.clamp(0.0, self.side_total - (h - TOP));
        for s in &mut side {
            s.r.y -= self.side_scroll;
        }
        self.side_from = v.len();
        v.extend(side);
        if self.as_list() && !self.entries.is_empty() {
            let a = self.area();
            let w = a.w - 2.0 * AIR - 14.0;
            let (name, date, size) = App::columns(w);
            let x = a.x + AIR;
            let y = a.y - 28.0;
            for (r, by, label) in [
                (rect(x + 40.0, y, name, 24.0), files::By::Name, tr("Name")),
                (rect(x + 48.0 + name, y, date, 24.0), files::By::Date, tr("Date")),
                (rect(x + 48.0 + name + date, y, size + 8.0, 24.0), files::By::Size, tr("Size")),
            ] {
                if r.w > 0.0 {
                    v.push(Spot { radius: 7.0, ..spot(r, Act::Sort(by), label, self.found.is_none()) });
                }
            }
        }
        self.spots = v;
        self.tell_window();
    }
    /// Windows asks about these while we may be busy.
    fn tell_window(&self) {
        let k = self.k;
        let main = self.win;
        let a = self.area();
        let mut drops: Vec<(Rect, String)> = vec![];
        for s in &self.spots {
            if let Act::Go(Place::Folder(p)) = &s.act {
                drops.push((s.r.scale(k), p.clone()));
            }
        }
        let (_, top) = self.inside(a.x, a.y);
        for r in self.sheet.near(top, top + a.h) {
            for i in r * self.sheet.cols..((r + 1) * self.sheet.cols).min(self.entries.len()) {
                let e = &self.entries[i];
                let r = self.sheet.rect(i).offset(a.x + AIR, a.y - top);
                if e.folder && r.bottom() > a.y && *self.trail.here() != Place::Bin {
                    let y = r.y.max(a.y);
                    drops.push((rect(r.x, y, r.w, r.bottom() - y).scale(k), e.path.clone()));
                }
            }
        }
        let solid =
            self.spots.iter().filter(|s| s.act != Act::Maximize).map(|s| s.r.scale(k)).chain(self.edit.as_ref().filter(|e| !matches!(e.what, What::Rename(_))).map(|_| self.lane.scale(k))).collect();
        let maximize = self.spots.iter().find(|s| s.act == Act::Maximize).map(|s| s.r.scale(k)).unwrap_or_default();
        let here = match self.trail.here() {
            Place::Folder(p) if self.found.is_none() => Some(p.clone()),
            _ => None,
        };
        MAP.set(frame::Map { scale: k, main, solid, maximize, drops, here });
    }

    fn icon_of(&self, path: &str, px: f32) -> Option<Rc<Bitmap>> {
        self.pics.get(&self.want_icon(path, px)).and_then(|p| p.0.clone())
    }
    fn want_icon(&self, path: &str, px: f32) -> Want {
        Want { key: path.into(), from: path.into(), inside: false, px: (px * self.k).round() as i32 }
    }
    /// The picture of a thing: what is in it, or what stands for its kind.
    fn wants(&self, e: &Entry, px: f32, inside: bool) -> (Option<Want>, Want) {
        let ext = e.ext();
        let own = e.special || matches!(ext.as_str(), "exe" | "lnk" | "url" | "ico" | "cur" | "msc" | "scr" | "cpl" | "appref-ms");
        let mut icon = self.want_icon(&e.path, px);
        if !own {
            icon.key = if e.folder { "*\\".into() } else { format!("*.{ext}") };
        }
        let cell = (self.sheet.cell * self.k * 1.35).round().clamp(64.0, 512.0) as i32;
        ((inside && !e.folder).then(|| Want { key: format!("{} {}", e.path, e.modified), from: e.path.clone(), inside: true, px: cell }), icon)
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
        // The row at the top.
        if std::mem::take(&mut self.stale.top) {
            let bin = *self.trail.here() == Place::Bin;
            let place = match self.trail.here() {
                Place::Bin => folder::BIN.to_string(),
                Place::Folder(p) => p.clone(),
            };
            asked.push(self.want_icon(&place, 20.0));
            let icon = self.icon_of(&place, 20.0);
            let edit = self.edit.as_ref().is_some_and(|e| !matches!(e.what, What::Rename(_)));
            s.top.paint(w, TOP, k, |p| {
                for x in &self.spots {
                    let g = match x.act {
                        Act::Back => g::BACK,
                        Act::Forward => glyph::FORWARD,
                        Act::Up => glyph::UP,
                        Act::Search => g::SEARCH,
                        Act::EmptyBin => g::DELETE,
                        Act::ViewMenu if self.manner.list => glyph::LIST,
                        Act::ViewMenu => glyph::GRID,
                        Act::Minimize => glyph::MINIMIZE,
                        Act::Maximize if self.zoomed => glyph::SMALLER,
                        Act::Maximize => glyph::MAXIMIZE,
                        Act::Close => glyph::CLOSE,
                        _ => continue,
                    };
                    let window = matches!(x.act, Act::Minimize | Act::Maximize | Act::Close);
                    p.icon(g, x.r, if window { 10.5 } else { 15.0 }, if x.alive { pal.text } else { pal.faint.alpha(pal.faint.a * 0.6) });
                }
                if edit {
                    return;
                }
                match &icon {
                    Some(b) => p.image_fit(b, self.crumb_icon, 1.0),
                    None if bin => p.icon(g::DELETE, self.crumb_icon, 16.0, pal.text),
                    None => {}
                }
                let last = self.crumbs.len().saturating_sub(1);
                for (n, (name, r)) in self.crumbs.iter().enumerate() {
                    if name.is_empty() {
                        p.icon(g::MORE, *r, 14.0, pal.dim);
                    } else if self.gfx.shared.measure(name, NAME + 0.5, 600, None).0 > r.w + 1.0 {
                        // One very long name: smaller, over two lines.
                        p.text(name, rect(r.x, 8.0, r.w, 38.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(11.0, 600, pal.text, Align::Left) });
                    } else {
                        p.text(name, rect(r.x, r.y, r.w + 4.0, r.h), Ui::style(NAME + 0.5, 600, pal.text, Align::Left));
                    }
                    if n < last {
                        p.icon(g::RIGHT, rect(r.right(), r.y, 22.0, r.h), 9.0, pal.dim);
                    }
                }
            })?;
        } else {
            let place = match self.trail.here() {
                Place::Bin => folder::BIN.to_string(),
                Place::Folder(p) => p.clone(),
            };
            asked.push(self.want_icon(&place, 20.0));
        }
        // The places.
        let side: Vec<Spot> = self.spots[self.side_from..].iter().filter(|s| matches!(s.act, Act::Go(_))).cloned().collect();
        let icon = |x: &Spot| match &x.act {
            Act::Go(Place::Folder(p)) => p.clone(),
            _ => folder::BIN.to_string(),
        };
        asked.extend(side.iter().map(|x| self.want_icon(&icon(x), 22.0)));
        if std::mem::take(&mut self.stale.side) {
            Scene::at(&s.side.visual, 0.0, TOP, k)?;
            s.side.paint(MARGIN + self.side_w, h - TOP, k, |p| {
                for x in &side {
                    let r = x.r.offset(0.0, -TOP);
                    if let Some(b) = self.icon_of(&icon(x), 22.0) {
                        p.image_fit(&b, rect(r.x + 11.0, r.cy() - 11.0, 22.0, 22.0), 1.0);
                    }
                    p.text(
                        &breakable(&x.label),
                        rect(r.x + 44.0, r.y + (SIDE_ROW - LINE) / 2.0, r.w - 56.0, r.h),
                        smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, 600, pal.text, Align::Left) },
                    );
                }
            })?;
            match side.iter().find(|x| x.on) {
                Some(x) => s.here.go(x.r.scale(k), x.radius * k, self.motion.follow(), self.motion.content_in())?,
                None => s.here.hide(self.motion.content_out())?,
            }
        }
        self.paint_list(s, k, &mut asked)?;
        self.paint_field(s, k)?;
        // What the pointer is on.
        let spot = match self.hover {
            Hover::Spot(n) => self.spots.get(n).filter(|x| x.alive && !x.on),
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
                Scene::at(&s.toast.visual, (w - bw) / 2.0, h - bh - 18.0, k)?;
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
        let listed = self.as_list();
        if std::mem::take(&mut self.stale.head) {
            let on = listed && !self.entries.is_empty();
            s.head.visual.SetIsVisible(on)?;
            if on {
                Scene::at(&s.head.visual, a.x, a.y - 28.0, k)?;
                s.head.paint(a.w, 26.0, k, |p| {
                    for x in &self.spots {
                        if let Act::Sort(by) = &x.act {
                            let r = x.r.offset(-a.x, 28.0 - a.y);
                            let on = self.found.is_none() && *by == self.manner.by;
                            let right = *by == files::By::Size;
                            let col = if on { pal.text } else { pal.dim };
                            let tw = p.measure(&x.label, 12.0, 400);
                            let at = if right { r.right() - 8.0 - tw } else { r.x + 8.0 };
                            p.text(&x.label, rect(at, r.y, tw + 4.0, r.h), Ui::style(12.0, 400, col, Align::Left));
                            if on {
                                let arrow = if self.manner.down { g::DOWN } else { g::UP };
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
        let cols = self.sheet.cols;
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
            let items = n * cols..((n + 1) * cols).min(self.entries.len());
            let mut look = std::hash::DefaultHasher::new();
            (self.paints, listed, self.tall.get(n).copied(), self.sheet.cell.to_bits(), self.sheet.rows[n].1.to_bits(), renamed.filter(|i| items.contains(i))).hash(&mut look);
            let mut pics = vec![];
            for i in items.clone() {
                let e = &self.entries[i];
                let (inside, icon) = self.wants(e, if listed { 26.0 } else { 72.0 }, !listed);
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
                (&e.path, &e.shown, e.modified, e.size, self.chosen.has(i), self.cut.contains(&e.path), found.as_ref().map(|f| (Rc::as_ptr(&f.0) as usize, f.1))).hash(&mut look);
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
                row.layer.paint(a.w, rh + 2.0 * AIR, k, |p| {
                    for (i, pic) in items.clone().zip(&pics) {
                        let r = self.sheet.rect(i).offset(AIR, AIR - base);
                        if listed {
                            self.draw_line(p, &pal, i, r, pic);
                        } else {
                            self.draw_cell(p, &pal, i, r, pic, renamed == Some(i));
                        }
                    }
                })?;
            }
            let at = (y * k).round();
            glide(&row.layer.visual, 0.0, at, None)?;
            if row.edge != edge || fresh {
                row.edge = edge;
                soft_edges(&self.gfx, &row.layer, &s.scroller.cast()?, at, edge.0, edge.1, SOFT * k)?;
            }
        }
        if self.pics.len() > 700 {
            // Whatever has not been seen for the longest time.
            let mut old: Vec<u64> = self.pics.values().map(|p| p.1).collect();
            old.sort_unstable();
            let line = old[old.len() - 400];
            self.pics.retain(|_, p| p.1 >= line);
        }
        match self.hover {
            Hover::Item(i) if i < self.entries.len() && !self.chosen.has(i) => {
                let r = self.sheet.rect(i);
                let r = if listed { r } else { r.inset(-6.0, -6.0) };
                s.hover.go(r.offset(AIR, AIR).scale(k), if listed { 10.0 } else { 15.0 } * k, None, self.motion.content_in())?;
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
                None if self.found.is_some() => Some((g::SEARCH, tr("Nothing found").to_string())),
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
            picture(p, b, a, *inside, shade);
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
        if let Some((b, _)) = pic {
            p.image_fit(b, rect(r.x + 10.0, r.cy() - 13.0, 26.0, 26.0), shade);
        }
        let (name, date, size) = App::columns(r.w);
        let text = pal.text.alpha(pal.text.a * shade);
        let sub = self.below(e);
        let h = self.label_height(i, name);
        let low = sub.as_ref().map_or(0.0, |s| self.name_height(s, name));
        let y = r.cy() - (h + low) / 2.0;
        p.text(&breakable(e.label()), rect(r.x + 48.0, y, name, h + 2.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME, 600, text, Align::Left) });
        if let Some(s) = sub {
            p.text(&breakable(&s), rect(r.x + 48.0, y + h, name, low + 2.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(NAME - 1.0, 400, pal.dim, Align::Left) });
        }
        if date > 0.0 {
            p.text(&self.when(e.modified), rect(r.x + 56.0 + name, r.y, date, r.h), Ui::style(12.5, 400, pal.dim, Align::Left));
        }
        if !e.folder {
            p.text(&ui::bytes(e.size), rect(r.x + 48.0 + name + date, r.y, size, r.h), Ui::style(12.5, 400, pal.dim, Align::Right));
        }
    }
    fn when(&self, t: i64) -> String {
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
                if self.as_list() {
                    let name = App::columns(r.w).0;
                    let w = need.max(name * 0.6).min(name + 8.0);
                    rect(r.x + 38.0, r.cy() - 15.0, w, 30.0)
                } else {
                    let w = need.max(r.w).min(most);
                    let x = (r.cx() - w / 2.0).clamp(AIR - 4.0, (AIR + most - w).max(AIR - 4.0));
                    rect(x, r.y + self.picture_height(i, r.w) + 4.0, w, 30.0)
                }
            }
            _ => {
                let w = need.max(300.0).min(self.lane.w - 12.0);
                let x = ((self.unit().0 - w) / 2.0).clamp(self.lane.x + 6.0, (self.lane.right() - w - 6.0).max(self.lane.x + 6.0));
                rect(x, 10.0, w, 32.0)
            }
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
        for (n, s) in self.spots.iter().enumerate().filter(|s| s.1.alive) {
            nodes.push(uia::Node { id: 10 + n, parent: 1, name: s.label.clone(), role: Some(if s.on { Role::Radio(true) } else { Role::Button }), r: s.r.scale(k), ..Default::default() });
        }
        let a = self.area();
        let to = self.scroll.target();
        for n in self.sheet.near(to - AIR, to + a.h) {
            for i in n * self.sheet.cols..((n + 1) * self.sheet.cols).min(self.entries.len()) {
                let r = self.sheet.rect(i).offset(a.x + AIR, a.y + AIR - to);
                nodes.push(uia::Node { id: 1000 + i, parent: 2, name: self.entries[i].label().into(), role: Some(Role::Radio(self.chosen.has(i))), r: r.scale(k), ..Default::default() });
            }
        }
        if let Some(e) = &self.edit {
            let r = self.field_rect();
            let r = if matches!(e.what, What::Rename(_)) { r.offset(a.x, a.y - to) } else { r };
            let name = if e.what == What::Search { tr("Search") } else { tr("Name") };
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
}
