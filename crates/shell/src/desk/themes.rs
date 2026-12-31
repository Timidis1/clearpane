//! Themes and colours: ready-made ones with their pictures, the accent, and light or dark for each half of Windows.
use super::prefs::List;
use super::*;
use smooth_core::color::{rgb, Color};
use smooth_core::theme::COLOURS;

/// What stands in the sliders before anybody touched them. A grey one would leave nothing to see in them.
pub fn start(c: u32) -> (f32, f32, f32) {
    let (h, s, l) = rgb(c).hsl();
    if s < 0.05 || !(0.05..0.95).contains(&l) {
        (210.0, 0.75, 0.5)
    } else {
        (h, s, l)
    }
}
pub fn mixed((h, s, l): (f32, f32, f32)) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    let c = Color::from_hsl(h, s, l);
    q(c.r) << 16 | q(c.g) << 8 | q(c.b)
}
fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

pub(super) fn rows(l: &mut List) {
    let st = l.ui.st;
    let c = &st.desk.colours;
    let set = |d: Do| Act::Desk(d);
    l.section(tr("Accent"));
    l.switch(g::PICTURE, tr("Take it from the wallpaper"), "", c.auto, set(if c.auto { Do::Accent(c.accent) } else { Do::AutoAccent }));
    swatches(l, &COLOURS);
    if !c.recent.is_empty() {
        let v = &c.recent[..c.recent.len().min(6)];
        if let Some(r) = l.row(IconRef::Glyph(g::CLOCK), tr("Recent"), "", v.len() as f32 * 36.0) {
            for (n, x) in v.iter().enumerate() {
                swatch(l.ui, rect(r.right() - (v.len() - n) as f32 * 36.0 + 8.0, r.cy() - 14.0, 28.0, 28.0), *x);
            }
        }
    }
    own(l);
    let where_dark = if c.windows_dark { "" } else { tr("Only while Start and the taskbar are dark") };
    l.switch(g::APPS, tr("Show it on Start and the taskbar"), where_dark, c.on_taskbar, set(Do::ShowAccent(false, !c.on_taskbar)));
    l.switch(super::glyph::TITLE_BAR, tr("Show it on title bars and borders"), "", c.on_titles, set(Do::ShowAccent(true, !c.on_titles)));
    l.section(tr("Light or dark"));
    for (gl, name, apps, dark) in [(g::APPS, tr("Start and taskbar"), false, c.windows_dark), (super::glyph::TITLE_BAR, tr("Apps"), true, c.apps_dark)] {
        l.pick(gl, name, &[(tr("Light").into(), !dark, set(Do::Dark(apps, false))), (tr("Dark").into(), dark, set(Do::Dark(apps, true)))]);
    }
    l.switch(g::STASH, tr("Transparent windows"), "", st.look.transparency, set(Do::Transparency(!st.look.transparency)));
}

/// Every theme with its wallpaper, and a small window in its colours.
pub(super) fn tiles(l: &mut List) {
    let st = l.ui.st;
    let all = &st.desk.colours.themes;
    let gap = 14.0;
    let across = ((l.w + gap) / 158.0).floor().max(2.0) as usize;
    let w = (l.w - (across - 1) as f32 * gap) / across as f32;
    let h = (w * 0.58).round();
    for (row, some) in all.chunks(across).enumerate() {
        // A long name takes a second line rather than being cut.
        let names = some.iter().map(|t| l.ui.p.shared().measure(&t.name, 12.5, 600, Some(w)).1).fold(0.0, f32::max);
        let Some(r) = l.take(h + names + 20.0) else { continue };
        let c = l.ui.c;
        for (n, t) in some.iter().enumerate() {
            let r = rect(r.x + n as f32 * (w + gap), r.y + 4.0, w, h);
            tile(l.ui, r, t);
            l.ui.para(&t.name, rect(r.x + 1.0, r.bottom() + 8.0, w, names), 12.5, if t.on { c.text } else { c.dim });
            l.ui.spot(r, &t.name, 10.0, Act::Desk(Do::Theme(row * across + n))).role = Role::Radio(t.on);
        }
    }
}

