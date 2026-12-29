//! The screens: a picture of how they stand, to be rearranged by hand, and what each of them can do.
use super::prefs::{List, AIR};
use super::*;
use smooth_core::color::Color;
use smooth_core::screens::{fit, Spot};
use smooth_platform::screens::{Shown, Together};

/// How high the picture is, and the room around the screens in it.
const HIGH: f32 = 196.0;
const EDGE: f32 = 16.0;

/// The one the page is about.
pub fn chosen(d: &Desk) -> usize {
    d.screens.screens.iter().position(|s| s.name == d.screen).unwrap_or(0)
}
pub fn spots(d: &Desk) -> Vec<Spot> {
    d.screens.screens.iter().map(|s| s.at).collect()
}
/// How much smaller the screens are in the picture, and where 0, 0 is. `w`: the width of the window.
pub fn picture(d: &Desk, w: f32) -> (f32, f32, f32) {
    let (k, x, y) = fit(&spots(d), w - 2.0 * EDGE, HIGH - 2.0 * EDGE);
    (k, x + EDGE, y + EDGE)
}
fn size(w: u32, h: u32) -> String {
    format!("{w} × {h}")
}
fn turn(n: u32) -> &'static str {
    match n {
        0 => tr("Landscape"),
        1 => tr("Portrait"),
        2 => tr("Landscape, flipped"),
        _ => tr("Portrait, flipped"),
    }
}
fn called(s: &Shown, n: usize) -> String {
    match () {
        _ if s.own => tr("Built-in screen").into(),
        _ if s.title.is_empty() => format!("{} {}", tr("Display"), n + 1),
        _ => s.title.clone(),
    }
}
/// The sizes, the largest first.
pub fn sizes(s: &Shown) -> Vec<(u32, u32)> {
    let mut v: Vec<_> = s.modes.iter().map(|m| (m.0, m.1)).collect();
    v.dedup();
    v
}
/// How often a second it can show this size.
pub fn rates(s: &Shown, w: u32, h: u32) -> Vec<u32> {
    s.modes.iter().filter(|m| (m.0, m.1) == (w, h)).map(|m| m.2).collect()
}

pub(super) fn rows(l: &mut List) {
    let st = l.ui.st;
    let d = &st.desk;
    let all = &d.screens;
    if all.screens.is_empty() {
        return l.note(tr("Looking…"));
    }
    let set = Act::Desk;
    let gl = IconRef::Glyph;
    let many = all.screens.len() > 1;
    stage(l);
    let n = chosen(d);
    let s = &all.screens[n];
    let (w, h) = (s.at.w as u32, s.at.h as u32);
    l.y += 8.0;
    let what = if s.main && many { tr("Main screen") } else { "" };
    if many {
        l.button(gl(g::SCREEN), &called(s, n), what, tr("Identify"), Kind::Normal, set(Do::Identify));
        if !s.main && all.together == Together::Extend {
            l.button(gl(g::HOME), tr("Main screen"), "", tr("Use this one"), Kind::Normal, set(Do::Main));
        }
    } else {
        l.row(gl(g::SCREEN), &called(s, n), what, 0.0);
    }
    if let Some(b) = st.screens.iter().find(|b| b.monitor == s.monitor) {
        l.slider(g::SUN, tr("Brightness"), b.level, Slide::Brightness(b.monitor));
    }
    if let Some(on) = s.hdr {
        l.switch(g::PICTURE, "HDR", "", on, set(Do::Hdr(!on)));
    }
    let hint = |now: bool, best: String| if now { String::new() } else { tr("Recommended: {}").replace("{}", &best) };

    let v: Vec<_> = sizes(s).into_iter().map(|(a, b)| (size(a, b), (a, b) == (w, h), set(Do::Size(a, b)))).collect();
    let sub = s.best.filter(|b| v.iter().any(|x| x.0 == size(b.0, b.1))).map_or(String::new(), |b| hint(b == (w, h), size(b.0, b.1)));
    l.choose("size", glyph::MAXIMIZE, tr("Resolution"), &sub, &size(w, h), &v);

    let v: Vec<_> = rates(s, w, h).into_iter().map(|r| (format!("{r} Hz"), r == s.hz, set(Do::Rate(r)))).collect();
    l.choose("rate", g::SPEED, tr("Refresh rate"), "", &format!("{} Hz", s.hz), &v);

    let percent = |n: u32| smooth_core::i18n::percent(n);
    let v: Vec<_> = s.scales.iter().map(|p| (percent(*p), *p == s.scale, set(Do::Scale(*p)))).collect();
    let sub = if s.best_scale == 0 { String::new() } else { hint(s.scale == s.best_scale, percent(s.best_scale)) };
    l.choose("scale", g::TEXT, tr("Scale"), &sub, &percent(s.scale), &v);

    let v: Vec<_> = (0..4).map(|t| (turn(t).to_string(), t == s.turn, set(Do::Turn(t)))).collect();
    l.choose("turn", g::REFRESH, tr("Orientation"), "", turn(s.turn), &v);

    if all.plugged > 1 {
        l.section(tr("Several screens"));
        for (t, name) in [(Together::Extend, tr("Extend the desktop")), (Together::Duplicate, tr("Show the same on all")), (Together::One, tr("Use only this one"))] {
            let gl = match t {
                Together::Extend => super::glyph::SWAP,
                Together::Duplicate => g::COPY,
                Together::One => g::SCREEN,
            };
            l.one_of(gl, name, "", all.together == t, set(Do::Together(t)));
        }
    }
}

