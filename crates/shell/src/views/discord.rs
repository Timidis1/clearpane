//! The voice channel somebody is in, and who has just joined it.
use super::bar::Flow;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Bitmap, Shared};
use smooth_core::color::Color;
use smooth_core::config::Joins;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PIC: f32 = 22.0;
pub const H: f32 = 34.0;

pub fn room(st: &State) -> &str {
    match st.discord.room.as_ref().map(|r| r.name.as_str()) {
        Some("") | None => tr("Call"),
        Some(n) => n,
    }
}
/// The channel and its server, in words.
pub fn detail(st: &State) -> String {
    let server = st.discord.room.as_ref().map_or("", |r| r.server.as_str());
    if server.is_empty() {
        room(st).into()
    } else {
        format!("{}, {server}", room(st))
    }
}
pub fn open(st: &State) -> Option<Act> {
    let r = st.discord.room.as_ref()?;
    Some(match r.window {
        0 => Act::Toggle(What::Widget(smooth_core::config::Island::Discord)),
        w => Act::Window(w),
    })
}
/// Whoever came last, and how many came just before.
fn who(st: &State) -> Option<String> {
    let all = &st.discord.joined.as_ref()?.people;
    let last = &all.last()?.name;
    Some(if all.len() > 1 { format!("{last} +{}", all.len() - 1) } else { last.clone() })
}
/// What the island shows changes with this.
pub fn key(st: &State) -> String {
    match st.cfg.discord.joins {
        Joins::Bubble | Joins::Card => String::new(),
        _ => who(st).unwrap_or_default(),
    }
}
pub fn bubble(st: &State) -> bool {
    st.cfg.discord.joins == Joins::Bubble && st.discord.joined.is_some()
}

/// What is crossed out. Windows has no such headphones, so both are from Pictogrammers (Apache 2.0, pictogrammers.com).
#[derive(Clone, Copy)]
enum Off {
    Mic,
    Ears,
}
fn off(ui: &Ui, what: Off, r: Rect, size: f32, col: Color) {
    let tint = [col.r, col.g, col.b, col.a];
    // With the other pictures, which are gone before the graphics are when the program ends.
    let key = format!("off:{}:{:?}", what as u8, tint.map(|v| (v * 255.0).round() as u8));
    let mut icons = ui.st.icons.borrow_mut();
    let b = icons.entry(key).or_insert_with(|| {
        let png: &[u8] = match what {
            Off::Mic => include_bytes!("../../res/mic-off.png"),
            Off::Ears => include_bytes!("../../res/headphone-off.png"),
        };
        let mut p = smooth_platform::image::decode(png, 64).ok()?;
        for x in p.bgra.as_chunks_mut::<4>().0 {
            let seen = x[3] as f32 * tint[3];
            *x = [tint[2] * seen, tint[1] * seen, tint[0] * seen, seen].map(|v| v.round() as u8);
        }
        Some(Bitmap::new(p.w, p.h, p.bgra))
    });
    if let Some(b) = b {
        ui.p.image(b, r.center(size, size), 0.0, 1.0);
    }
}

pub fn picture(ui: &Ui, url: &str, name: &str, r: Rect, round: f32) {
    match Some(url).filter(|u| !u.is_empty()).and_then(|u| ui.st.icon(&format!("{}{u}", crate::icons::LINK))) {
        Some(b) => ui.p.image(&b, r, round, 1.0),
        None => {
            ui.p.fill(r, round, ui.c.track);
            let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
            ui.center(&l, r, r.h * 0.5, 600, ui.c.dim);
        }
    }
}

/// What a card says of somebody who has joined: who, and where.
pub fn words(st: &State, p: &smooth_core::discord::Person) -> (String, String) {
    (tr("{} joined").replace("{}", &p.name), detail(st))
}