/// The desktop as it is, and beside it the first few themes.
pub(super) fn head(l: &mut List) {
    let st = l.ui.st;
    let all = &st.desk.colours.themes;
    let gap = 12.0;
    let w = ((l.w - 3.0 * gap) / 5.0).floor();
    let h = (w * 0.62).round();
    let Some(r) = l.take(2.0 * h + gap + 16.0) else { return };
    let c = l.ui.c;
    let big = rect(r.x, r.y + 4.0, l.w - 3.0 * (w + gap), 2.0 * h + gap);
    let paper = st.desk.facts.paper.as_ref().and_then(|p| st.icon(&format!("wall:{p}")));
    match st.desktops.values().next().or(paper.as_ref()) {
        Some(b) => l.ui.p.image(b, big, 14.0, 1.0),
        None => l.ui.p.fill(big, 14.0, c.track),
    }
    l.ui.p.stroke(big, 14.0, 1.0, c.line);
    l.ui.spot(big, tr("Background"), 14.0, Act::Desk(Do::Go(Topic::Paper)));
    for (n, t) in all.iter().take(6).enumerate() {
        let r = rect(big.right() + gap + (n % 3) as f32 * (w + gap), big.y + (n / 3) as f32 * (h + gap), w, h);
        tile(l.ui, r, t);
        l.ui.spot(r, &t.name, 10.0, Act::Desk(Do::Theme(n))).role = Role::Radio(t.on);
    }
}
/// A theme: its wallpaper, and a small window in its colours.
fn tile(ui: &mut Ui, r: Rect, t: &smooth_platform::themes::Choice) {
    let (st, c, w, h) = (ui.st, ui.c, r.w, r.h);
    let looks = t.looks.clone().unwrap_or_default();
    let paper = if t.on { st.desk.facts.paper.clone().unwrap_or_default() } else { looks.wallpaper.clone() };
    match st.icon(&format!("wall:{paper}")).filter(|_| !paper.is_empty()) {
        Some(b) if ui.p.sees(r) => ui.p.image(&b, r, 10.0, 1.0),
        _ => ui.p.fill(r, 10.0, if looks.dark { rgb(0x0c0c0e) } else { rgb(0xc9ced8) }),
    }
    ui.p.stroke(r, 10.0, 1.0, c.line);
    let (dark, tint) = if t.on { (st.desk.colours.apps_dark, Some(st.desk.colours.accent)) } else { (looks.dark, looks.colour) };
    let p = rect(r.right() - w * 0.46 - 8.0, r.bottom() - h * 0.46 - 8.0, w * 0.46, h * 0.46);
    let (glass, ink) = if dark { (rgb(0x26262b), Color::WHITE) } else { (rgb(0xf6f6f9), Color::BLACK) };
    ui.p.fill(p, 6.0, glass);
    ui.p.stroke(p, 6.0, 1.0, ink.alpha(0.18));
    ui.p.fill(rect(p.x + 8.0, p.y + 9.0, p.w * 0.5, 4.0), 2.0, ink.alpha(0.5));
    ui.p.fill(rect(p.x + 8.0, p.y + 17.0, p.w * 0.32, 4.0), 2.0, ink.alpha(0.25));
    if let Some(x) = tint {
        let b = rect(p.right() - p.w * 0.36 - 7.0, p.bottom() - 15.0, p.w * 0.36, 8.0);
        ui.p.fill(b, 4.0, rgb(x));
        ui.p.stroke(b, 4.0, 1.0, ink.alpha(0.22));
    }
    if t.on {
        ui.p.stroke(r.inset(-3.5, -3.5), 13.0, 2.5, c.accent);
    }
}

