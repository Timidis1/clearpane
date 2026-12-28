//! What pops up on its own instead of in the pill: a notification, a new song or somebody who has joined the voice channel.
use super::bar::music_color;
use super::home::player_target;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Align;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::notify::Note;

pub const SIZE: (f32, f32) = (348.0, 62.0);

/// What it says, for those who cannot see it.
pub fn name(st: &State, n: &Popup) -> String {
    match n {
        Popup::Note(t) => format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
        Popup::Song => st.track.as_ref().map_or(String::new(), |t| format!("{} – {}", t.title, t.artist)),
        Popup::Join(p) => {
            let (who, place) = super::discord::words(st, p);
            format!("{who}. {place}")
        }
    }
}
/// Whether it says how many wait behind it. Side by side they can be counted.
fn in_front(st: &State, key: u16) -> bool {
    !st.fanned() && st.cards.front().is_some_and(|c| c.key == key)
}
/// Behind another one there is nothing to read.
pub fn seen(st: &State, key: u16) -> Option<&Popup> {
    st.cards.get(key).filter(|(i, _)| *i == 0 || st.fanned()).map(|c| c.1)
}

/// The picture of a notification.
pub fn face(ui: &mut Ui, n: &Note, r: Rect) {
    match smooth_core::color::Color::parse(&n.body) {
        _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
        Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
        None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
        None => ui.p.icon(g::BELL, r, 20.0, ui.c.dim),
    }
}
pub fn cover(ui: &mut Ui, r: Rect, radius: f32) {
    match (&ui.st.cover, &ui.st.track) {
        (Some(k), _) => ui.p.image(&k.1, r, radius, 1.0),
        (None, Some(t)) => ui.picture(&IconRef::App(t.app.clone()), r),
        _ => {}
    }
}
/// Two lines, the first of which moves if it is too long and that is wanted.
pub fn lines(ui: &mut Ui, r: Rect, title: &str, sub: &str, moves: bool) {
    let c = ui.c;
    let (a, b) = if sub.is_empty() { (r, None) } else { (rect(r.x, 11.0, r.w, 20.0), Some(rect(r.x, 31.0, r.w, 18.0))) };
    let style = Ui::style(13.5, 600, c.text, Align::Left);
    if moves && ui.st.cfg.look.marquee && ui.st.look.animations && ui.p.measure(title, 13.5, 600) > a.w {
        ui.out.marquee = Some((a, title.into(), style));
    } else {
        ui.p.text(title, a, style);
    }
    if let Some(b) = b {
        ui.text(sub, b, 12.5, 400, c.dim);
    }
}
/// The same for a notification. The number after its title stays, however long that is.
pub fn note(ui: &mut Ui, r: Rect, title: &str, sub: &str, more: &str) {
    if more.is_empty() {
        return lines(ui, r, title, sub, false);
    }
    let w = ui.p.measure(more, 13.5, 600).ceil() + 1.0;
    let t = (ui.p.measure(title, 13.5, 600).ceil() + 1.0).min(r.w - w);
    ui.text(title, rect(r.x, 11.0, t, 20.0), 13.5, 600, ui.c.text);
    ui.text(more, rect(r.x + t, 11.0, w, 20.0), 13.5, 600, ui.c.text);
    ui.text(sub, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, ui.c.dim);
}
/// Title and text of a notification. One without a title goes by its program.
pub fn words(n: &Note) -> (&str, String) {
    let body = if n.body.is_empty() { n.app.clone() } else { n.body.replace('\n', " · ") };
    (if n.title.is_empty() { &n.app } else { &n.title }, body)
}

pub fn draw(ui: &mut Ui, key: u16) {
    let st = ui.st;
    let Some(n) = seen(st, key) else { return };
    let mut a = ui.p.area();
    ui.spot(a, &name(st, n), a.h / 2.0, Act::Card(key));
    a.cut_left(11.0);
    let picture = a.cut_left(42.0).center(42.0, 42.0);
    a.cut_left(12.0);
    a.cut_right(11.0);
    let cross = a.cut_right(28.0).center(28.0, 28.0);
    a.cut_right(6.0);
    match n {
        Popup::Note(t) => {
            face(ui, &t.note, picture);
            let (title, body) = words(&t.note);
            let more = if in_front(st, key) { st.waiting() } else { String::new() };
            note(ui, a, title, &body, &more);
        }
        Popup::Song => {
            let Some(t) = &st.track else { return };
            cover(ui, picture, 11.0);
            let wave = a.cut_right(26.0);
            a.cut_right(12.0);
            ui.out.wave = Some((wave.center(26.0, 20.0), music_color(st)));
            lines(ui, a, &t.title, &t.artist, true);
        }
        Popup::Join(p) => {
            super::discord::picture(ui, &p.face, &p.name, picture, 21.0);
            let (who, place) = super::discord::words(st, p);
            lines(ui, a, &who, &place, false);
        }
    }
    ui.icon_button(cross, g::CLOSE, tr("Dismiss"), Act::CardDismiss(key));
}

/// Where a click on the song leads.
pub fn player(st: &State) -> Act {
    st.track.as_ref().and_then(|t| player_target(st, &t.app)).unwrap_or(Act::Toggle(What::Home))
}
