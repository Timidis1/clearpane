//! What a notification shows and offers, in the pill as well as on a card.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

/// Where a click on it leads.
pub fn leads(t: &Toast) -> Act {
    match &t.to {
        To::Sender | To::Flash | To::Timer(_) | To::Event(_) => Act::NoteOpen(t.note.id),
        To::Thread(id) => Act::Agent(id.clone()),
        To::File(p) if smooth_core::downloads::starts_something(p) => Act::Reveal(p.clone()),
        To::File(p) => Act::Url(p.clone()),
        To::Update => Act::Open(What::Update),
    }
}
/// A right click on it leads to a menu about whoever sent it, if that is not us.
pub fn about(st: &State, n: &smooth_platform::notify::Note, flash: bool) -> Option<Act> {
    (!n.aumid.is_empty()).then(|| Act::Open(What::Menu(Menu::Sender(st.sender(n), flash))))
}
/// What else can be done about it: the words on the button, what they mean, and how wide it is. The buttons of a program
/// are not among them: they come when somebody rests on it, and would make it long every time.
pub fn extra(sh: &Shared, t: &Toast) -> Option<(String, &'static str, Act, f32)> {
    let (label, name, act) = match &t.to {
        To::Timer(_) => (format!("+5 {}", tr("min")), tr("Five more minutes"), Act::Snooze),
        To::Event(Some(link)) => (tr("Join").into(), tr("Join"), Act::Join(link.clone())),
        _ => return None,
    };
    let w = sh.measure(&label, 13.0, 600, None).0.ceil().min(110.0) + 24.0;
    Some((label, name, act, w))
}
/// Who it is from, or the file or the colour it is about.
pub fn face(ui: &mut Ui, t: &Toast, r: Rect) {
    let n = &t.note;
    if let To::File(p) = &t.to {
        return ui.picture(&IconRef::File(p.clone()), r.center(32.0, 32.0));
    }
    match Color::parse(&n.body) {
        _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
        Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
        None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
        None => ui.p.icon(g::BELL, r, 20.0, ui.c.dim),
    }
}

/// How wide it is when it hangs from the pill, and how far everything stays from its edge.
const WIDE: f32 = 400.0;
const EDGE: f32 = 16.0;
/// Where its words begin, beside the picture of who sent it.
const LEFT: f32 = EDGE + 36.0 + 12.0;
/// Where they begin from above, and how far down a long message goes.
const DOWN: f32 = 37.0;
const LONGEST: f32 = 160.0;

fn grown(st: &State, sh: &Shared, n: &smooth_platform::notify::Note) -> super::home::Grown {
    let mut g = super::home::Grown::of(st, sh, n, WIDE - LEFT - EDGE);
    g.words = g.words.min(LONGEST);
    g
}
pub fn size(st: &State, sh: &Shared) -> (f32, f32) {
    let h = st.hanging.as_ref().map_or(0.0, |n| {
        let g = grown(st, sh, n);
        g.words + g.picture + g.field + g.buttons
    });
    (WIDE, (DOWN + h + EDGE).max(68.0))
}
/// All of one notification, to answer it right there.
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(n) = &st.hanging else { return };
    let size = grown(st, ui.p.shared(), n);
    let a = ui.p.area();
    let top = rect(8.0, 8.0, a.w - 16.0, DOWN + size.words - 4.0);
    ui.spot(top, &super::cards::words(n).1, 18.0, Act::NoteOpen(n.id)).alt = about(st, n, false).unwrap_or(Act::None);
    ui.sender(n, rect(EDGE, EDGE, 36.0, 36.0).center(34.0, 34.0));
    ui.icon_button(rect(a.w - EDGE - 24.0, 11.0, 28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
    ui.right(&super::home::ago(st, n.at), rect(a.w - EDGE - 92.0, 17.0, 60.0, 16.0), 11.5, 400, c.faint);
    let (title, body) = (super::cards::words(n).0, if n.body.is_empty() { &n.app } else { &n.body });
    ui.headline(title, n.source.as_deref(), rect(LEFT, 15.0, a.w - LEFT - EDGE - 96.0, 20.0), 13.5);
    let words = rect(LEFT, DOWN, a.w - LEFT - EDGE, size.words + 1.0);
    ui.p.text(body, words, smooth_compose::TextStyle { size: 12.0, weight: 400, align: smooth_compose::painter::Align::Left, color: c.dim, wrap: true });
    super::home::offers(ui, n, rect(EDGE, words.bottom(), a.w - 2.0 * EDGE, a.h - words.bottom()), &size);
}
