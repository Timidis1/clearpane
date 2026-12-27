//! The panel of the teams somebody follows.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::Island;
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, long_date, plural, tr, weekday, weekday_short};
use smooth_core::sports::{self, Game, Phase, Side, Team};
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const HEAD: f32 = 34.0;
const GAME: f32 = 74.0;
const IDLE: f32 = 50.0;
const GAP: f32 = 8.0;
/// The line between what was and what is to come.
const RULE: f32 = 13.0;

/// The teams with nothing in the list of games.
fn idle<'a>(st: &'a State, list: &[&Game]) -> Vec<&'a Team> {
    st.cfg.sports.teams.iter().filter(|t| !list.iter().any(|g| t.plays(g))).collect()
}
fn games(st: &State) -> Vec<&Game> {
    sports::all(st.sports.as_deref().unwrap_or_default(), &st.cfg.sports.teams, st.now)
}
/// The first game that is still to come, if others stand before it.
fn turn(list: &[&Game]) -> Option<usize> {
    list.iter().position(|g| !matches!(g.phase, Phase::Live | Phase::Over)).filter(|n| *n > 0)
}
fn height(st: &State) -> f32 {
    let list = games(st);
    let rule = if turn(&list).is_some() { RULE } else { 0.0 };
    list.len() as f32 * (GAME + GAP) + rule + idle(st, &list).len() as f32 * (IDLE + GAP) - GAP
}
fn nothing(st: &State) -> bool {
    st.cfg.sports.teams.is_empty() || st.sports.is_none()
}
pub fn size(st: &State, max: f32) -> (f32, f32) {
    (400.0, (PAD * 2.0 + HEAD + if nothing(st) { 150.0 } else { height(st) }).min(max).min(620.0))
}

