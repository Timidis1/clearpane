//! What a notification shows and offers, in the pill as well as on a card.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::Rect;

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
/// What else can be done about it: the words on the button, what they mean, and how wide it is.
pub fn extra(st: &State, sh: &Shared, t: &Toast) -> Option<(String, &'static str, Act, f32)> {
    let (label, name, act) = match &t.to {
        To::Timer(_) => (format!("+5 {}", tr("min")), tr("Five more minutes"), Act::Snooze),
        To::Event(Some(link)) => (tr("Join").into(), tr("Join"), Act::Join(link.clone())),
        To::Sender if t.note.id != 0 => match (&t.note.more.buttons[..], t.note.more.sends()) {
            (_, Some(_)) if st.cfg.home.notifications => (tr("Reply").into(), tr("Reply"), Act::NoteMore(t.note.id)),
            ([], _) | (_, Some(_)) => return None,
            // The only one, or the one Windows shows first if the others have no place.
            (all, _) if all.len() == 1 || !st.cfg.home.notifications => (all[0].label.clone(), "", Act::NotePress(t.note.id, 0)),
            _ => (tr("More").into(), tr("More"), Act::NoteMore(t.note.id)),
        },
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