fn swatch(ui: &mut Ui, r: Rect, x: u32) {
    let col = &ui.st.desk.colours;
    let on = !col.auto && col.accent == x;
    let c = ui.c;
    ui.p.fill(r, 8.0, rgb(x));
    ui.p.stroke(r, 8.0, 1.0, c.text.alpha(0.12));
    if on {
        ui.p.stroke(r.inset(-3.0, -3.0), 11.0, 2.0, c.text);
        ui.p.icon(g::CHECK, r, 12.0, if rgb(x).contrast(Color::WHITE) > 2.6 { Color::WHITE } else { Color::BLACK });
    }
    ui.spot(r, &hex(x), 8.0, Act::Desk(Do::Accent(x))).role = Role::Radio(on);
}
fn swatches(l: &mut List, v: &[u32]) {
    let (size, gap) = (28.0, 8.0);
    // Only as many in a row as leave no short last one.
    let most = ((l.w + gap) / (size + gap)).floor().max(1.0) as usize;
    let across = (1..=most).rev().find(|n| v.len().is_multiple_of(*n)).unwrap_or(most);
    let gap = ((l.w - across as f32 * size) / (across.max(2) - 1) as f32).min(14.0);
    l.y += 4.0;
    for some in v.chunks(across) {
        let Some(r) = l.take(size + 8.0) else { continue };
        for (n, x) in some.iter().enumerate() {
            swatch(l.ui, rect(r.x + n as f32 * (size + gap), r.y, size, size), *x);
        }
    }
    l.y += 4.0;
}
/// Any colour there is.
fn own(l: &mut List) {
    const KEY: &str = "own";
    let st = l.ui.st;
    let open = st.desk.open.contains(KEY);
    let mix = st.desk.mix.unwrap_or(start(st.desk.colours.accent));
    let now = if open { mixed(mix) } else { st.desk.colours.accent };
    if let Some(r) = l.row(IconRef::Glyph(g::PICKER), tr("Your own color"), "", 130.0) {
        let c = l.ui.c;
        l.ui.right(&hex(now), rect(r.right() - 130.0, r.y, 72.0, r.h), 13.0, 400, c.dim);
        let s = rect(r.right() - 50.0, r.cy() - 10.0, 20.0, 20.0);
        l.ui.p.fill(s, 6.0, rgb(now));
        l.ui.p.stroke(s, 6.0, 1.0, c.text.alpha(0.18));
        l.ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - 18.0, r.y, 18.0, r.h), 11.0, c.dim);
        l.ui.spot(super::prefs::card(r), tr("Your own color"), super::prefs::ROUND, Act::Desk(Do::Unfold(KEY.into()))).detail = hex(now);
    }
    if !open {
        return;
    }
    let (h, s, b) = mix;
    let at = |v: f32| v / 6.0;
    let hues: Vec<_> = (0..=6).map(|i| (at(i as f32), Color::from_hsl((i * 60 % 360) as f32, 1.0, 0.5))).collect();
    let full = [(0.0, Color::from_hsl(h, 0.0, b)), (1.0, Color::from_hsl(h, 1.0, b))];
    let light = [(0.0, Color::BLACK), (0.5, Color::from_hsl(h, s, 0.5)), (1.0, Color::WHITE)];
    for (n, (name, v, stops)) in [(tr("Hue"), h / 360.0, &hues[..]), (tr("Saturation"), s, &full), (tr("Brightness"), b, &light)].into_iter().enumerate() {
        let Some(r) = l.take(40.0) else { continue };
        let c = l.ui.c;
        let w = l.w * 0.56;
        l.ui.text(name, rect(r.x + 31.0, r.y, l.w - w - 43.0, r.h), 13.0, 400, c.text);
        let t = rect(r.right() - w, r.cy() - 13.0, w, 26.0);
        l.ui.p.fill_gradient(t.inset(0.0, 5.0), 8.0, stops, true);
        l.ui.p.stroke(t.inset(0.0, 5.0), 8.0, 1.0, c.text.alpha(0.14));
        let x = t.x + 8.0 + (t.w - 16.0) * v.clamp(0.0, 1.0);
        l.ui.p.circle(x, t.cy(), 11.0, Color::BLACK.alpha(0.35));
        l.ui.p.circle(x, t.cy(), 10.0, Color::WHITE);
        l.ui.p.circle(x, t.cy(), 7.0, rgb(mixed(mix)));
        let spot = l.ui.spot(t, name, 13.0, Act::Slide(Slide::Mix(n as u8)));
        (spot.role, spot.glow, spot.value) = (Role::Slider, None, v);
    }
    l.y += 4.0;
}

/// Made-up themes for pictures of it.
pub fn demo(st: &mut State) {
    use smooth_core::theme::Theme;
    use smooth_platform::themes::{Choice, Colours};
    let paper = |file: &str| format!(r"C:\Windows\Web\Wallpaper\{file}.jpg");
    let one = |n, name: &str, file, colour, dark| Choice { n, name: name.into(), on: n == 1, looks: Some(Theme { colour: Some(colour), dark, wallpaper: paper(file), ..Default::default() }) };
    st.desk.facts.paper = Some(paper(r"Windows\img19"));
    st.desk.colours = Colours {
        accent: 0x0078D4,
        recent: vec![0x0078D4, 0xE3008C, 0x10893E, 0xCA5010],
        on_titles: true,
        apps_dark: st.pal.dark,
        windows_dark: st.pal.dark,
        themes: vec![
            one(0, "Windows (light)", r"Windows\img0", 0x0078D4, false),
            one(1, "Windows (dark)", r"Windows\img19", 0x0078D4, true),
            one(2, "Glow", r"ThemeA\img20", 0x680081, true),
            one(3, "Captured Motion", r"ThemeB\img24", 0xDA0009, true),
            one(4, "Sunrise", r"ThemeC\img28", 0x3F9BA8, false),
            one(5, "Flow", r"ThemeD\img32", 0x4A6A74, false),
        ],
        ..Default::default()
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_mixed_colour_is_what_the_sliders_say() {
        for x in COLOURS.into_iter().filter(|x| rgb(*x).hsl().1 >= 0.05) {
            let y = mixed(start(x));
            // Rounding may move a channel by one.
            assert!((0..3).all(|i| ((x >> (i * 8) & 255) as i32 - (y >> (i * 8) & 255) as i32).abs() <= 1), "{x:06X} {y:06X}");
        }
        // Greys leave the sliders with something to see.
        assert_eq!([0, 0x767676, 0xFFFFFF].map(start), [(210.0, 0.75, 0.5); 3]);
        assert_eq!((mixed((0.0, 1.0, 0.5)), mixed((360.0, 1.0, 0.5)), mixed((90.0, 0.3, 0.0))), (0xFF0000, 0xFF0000, 0));
    }
}