/// When it starts, short enough for the bar.
pub fn when(st: &State, g: &Game) -> String {
    let (day, today) = (Date::of(g.start), Date::of(st.now));
    let clock = if g.open { String::new() } else { st.clock(minutes(g.start)) };
    match day.days() - today.days() {
        0 if g.open => tr("Today").into(),
        0 => clock,
        n @ 7.. => tr("in {}").replace("{}", &plural(n as u64, "day", "days")),
        _ => format!("{} {clock}", weekday_short(day.weekday())).trim_end().into(),
    }
}
fn day_name(st: &State, g: &Game) -> String {
    let (day, today) = (Date::of(g.start), Date::of(st.now));
    match day.days() - today.days() {
        0 => tr("Today").into(),
        -1 => tr("Yesterday").into(),
        1..7 => capital(weekday(day.weekday())),
        _ => capital(&long_date(day)),
    }
}
/// How a game stands, in one line.
pub fn state(st: &State, g: &Game) -> String {
    match g.phase {
        Phase::Before => when(st, g),
        Phase::Live if g.note.is_empty() => tr("Live now").into(),
        Phase::Live => g.note.clone(),
        Phase::Over => tr("Final").into(),
        Phase::Postponed => tr("Postponed").into(),
        Phase::Cancelled => tr("Cancelled").into(),
    }
}
/// The rank and the record, as far as there are any: `6` or `#6`, and `(15-0)`.
fn standing(st: &State, s: &Side) -> [String; 2] {
    let sign = if st.cfg.sports.rank_sign { "#" } else { "" };
    [s.rank.map_or(String::new(), |r| format!("{sign}{r}")), if s.record.is_empty() { String::new() } else { format!("({})", s.record) }]
}
/// The room for a rank between the logo and the name. Every team has it, so that all names begin at one line, unless nobody in the list has a rank.
fn slot(ui: &Ui, list: &[&Game]) -> f32 {
    let ranked = list.iter().any(|g| g.sides().iter().any(|s| s.rank.is_some()));
    let widest = if ui.st.cfg.sports.rank_sign { "#88" } else { "88" };
    if ranked {
        ui.p.measure(widest, 11.5, 400).ceil() + 1.0
    } else {
        0.0
    }
}
/// The logo and the rank. What is left of `l` is for the name.
fn head(ui: &Ui, t: &Team, rank: &str, l: &mut Rect, slot: f32) {
    logo(ui, t, l.cut_left(20.0).center(20.0, 20.0));
    if slot > 0.0 {
        l.cut_left(4.0);
        let r = l.cut_left(slot);
        ui.right(rank, rect(r.x, r.y + 0.5, r.w, r.h), 11.5, 400, ui.c.faint);
        l.cut_left(7.0);
    } else {
        l.cut_left(9.0);
    }
}
/// All of it in words.
pub fn describe(st: &State, g: &Game) -> String {
    let side = |s: &Side| {
        let [rank, record] = standing(st, s);
        [&rank, &s.team.name, &record, &s.score].into_iter().filter(|x| !x.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" ")
    };
    let [a, b] = g.sides().map(side);
    format!("{a} – {b}, {}", state(st, g))
}
pub fn logo(ui: &Ui, t: &Team, r: Rect) {
    if !ui.p.sees(r) {
        return;
    }
    let picture = if t.logo.is_empty() { None } else { ui.st.icon(&crate::icons::logo_key(&t.logo, ui.c.dark)) };
    match picture {
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => letter(ui.p, &ui.c, &t.short, r),
    }
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    head.h = 24.0;
    ui.icon_button(rect(head.right() - 26.0, head.y - 3.0, 30.0, 30.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Sports)));
    ui.text(tr("Sports"), rect(head.x, head.y, head.w - 36.0, head.h), 15.0, 600, ui.c.text);
    if st.cfg.sports.teams.is_empty() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::STAR, tr("No teams yet"), tr("Choose the teams you want to follow"));
        ui.button(foot, None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Sports)));
    } else if st.sports.is_none() {
        ui.empty(a, g::STAR, tr("Nothing to show yet"), "");
    } else {
        ui.out.body = Some((a, height(st)));
    }
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    let list = games(st);
    let turn = turn(&list);
    let slot = slot(ui, &list);
    for (n, g) in list.iter().enumerate() {
        if turn == Some(n) {
            let r = a.cut_top(RULE);
            ui.p.fill(rect(r.x + 4.0, r.y + (RULE - GAP) / 2.0 - 0.75, r.w - 8.0, 1.5), 0.75, ui.c.text.alpha(0.22));
        }
        // The scores stand in one column. Without them every card can give the names what it does not need.
        let w = if scored(g) { list.iter().filter(|g| scored(g)).map(|g| width(ui, g)).fold(0.0, f32::max) } else { width(ui, g) };
        game(ui, a.cut_top(GAME), g, w, slot);
        a.cut_top(GAP);
    }
    for t in idle(st, &list) {
        let r = a.cut_top(IDLE);
        a.cut_top(GAP);
        ui.card(r);
        let mut q = r.inset(14.0, 0.0);
        head(ui, t, "", &mut q, slot);
        let none = tr("No game scheduled");
        let w = ui.p.measure(none, 12.0, 400) + 6.0;
        ui.right(none, q.cut_right(w), 12.0, 400, ui.c.faint);
        ui.text(&t.name, q, 13.0, 600, ui.c.text);
    }
}