/// The screens as they stand. They look like themselves: with the wallpaper, and with their number.
fn stage(l: &mut List) {
    let Some(a) = l.take(HIGH + 6.0) else { return };
    let a = rect(a.x, a.y + 4.0, a.w, HIGH);
    let (c, st) = (l.ui.c, l.ui.st);
    let d = &st.desk;
    l.ui.p.fill(a, 16.0, c.well);
    let (k, x, y) = picture(d, a.w);
    let on = chosen(d);
    let held = d.carry.map(|c| c.0);
    // What is being carried lies on top.
    let mut order: Vec<usize> = (0..d.screens.screens.len()).collect();
    order.sort_by_key(|i| (Some(*i) == held, *i == on));
    for i in order {
        let s = &d.screens.screens[i];
        let (dx, dy) = d.carry.filter(|c| c.0 == i).map_or((0.0, 0.0), |c| (c.1, c.2));
        let r = rect(a.x + x + s.at.x as f32 * k + dx, a.y + y + s.at.y as f32 * k + dy, s.at.w as f32 * k, s.at.h as f32 * k).inset(2.0, 2.0);
        let round = (r.h * 0.08).min(9.0);
        match st.desktops.values().next() {
            Some(b) => l.ui.p.image(b, r, round, 1.0),
            None => l.ui.p.fill(r, round, c.track),
        }
        // Without an edge a black wallpaper is only a hole.
        l.ui.p.stroke(r, round, 1.0, Color::WHITE.alpha(0.18));
        if i == on {
            l.ui.p.stroke(r, round, 2.5, c.accent);
        }
        if s.main {
            // The bar is on the main one.
            let bar = rect(r.cx() - r.w * 0.19, r.bottom() - r.h * 0.11, r.w * 0.38, r.h * 0.055);
            l.ui.p.fill(bar, bar.h / 2.0, Color::BLACK.alpha(0.55));
            l.ui.p.fill(bar, bar.h / 2.0, Color::WHITE.alpha(0.3));
        }
        if d.screens.screens.len() > 1 {
            let q = (r.h * 0.4).min(44.0);
            let b = r.center(q, q);
            l.ui.p.fill(b, q * 0.26, Color::BLACK.alpha(0.6));
            l.ui.center(&(i + 1).to_string(), b, q * 0.5, 600, Color::WHITE);
        }
        let name = called(s, i);
        l.ui.spot(r, &format!("{}, {name}", i + 1), round, Act::Desk(Do::Screen(i))).role = Role::Radio(i == on);
    }
}

/// What was changed is only being tried. Takes its room from `a`.
pub fn trial(ui: &mut Ui, a: &mut Rect) {
    let Some(left) = ui.st.desk.trial else { return };
    let r = a.cut_bottom(62.0);
    let r = rect(r.x + AIR, r.y + 6.0, r.w - 2.0 * AIR, 50.0);
    let c = ui.c;
    ui.p.fill(r, 15.0, c.raised);
    let mut b = r.inset(9.0, 9.0);
    for (label, kind, act) in [(tr("Keep the change"), Kind::Primary, Do::Keep), (tr("Undo"), Kind::Normal, Do::Undo)] {
        let w = ui.p.measure(label, 13.0, 600).ceil() + 34.0;
        ui.button(b.cut_right(w), None, label, kind, Act::Desk(act));
        b.cut_right(8.0);
    }
    ui.text(&tr("Goes back by itself in {} s").replace("{}", &left.to_string()), rect(b.x + 8.0, b.y, b.w - 8.0, b.h), 13.5, 600, c.text);
}

/// Made-up screens for pictures of it.
pub fn demo(st: &mut State) {
    let one = |name: &str, title: &str, at: Spot, main| Shown {
        name: name.into(),
        title: title.into(),
        monitor: main as isize,
        at,
        main,
        hz: 144,
        modes: vec![(2560, 1440, 144), (2560, 1440, 60), (1920, 1080, 144), (1920, 1080, 60), (1600, 900, 60), (1280, 720, 60)],
        best: Some((2560, 1440)),
        scale: 100,
        scales: vec![100, 125, 150, 175, 200],
        best_scale: 125,
        hdr: main.then_some(true),
        ..Default::default()
    };
    let (w, h) = (2560, 1440);
    st.desk.screens.screens = vec![one("1", "LG ULTRAGEAR", Spot { x: 0, y: 0, w, h }, true), one("2", "DELL S2722", Spot { x: w, y: 180, w: 1920, h: 1080 }, false)];
    st.desk.screens.plugged = 2;
    st.desk.open.insert("size".into());
    st.desk.trial = Some(12);
    st.screens = vec![smooth_platform::power::Screen { monitor: 1, level: 0.7 }];
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_picture_keeps_every_screen_inside() {
        let mut st = State::new(Default::default(), smooth_platform::util::system_look());
        demo(&mut st);
        for w in [420.0, 640.0, 1500.0] {
            let (k, x, y) = picture(&st.desk, w);
            for s in spots(&st.desk) {
                let (l, t) = (x + s.x as f32 * k, y + s.y as f32 * k);
                assert!(l >= EDGE - 0.1 && t >= EDGE - 0.1 && l + s.w as f32 * k <= w - EDGE + 0.1 && t + s.h as f32 * k <= HIGH - EDGE + 0.1);
            }
        }
        let s = &st.desk.screens.screens[0];
        assert_eq!((sizes(s).len(), rates(s, 1920, 1080)), (4, vec![144, 60]));
    }
}