fn channel(f: &mut Flow, st: &State) {
    let Some(r) = &st.discord.room else { return };
    let c = f.c;
    f.add(PIC, |ui, a| picture(ui, &r.icon, if r.server.is_empty() { &r.name } else { &r.server }, a.center(PIC, PIC), if r.server.is_empty() { PIC / 2.0 } else { 7.0 }));
    f.gap(8.0);
    if st.discord.voice.silent() {
        f.add(14.0, |ui, a| off(ui, Off::Mic, a, 14.0, c.bad));
    } else {
        f.icon(g::VOLUME[2], 13.0, c.dim);
    }
    // An upright bar has no room for names.
    if !f.down {
        f.gap(5.0);
        short(f, room(st), 13.0, 600, c.text, 180.0);
    }
}
fn short(f: &mut Flow, s: &str, size: f32, weight: u16, col: Color, most: f32) {
    let w = f.sh.measure(s, size, weight, None).0.ceil() + 1.0;
    f.add(w.min(most), |ui, r| ui.text(s, r, size, weight, col));
}
fn person(f: &mut Flow, st: &State) {
    let (Some(who), Some(p)) = (who(st), st.discord.joined.as_ref().and_then(|j| j.people.last())) else { return };
    let c = f.c;
    f.add(PIC, |ui, a| picture(ui, &p.face, &p.name, a.center(PIC, PIC), PIC / 2.0));
    if f.down {
        return;
    }
    f.gap(8.0);
    // The name stands out, wherever the language has it.
    let (before, after) = tr("{} joined").split_once("{}").unwrap_or(("", ""));
    let space = f.sh.measure("a a", 12.5, 400, None).0 - f.sh.measure("aa", 12.5, 400, None).0;
    if !before.is_empty() {
        f.text(before.trim_end(), 12.5, 400, c.dim);
        f.gap(if before.ends_with(' ') { space } else { 0.0 });
    }
    short(f, &who, 13.0, 600, c.text, 150.0);
    if !after.is_empty() {
        f.gap(if after.starts_with(' ') { space } else { 0.0 });
        f.text(after.trim_start(), 12.5, 400, c.dim);
    }
}

/// Nothing at all without a channel, so the bar has no gap.
pub fn island(f: &mut Flow, st: &State) {
    if st.discord.room.is_none() {
        return;
    }
    let (news, joins) = (st.discord.joined.is_some(), st.cfg.discord.joins);
    f.gap(9.0);
    if news && joins == Joins::Swap {
        person(f, st);
    } else {
        channel(f, st);
    }
    if news && joins == Joins::Slide {
        f.gap(11.0);
        let c = f.c;
        let line = if f.down { (18.0, 1.0) } else { (1.0, 18.0) };
        f.add(1.0, |ui, r| ui.p.fill(r.center(line.0, line.1), 0.0, c.track));
        f.gap(10.0);
        person(f, st);
    }
    f.gap(14.0);
}

fn above(f: &mut Flow, st: &State) {
    f.gap(6.0);
    person(f, st);
    f.gap(13.0);
}
pub fn size(st: &State, sh: &Shared) -> (f32, f32) {
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: H, down: false };
    above(&mut f, st);
    (f.x.ceil(), H)
}
pub fn draw(ui: &mut Ui) {
    let (st, c, sh) = (ui.st, ui.c, ui.p.shared());
    above(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h: H, down: false }, st);
}

const HEAD: f32 = 42.0;
const ROW: f32 = 42.0;
const KEYS: f32 = 74.0;
const GAP: f32 = 14.0;
const EDGE: f32 = 8.0;

