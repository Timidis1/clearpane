//! The voice channel somebody is in, and who has just joined it.
use super::bar::Flow;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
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
    Some(if r.window == 0 { Act::Url(r.link()) } else { Act::Window(r.window) })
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
    f.icon(g::VOLUME[2], 13.0, c.dim);
    f.gap(5.0);
    short(f, room(st), 13.0, 600, c.text, 180.0);
}
fn short(f: &mut Flow, s: &str, size: f32, weight: u16, col: smooth_core::color::Color, most: f32) {
    let w = f.sh.measure(s, size, weight, None).0.ceil() + 1.0;
    f.add(w.min(most), |ui, r| ui.text(s, r, size, weight, col));
}
fn person(f: &mut Flow, st: &State) {
    let (Some(who), Some(p)) = (who(st), st.discord.joined.as_ref().and_then(|j| j.people.last())) else { return };
    let c = f.c;
    f.add(PIC, |ui, a| picture(ui, &p.face, &p.name, a.center(PIC, PIC), PIC / 2.0));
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
        f.add(1.0, |ui, r| ui.p.fill(rect(r.x, r.cy() - 9.0, 1.0, 18.0), 0.0, c.track));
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
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: H };
    above(&mut f, st);
    (f.x.ceil(), H)
}
pub fn draw(ui: &mut Ui) {
    let (st, c, sh) = (ui.st, ui.c, ui.p.shared());
    above(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h: H }, st);
}
