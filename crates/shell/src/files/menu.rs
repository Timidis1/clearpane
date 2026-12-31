//! A menu of glass, in a window of its own so that it may reach over the edge.
use super::{frame, Act};
use crate::ui::Ui;
use smooth_compose::parts::Frame;
use smooth_compose::{Align, Bitmap, Gfx, Glass, GlassStyle, Layer, Shape};
use smooth_core::color::Palette;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Spring};
use std::rc::Rc;
use windows::core::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows_numerics::Vector2;

pub enum Item {
    /// A row of pictures.
    Icons(Vec<(char, &'static str, Act)>),
    Row {
        glyph: Option<char>,
        /// Instead of the glyph.
        pic: Option<Rc<Bitmap>>,
        label: String,
        key: &'static str,
        act: Act,
    },
    Line,
    /// A title between two arrows, a row of short words, and a row of days.
    Head(String, Act, Act),
    Words(Vec<String>),
    Cells(Vec<(String, Act, Look)>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Plain,
    Faint,
    Today,
    Between,
    On,
}
impl Item {
    pub fn row(glyph: char, label: &str, key: &'static str, act: Act) -> Item {
        Item::Row { glyph: Some(glyph), pic: None, label: label.into(), key, act }
    }
    /// Something that is on or off.
    pub fn choice(on: bool, label: &str, act: Act) -> Item {
        Item::Row { glyph: on.then_some(crate::ui::g::CHECK), pic: None, label: label.into(), key: "", act }
    }
}

/// Instead of keys: leads to another page.
pub const MORE: &str = ">";
const PAD: f32 = 8.0;
const ROW: f32 = 35.0;
const ICONS: f32 = 44.0;
const LINE: f32 = 9.0;
const CELL: f32 = 38.0;
const WORDS: f32 = 24.0;
const SIZE: f32 = 13.0;
const CORNER: f32 = 16.0;

/// Where a menu opens, in pixels of the screen.
#[derive(Clone, Copy)]
pub enum At {
    Point(i32, i32),
    Middle(i32, i32),
    /// Next to the row of another menu that it belongs to: the left and right edge of that menu, and the top of the row.
    Row(i32, i32, i32),
}
/// The left edge of a menu that is `w` wide, next to one from `l` to `r`: to the right if there is room, else to the left.
fn next_to(l: f32, r: f32, w: f32, screen: (f32, f32)) -> f32 {
    /// Two pieces of glass with a little air between them.
    const GAP: f32 = 4.0;
    let right = r + GAP;
    if right + w <= screen.1 || l - screen.0 < screen.1 - r {
        right
    } else {
        l - w - GAP
    }
}

pub struct Menu {
    pub win: isize,
    _target: DesktopWindowTarget,
    glass: Glass,
    glow: Frame,
    layer: Layer,
    items: Vec<Item>,
    /// How far down each of them is.
    tops: Vec<f32>,
    /// Everything that can be chosen, in units of the interface.
    pub spots: Vec<(Rect, Act, String)>,
    pub at: Option<usize>,
    /// The row whose own menu is open next to this one. It stays marked.
    pub leads: Option<usize>,
    /// Of the glass in the window, in pixels.
    origin: (f32, f32),
    /// Moves what is on the glass, for a menu that is taller than the screen: how far it has gone, and how far it can go.
    scroller: ContainerVisual,
    gone: f32,
    most: f32,
    /// The thin bar that tells how far.
    thumb: SpriteVisual,
    size: (f32, f32),
    scale: f32,
}

impl Menu {
    #[allow(clippy::too_many_arguments)]
    pub fn open(gfx: &Rc<Gfx>, owner: isize, items: Vec<Item>, place: At, style: &GlassStyle, pal: &Palette, motion: Motion, k: f32) -> Result<Menu> {
        let wide = |s: &str, size: f32| gfx.shared.measure(s, size, 400, None).0;
        let (mut w, mut h) = (180.0f32, PAD);
        let mut spots = vec![];
        for i in &items {
            match i {
                Item::Icons(v) => w = w.max(v.len() as f32 * 42.0 + 2.0 * PAD),
                Item::Row { label, key, .. } => {
                    let tail = if key.is_empty() { 0.0 } else { wide(key, 11.0) + 28.0 };
                    w = w.max(2.0 * PAD + 38.0 + wide(label, SIZE).ceil() + tail + 14.0)
                }
                Item::Cells(v) => w = w.max(v.len() as f32 * CELL + 2.0 * PAD),
                Item::Head(s, ..) => w = w.max(wide(s, 14.0) + 110.0),
                Item::Words(_) | Item::Line => {}
            }
        }
        let mut tops = vec![];
        for i in &items {
            tops.push(h);
            match i {
                Item::Icons(v) => {
                    let each = (w - 2.0 * PAD) / v.len() as f32;
                    spots.extend(v.iter().enumerate().map(|(n, (_, label, act))| (rect(PAD + n as f32 * each, h, each, ICONS - 6.0), act.clone(), label.to_string())));
                    h += ICONS;
                }
                Item::Row { label, act, .. } => {
                    spots.push((rect(PAD, h, w - 2.0 * PAD, ROW), act.clone(), label.clone()));
                    h += ROW;
                }
                Item::Line => h += LINE,
                Item::Head(_, back, on) => {
                    spots.push((rect(PAD, h, 34.0, ROW), back.clone(), tr("Back").into()));
                    spots.push((rect(w - PAD - 34.0, h, 34.0, ROW), on.clone(), tr("Forward").into()));
                    h += ROW + 3.0;
                }
                Item::Words(_) => h += WORDS,
                Item::Cells(v) => {
                    let each = (w - 2.0 * PAD) / v.len() as f32;
                    spots.extend(v.iter().enumerate().map(|(n, (s, act, _))| (rect(PAD + n as f32 * each + 2.0, h + 1.0, each - 4.0, 32.0), act.clone(), s.clone())));
                    h += 34.0;
                }
            }
        }
        h += PAD;
        let (pw, full) = ((w * k).round(), (h * k).round());
        let room = (style.shadow_reach * 1.2).ceil();
        let at = match place {
            At::Point(x, y) | At::Middle(x, y) => (x, y),
            At::Row(l, _, y) => (l, y),
        };
        let (l, t, r, b) = frame::work_area(at.0, at.1);
        // Never taller than the screen: the rest is scrolled to.
        let ph = full.min((b - t) as f32 - 12.0);
        let mut x = match place {
            At::Point(x, _) => x as f32,
            At::Middle(x, _) => x as f32 - pw / 2.0,
            At::Row(left, right, _) => next_to(left as f32, right as f32, pw, (l as f32, r as f32 - 6.0)),
        };
        // The first row beside the one it belongs to.
        let beside = matches!(place, At::Row(..));
        let mut y = at.1 as f32 - if beside { PAD * k } else { 0.0 };
        if y + ph > b as f32 - 6.0 {
            // Upwards if there is room, as every menu does.
            y = if !beside && y - ph > t as f32 { y - ph } else { b as f32 - 6.0 - ph };
        }
        x = x.min(r as f32 - 6.0 - pw).max(l as f32 + 6.0);
        y = y.max(t as f32 + 6.0);
        let whole = (pw + 2.0 * room, ph + 2.0 * room);
        let win = frame::popup(owner, (x - room) as i32, (y - room) as i32, whole.0 as i32, whole.1 as i32)?;
        let glass = Glass::new(gfx, whole)?;
        glass.style(style, pal)?;
        glass.move_to(Shape { rect: rect(room, room, pw, ph), radius: CORNER * k }, None)?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        root.Children()?.InsertAtTop(&glass.root)?;
        let target = frame::target(gfx, win, &root)?;
        let glow = Frame::new(gfx, whole, 0.0, pal.raised)?;
        let layer = gfx.layer()?;
        let sight = gfx.compositor.CreateContainerVisual()?;
        sight.SetSize(Vector2 { X: pw, Y: ph })?;
        sight.SetClip(&gfx.compositor.CreateInsetClip()?)?;
        smooth_compose::parts::glide(&sight, room, room, None)?;
        let scroller = gfx.compositor.CreateContainerVisual()?;
        scroller.Children()?.InsertAtTop(&glow.visual)?;
        scroller.Children()?.InsertAtTop(&layer.visual)?;
        sight.Children()?.InsertAtTop(&scroller)?;
        glass.content.Children()?.InsertAtTop(&sight)?;
        let most = full - ph;
        let thumb = gfx.compositor.CreateSpriteVisual()?;
        if most > 0.0 {
            thumb.SetBrush(&gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(pal.dim))?)?;
            thumb.SetSize(Vector2 { X: (2.0 * k).round(), Y: ((ph - 2.0 * CORNER * k) * ph / full).round() })?;
            sight.Children()?.InsertAtTop(&thumb)?;
        }
        let mut m = Menu { win, _target: target, glass, glow, layer, items, tops, spots, at: None, leads: None, origin: (room, room), scroller, gone: 0.0, most, thumb, size: (w, h), scale: k };
        m.paint(pal)?;
        if most > 0.0 {
            m.slide(None)?;
            smooth_compose::parts::soft_edges(gfx, &m.layer, &m.scroller.cast()?, 0.0, ph, full, 30.0 * k)?;
        }
        crate::win::visible(win, true);
        // It grows out of what was clicked.
        let from = match place {
            At::Row(_, right, y0) => (if x + pw / 2.0 > right as f32 { room } else { room + pw }, y0 as f32 - y + room),
            _ => (at.0 as f32 - x + room, at.1 as f32 - y + room),
        };
        m.glass.pop_in(from, motion.popover())?;
        m.point(None, motion)?;
        Ok(m)
    }
    pub fn paint(&self, pal: &Palette) -> Result<()> {
        let (w, h) = self.size;
        self.layer.paint(w, h, self.scale, |p| {
            let mut n = 0;
            let style = |size, col, align| Ui::style(size, 400, col, align);
            for (i, top) in self.items.iter().zip(&self.tops) {
                match i {
                    Item::Icons(v) => {
                        for (g, ..) in v {
                            p.icon(*g, self.spots[n].0, 16.0, pal.text);
                            n += 1;
                        }
                    }
                    Item::Row { glyph, pic, label, key, .. } => {
                        let r = self.spots[n].0;
                        let on = self.at == Some(n);
                        if let Some(b) = pic {
                            p.image_fit(b, rect(r.x + 11.0, r.cy() - 8.0, 16.0, 16.0), 1.0);
                        } else if let Some(g) = glyph {
                            p.icon(*g, rect(r.x + 9.0, r.y, 20.0, r.h), 15.0, if on { pal.accent } else { pal.text });
                        }
                        p.text(label, rect(r.x + 38.0, r.y, r.w - 40.0, r.h), style(SIZE, pal.text, Align::Left));
                        if *key == MORE {
                            p.icon(crate::ui::g::RIGHT, rect(r.right() - 24.0, r.y, 14.0, r.h), 10.0, pal.faint);
                            n += 1;
                            continue;
                        }
                        p.text(key, rect(r.x, r.y, r.w - 12.0, r.h), style(11.0, pal.faint, Align::Right));
                        n += 1;
                    }
                    Item::Line => {
                        let y = top + LINE / 2.0;
                        p.fill(rect(PAD + 10.0, y - 0.5, w - 2.0 * PAD - 20.0, 1.0), 0.0, pal.line);
                    }
                    Item::Head(s, ..) => {
                        p.icon(crate::ui::g::BACK, self.spots[n].0, 12.0, pal.text);
                        p.icon(super::glyph::FORWARD, self.spots[n + 1].0, 12.0, pal.text);
                        p.text(s, rect(PAD, *top, w - 2.0 * PAD, ROW), Ui::style(14.0, 600, pal.text, Align::Center));
                        n += 2;
                    }
                    Item::Words(v) => {
                        let each = (w - 2.0 * PAD) / v.len() as f32;
                        for (n, s) in v.iter().enumerate() {
                            p.text(s, rect(PAD + n as f32 * each, *top, each, WORDS), style(11.0, pal.dim, Align::Center));
                        }
                    }
                    Item::Cells(v) => {
                        for (s, _, look) in v {
                            let r = self.spots[n].0;
                            let (weight, col) = match look {
                                Look::On => {
                                    p.fill(r, 10.0, pal.accent);
                                    (600, pal.on_accent)
                                }
                                Look::Between => {
                                    p.fill(r, 10.0, pal.accent.alpha(0.25));
                                    (400, pal.text)
                                }
                                Look::Today => (600, pal.accent),
                                Look::Faint => (400, pal.faint),
                                Look::Plain => (400, pal.text),
                            };
                            p.text(s, r, Ui::style(SIZE, weight, col, Align::Center));
                            n += 1;
                        }
                    }
                }
            }
        })
    }
    /// Is a place on the screen on its glass, and not on the shadow around it?
    pub fn holds(&self, x: i32, y: i32) -> bool {
        let (ox, oy, ..) = frame::client(self.win);
        let all = rect(self.origin.0, self.origin.1, self.size.0 * self.scale, (self.size.1 * self.scale).round() - self.most);
        all.contains((x - ox) as f32, (y - oy) as f32)
    }
    /// Where the menu of a row belongs.
    pub fn next_to(&self, n: usize) -> At {
        let (ox, oy, ..) = frame::client(self.win);
        let (left, top) = (ox as f32 + self.origin.0, oy as f32 + self.origin.1 - self.gone + self.spots[n].0.y * self.scale);
        At::Row(left.round() as i32, (left + self.size.0 * self.scale).round() as i32, top.round() as i32)
    }
    /// Does this one lead to a menu of its own?
    pub fn leads_on(&self, n: usize) -> bool {
        let rows = self.items.iter().zip(&self.tops).filter(|(i, _)| matches!(i, Item::Row { key, .. } if *key == MORE));
        self.spots.get(n).is_some_and(|s| rows.into_iter().any(|(_, top)| *top == s.0.y))
    }
    /// What is at a place on the screen.
    pub fn under(&self, x: i32, y: i32) -> Option<usize> {
        if !self.holds(x, y) {
            return None;
        }
        let (ox, oy, ..) = frame::client(self.win);
        let to = |v: i32, o: i32, by: f32| ((v - o) as f32 - by) / self.scale;
        let (x, y) = (to(x, ox, self.origin.0), to(y, oy, self.origin.1 - self.gone));
        self.spots.iter().position(|s| s.0.contains(x, y))
    }
    pub fn point(&mut self, at: Option<usize>, motion: Motion) -> Result<bool> {
        if at == self.at {
            return Ok(false);
        }
        self.at = at;
        match at {
            Some(n) => {
                let r = self.spots[n].0.scale(self.scale);
                self.glow.go(r, 10.0 * self.scale, motion.follow(), motion.content_in())?;
            }
            None => self.glow.hide(motion.content_out())?,
        }
        Ok(true)
    }
    /// Turn it by so many pixels. `false` when it is all there, or at its end.
    pub fn scroll(&mut self, by: f32, motion: Motion) -> Result<bool> {
        let to = (self.gone + by).clamp(0.0, self.most).round();
        if to == self.gone {
            return Ok(false);
        }
        self.gone = to;
        self.slide(motion.follow())?;
        Ok(true)
    }
    fn slide(&self, on: Option<Spring>) -> Result<()> {
        smooth_compose::parts::glide(&self.scroller, 0.0, -self.gone, on)?;
        let (full, k) = ((self.size.1 * self.scale).round(), self.scale);
        let (high, end) = (full - self.most, CORNER * k);
        // The bar and the way it goes are as long in proportion as what is seen of the menu.
        smooth_compose::parts::glide(&self.thumb, ((self.size.0 - 4.0) * k).round(), (end + (high - 2.0 * end) * self.gone / full).round(), on)
    }
    /// Bring a row into sight that the keys have gone to.
    pub fn reveal(&mut self, n: usize, motion: Motion) -> Result<bool> {
        let r = self.spots[n].0.scale(self.scale);
        let (air, high) = (30.0 * self.scale, (self.size.1 * self.scale).round() - self.most);
        let (up, down) = (r.y - air - self.gone, r.bottom() + air - high - self.gone);
        self.scroll(if up < 0.0 { up } else { down.max(0.0) }, motion)
    }
    /// The next one with the arrow keys.
    pub fn step(&self, dx: i32, dy: i32) -> usize {
        let n = self.spots.len();
        let Some(at) = self.at else { return if dy < 0 { n - 1 } else { 0 } };
        let here = self.spots[at].0;
        let same = |i: usize| self.spots[i].0.y == here.y;
        if dx != 0 {
            let i = (at as i32 + dx).rem_euclid(n as i32) as usize;
            return if same(i) { i } else { at };
        }
        let mut i = at;
        for _ in 0..n {
            i = (i as i32 + dy).rem_euclid(n as i32) as usize;
            if !same(i) {
                break;
            }
        }
        // Into a row of pictures from below: its first.
        while i > 0 && self.spots[i - 1].0.y == self.spots[i].0.y {
            i -= 1;
        }
        i
    }
    pub fn close(self) {
        crate::win::destroy(self.win);
    }
}

#[cfg(test)]
mod tests {
    use super::next_to;
    #[test]
    fn a_menu_opens_on_the_side_that_has_room() {
        let screen = (0.0, 1000.0);
        assert_eq!(next_to(100.0, 300.0, 250.0, screen), 304.0);
        assert_eq!(next_to(700.0, 900.0, 250.0, screen), 446.0, "to the left at the right edge");
        assert_eq!(next_to(50.0, 900.0, 250.0, screen), 904.0, "room nowhere: the bigger side, and it is moved in from there");
    }
}