pub fn panel_size(st: &State, max: f32) -> (f32, f32) {
    let rest = 36.0 + HEAD + GAP * 2.0 + KEYS;
    (340.0, (rest + st.discord.people.len() as f32 * ROW).min(max).min(rest + 8.5 * ROW))
}
/// The channel, who is in it, and what to do there.
pub fn panel(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(r) = &st.discord.room else { return };
    let mut head = a.cut_top(HEAD);
    let call = r.guild.is_empty();
    ui.spot(head.inset(-6.0, -4.0), tr("Open Discord"), 14.0, Act::Url(r.link()));
    let name = if r.server.is_empty() { room(st) } else { &r.server };
    picture(ui, &r.icon, name, head.cut_left(40.0).center(40.0, 40.0), if call { 20.0 } else { 12.0 });
    head.cut_left(12.0);
    if r.server.is_empty() {
        ui.text(room(st), head, 15.0, 600, c.text);
    } else {
        ui.text(room(st), rect(head.x, head.cy() - 20.0, head.w, 20.0), 15.0, 600, c.text);
        ui.text(&r.server, rect(head.x, head.cy() + 1.0, head.w, 18.0), 12.5, 400, c.dim);
    }
    a.cut_top(GAP);
    let keys = a.cut_bottom(KEYS);
    a.cut_bottom(GAP);
    // A little wider, so that the ring around a picture is not cut off.
    ui.out.body = Some((a.inset(-EDGE, 0.0), st.discord.people.len() as f32 * ROW));

    let v = st.discord.voice;
    let all = [
        (g::MIC, if v.silent() { tr("Unmute") } else { tr("Mute") }, v.silent(), InCall::Mute),
        (g::HEADPHONES, if v.deaf { tr("Undeafen") } else { tr("Deafen") }, v.deaf, InCall::Deafen),
        (g::SCREEN, if st.discord.streaming { tr("Stop") } else { tr("Stream") }, st.discord.streaming, InCall::Stream),
        (g::HANG_UP, tr("Leave"), false, InCall::Leave),
    ];
    for (r, (glyph, name, on, call)) in keys.columns(all.len(), 0.0).into_iter().zip(all) {
        let b = rect(r.cx() - 25.0, r.y, 50.0, 50.0);
        let (back, front) = match call {
            InCall::Leave => (c.bad, c.on_accent),
            // Not something that is off, like the other two, but something that is going on.
            InCall::Stream if on => (c.good, c.on_accent),
            _ if on => (c.text, c.on_accent),
            _ => (c.track, c.text),
        };
        ui.p.fill(b, 25.0, back);
        match call {
            InCall::Mute if on => off(ui, Off::Mic, b, 20.0, front),
            InCall::Deafen if on => off(ui, Off::Ears, b, 20.0, front),
            _ => ui.p.icon(glyph, b, 19.0, front),
        }
        // Some languages need three words for it.
        let short = match call {
            InCall::Mute if ui.p.measure(name, 12.0, 400) > r.w => {
                if on {
                    tr("Mic on")
                } else {
                    tr("Mic off")
                }
            }
            _ => name,
        };
        ui.center(short, rect(r.x, b.bottom() + 6.0, r.w, 16.0), 12.0, 400, c.dim);
        ui.spot(b, name, 25.0, Act::Call(call));
    }
}
/// Who is in the channel.
pub fn people(ui: &mut Ui) {
    let c = ui.c;
    let mut a = ui.p.area().inset(EDGE, 0.0);
    for x in &ui.st.discord.people {
        let mut r = a.cut_top(ROW);
        let face = r.cut_left(30.0).center(30.0, 30.0);
        if ui.st.discord.speaking.contains(&x.person.id) {
            for (out, wide, seen) in [(19.5, 3.0, 0.16), (18.5, 3.0, 0.3), (17.0, 2.0, 1.0)] {
                ui.p.ring(face.cx(), face.cy(), out, wide, 1.0, c.good.alpha(seen), c.good.alpha(0.0));
            }
        }
        picture(ui, &x.person.face, &x.person.name, face, 15.0);
        r.cut_left(12.0);
        // As in Discord: whoever hears nothing says nothing either.
        if x.voice.deaf {
            off(ui, Off::Ears, r.cut_right(24.0), 15.0, c.bad);
        }
        if x.voice.silent() {
            off(ui, Off::Mic, r.cut_right(24.0), 15.0, c.bad);
        }
        ui.text(&x.person.name, r, 13.5, 400, c.text);
    }
}