fn scored(g: &Game) -> bool {
    matches!(g.phase, Phase::Live | Phase::Over)
}
/// What stands on the right: how it stands or when it starts, and the contest or the day.
fn times(st: &State, g: &Game) -> [String; 2] {
    let first = match g.phase {
        Phase::Before if g.open => String::new(),
        Phase::Before => st.clock(minutes(g.start)),
        _ => state(st, g),
    };
    [first, if g.phase == Phase::Live { g.contest.replace("NCAA Women's", "NCAAW") } else { day_name(st, g) }]
}
fn width(ui: &Ui, g: &Game) -> f32 {
    let [first, second] = times(ui.st, g);
    let dot = if g.phase == Phase::Live { 14.0 } else { 0.0 };
    (ui.p.measure(&first, 13.0, 600) + dot).max(ui.p.measure(&second, 11.5, 400)).ceil().min(122.0) + 2.0
}
fn game(ui: &mut Ui, r: Rect, g: &Game, w: f32, slot: f32) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let sides = g.sides();
    let mine = sides.map(|s| st.cfg.sports.teams.iter().any(|t| t.same(&s.team)));
    let won = g.won();
    if let Some(won) = won {
        // An outline, green for a win and red for a loss. Between two of them each has the colour at its own line.
        let tint = |n: usize, a: f32| if won[n] { c.good } else { c.bad }.alpha(a);
        let edge = |stops: &[(f32, Color)]| ui.p.stroke_gradient(r, 16.0, 1.0, stops);
        match mine {
            [true, true] => edge(&[(0.3, tint(0, 0.6)), (0.7, tint(1, 0.6))]),
            [true, false] => edge(&[(0.0, tint(0, 0.6)), (1.0, tint(0, 0.15))]),
            [false, true] => edge(&[(0.0, tint(1, 0.6)), (1.0, tint(1, 0.15))]),
            _ => {}
        }
    }
    let mut q = r.inset(14.0, 11.0);
    let live = g.phase == Phase::Live;
    let [first, second] = times(st, g);
    let mut right = q.cut_right(w);
    q.cut_right(10.0);
    let top = right.cut_top(26.0);
    let w = ui.p.measure(&first, 13.0, 600).min(top.w - if live { 14.0 } else { 0.0 });
    if live {
        ui.p.circle(top.right() - w - 10.0, top.cy(), 3.5, c.bad);
    }
    ui.right(&first, rect(top.right() - w - 1.0, top.y, w + 1.0, top.h), 13.0, 600, c.text);
    ui.right(&second, right, 11.5, 400, c.dim);
    for (n, s) in sides.into_iter().enumerate() {
        let mut l = q.cut_top(26.0);
        let [rank, record] = standing(st, s);
        head(ui, &s.team, &rank, &mut l, slot);
        // Who won stands out.
        let lost = won.is_some_and(|w| !w[n]);
        let col = if lost { c.dim } else { c.text };
        if !s.score.is_empty() {
            let w = ui.p.measure(&s.score, 15.0, 600).max(20.0) + 2.0;
            ui.right(&s.score, l.cut_right(w), 15.0, 600, col);
            l.cut_right(6.0);
        }
        let weight = if mine[n] { 600 } else { 400 };
        let name = ui.p.measure(&s.team.name, 13.0, weight).ceil() + 1.0;
        ui.text(&s.team.name, rect(l.x, l.y, name.min(l.w), l.h), 13.0, weight, col);
        // The name comes first: the record is left out where both do not fit.
        let w = ui.p.measure(&record, 11.5, 400).ceil() + 1.0;
        if !record.is_empty() && name + 6.0 + w <= l.w {
            ui.text(&record, rect(l.x + name + 6.0, l.y + 0.5, w, l.h), 11.5, 400, c.faint);
        }
    }
    if !g.link.is_empty() {
        let words = describe(st, g);
        ui.spot(r, &words, 16.0, Act::Url(g.link.clone())).detail = g.contest.clone();
    }
}

/// What the island says to those who cannot see it, and to everybody who points at it.
pub fn detail(st: &State) -> String {
    main(st).map_or(String::new(), |g| describe(st, g))
}
/// The games that take turns on the bar.
pub fn turns(st: &State) -> Vec<&Game> {
    sports::turns(st.sports.as_deref().unwrap_or_default(), &st.cfg.sports.teams, st.now)
}
fn place(st: &State, list: &[&Game]) -> usize {
    // By name and not by number: others may come and go meanwhile.
    st.sports_turn.as_ref().and_then(|t| list.iter().position(|g| g.league == t.0 && g.id == t.1)).unwrap_or(0)
}
/// The one whose turn it is.
pub fn main(st: &State) -> Option<&Game> {
    let list = turns(st);
    list.get(place(st, &list)).copied()
}
/// The one that comes after it.
pub fn after(st: &State) -> Option<(String, String)> {
    let list = turns(st);
    let g = list.get((place(st, &list) + 1) % list.len().max(1))?;
    Some((g.league.clone(), g.id.clone()))
}
/// Somebody wants to see scores: the island is there and has something to ask for.
pub fn wanted(st: &State) -> bool {
    st.cfg.bar.order.contains(&Island::Sports) && !st.cfg.sports.teams.is_empty()
}
