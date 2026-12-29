//! A menu of glass, in a window of its own so that it may reach over the edge.
use super::{frame, Act};
use crate::ui::Ui;
use smooth_compose::parts::Frame;
use smooth_compose::{Align, Bitmap, Gfx, Glass, GlassStyle, Layer, Shape};
use smooth_core::color::Palette;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::rc::Rc;
use windows::core::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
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
    /// Of the glass in the window, in pixels.
    origin: (f32, f32),
    size: (f32, f32),
    scale: f32,
}

impl Menu {
    #[allow(clippy::too_many_arguments)]
    pub fn open(gfx: &Rc<Gfx>, owner: isize, items: Vec<Item>, at: (i32, i32), centred: bool, style: &GlassStyle, pal: &Palette, motion: Motion, k: f32) -> Result<Menu> {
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
        let (pw, ph) = ((w * k).round(), (h * k).round());
        let room = (style.shadow_reach * 1.2).ceil();
        let (l, t, r, b) = frame::work_area(at.0, at.1);
        let mut x = at.0 as f32 - if centred { pw / 2.0 } else { 0.0 };
        let mut y = at.1 as f32;
        if y + ph > b as f32 - 6.0 {
            // Upwards if there is room, as every menu does.
            y = if y - ph > t as f32 { y - ph } else { b as f32 - 6.0 - ph };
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
        smooth_compose::parts::glide(&layer.visual, room, room, None)?;
        glass.content.Children()?.InsertAtTop(&glow.visual)?;
        glass.content.Children()?.InsertAtTop(&layer.visual)?;
        let mut m = Menu { win, _target: target, glass, glow, layer, items, tops, spots, at: None, origin: (room, room), size: (w, h), scale: k };
        m.paint(pal)?;
        crate::win::visible(win, true);
        let from = (at.0 as f32 - x + room, at.1 as f32 - y + room);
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
    /// What is at a place on the screen.
    pub fn under(&self, x: i32, y: i32) -> Option<usize> {
        let (ox, oy, ..) = frame::client(self.win);
        let to = |v: i32, o: i32, by: f32| ((v - o) as f32 - by) / self.scale;
        let (x, y) = (to(x, ox, self.origin.0), to(y, oy, self.origin.1));
        self.spots.iter().position(|s| s.0.contains(x, y))
    }
    pub fn point(&mut self, at: Option<usize>, motion: Motion) -> Result<bool> {
        if at == self.at {
            return Ok(false);
        }
        self.at = at;
        match at {
            Some(n) => {
                let r = self.spots[n].0.scale(self.scale).offset(self.origin.0, self.origin.1);
                self.glow.go(r, 10.0 * self.scale, motion.follow(), motion.content_in())?;
            }
            None => self.glow.hide(motion.content_out())?,
        }
        Ok(true)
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
