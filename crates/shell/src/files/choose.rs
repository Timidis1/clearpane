//! Where a program asks for a file. The window of Windows for it is there but cannot be seen; this one, which looks and works
//! like the file manager, stands in its place, and what is chosen here is typed into it.
use super::menu::Item;
use super::view::{glyph, Spot, CORNER, HEAD};
use super::{frame, Act, App, Hover, Tick, What};
use crate::ui::{g, Ui};
use smooth_compose::{Align, Gfx, TextStyle};
use smooth_core::chooser::{self, Kept, MANY};
use smooth_core::color::Color;
use smooth_core::edit::TextBox;
use smooth_core::files::{self, Entry, Manner, Place};
use smooth_core::i18n::tr;
use smooth_core::{rect, store, Rect};
use smooth_platform::dialog::{self, Asked, Kind, Now};
use smooth_platform::{fileop, folder, util};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const HELP: &str = "https://support.microsoft.com/windows";
const SIDE: f32 = 16.0;
const FIELD: f32 = 34.0;

fn kept_file() -> std::path::PathBuf {
    util::data_dir().join("choose.json")
}

pub struct Picker {
    theirs: isize,
    owner: isize,
    asked: Asked,
    /// What is in the field while nobody types there.
    pub name: String,
    /// It was typed, and not taken from the list.
    typed: bool,
    /// Typed instead of a name, as in `*.txt`.
    only: Option<String>,
    /// Whether several will do takes a while to find out.
    many: Option<Receiver<bool>>,
    seen: BTreeSet<usize>,
    kept: Kept,
    /// What was answered, and when.
    sent: Option<(Vec<String>, Instant)>,
    /// What they want to know about that.
    pub question: Option<isize>,
    /// What it said about a name that does not exist, and we say instead.
    said: Option<isize>,
    /// The folder was not known yet when ours came up. Until when to look for it.
    late: Option<Instant>,
    /// Made while theirs was not there yet.
    pub gfx: Option<Rc<Gfx>>,
}
impl Picker {
    pub fn new(theirs: isize) -> Option<Picker> {
        let asked = dialog::read(theirs)?;
        let (tell, many) = channel();
        if asked.kind == Kind::Open {
            util::thread("many", move || {
                let _ = tell.send(dialog::many(theirs));
            });
        }
        let mut kept: Kept = store::load(&kept_file());
        kept.folded &= asked.kind == Kind::Save;
        Some(Picker {
            gfx: None,
            late: asked.at.is_empty().then(|| Instant::now() + Duration::from_secs(8)),
            theirs,
            owner: dialog::owner(theirs),
            name: asked.name.clone(),
            asked,
            typed: false,
            many: Some(many),
            only: None,
            seen: Default::default(),
            kept,
            sent: None,
            question: None,
            said: None,
        })
    }
    pub fn manner(&self, m: Manner) -> Manner {
        let k = &self.kept;
        let height = if k.folded { HEAD + self.foot() } else { k.height };
        Manner { width: k.width, height, zoomed: false, pane: k.pane, preview: k.preview, ..m }
    }
    /// The folder it begins in.
    pub fn start(&self) -> String {
        Self::folder(&self.asked.at)
    }
    /// The address may be a name instead of a path.
    fn folder(at: &str) -> String {
        if at.contains('\\') || at.ends_with(':') {
            return at.into();
        }
        let p = folder::places();
        for (place, name) in [(files::PC, &p.pc), (files::HOME, &p.home_name), (files::GALLERY, &p.gallery), (files::NET, &p.net)] {
            if name == at {
                return place.into();
            }
        }
        let all = p.known.iter().chain(&p.home).chain(&p.disks);
        all.into_iter().find(|p| p.1 == at).map(|p| p.0.clone()).unwrap_or_else(|| files::HOME.into())
    }
    pub fn title(&self) -> &str {
        &self.asked.title
    }
    pub fn glyph(&self) -> char {
        match self.asked.kind {
            Kind::Save => '\u{E74E}',
            Kind::Open => '\u{E8E5}',
            Kind::Folder => g::FOLDER,
        }
    }
    pub fn folded(&self) -> bool {
        self.kept.folded
    }
    /// Is there something to go back to?
    pub fn been(&self) -> bool {
        !self.kept.places.is_empty()
    }
    /// How high the part with the name and the buttons is.
    pub fn foot(&self) -> f32 {
        if self.asked.kind == Kind::Save && !self.asked.kinds.is_empty() {
            152.0
        } else {
            110.0
        }
    }
    fn lets(&self) -> Vec<String> {
        match &self.only {
            Some(o) => vec![o.clone()],
            None => self.asked.kinds.get(self.asked.of).map(|k| chooser::patterns(k)).unwrap_or_default(),
        }
    }
    /// What may be seen in the list.
    pub fn sift(&self, v: &mut Vec<Entry>) {
        let lets = self.lets();
        let files = self.asked.kind != Kind::Folder;
        v.retain(|e| e.folder || files && (lets.is_empty() || lets.iter().any(|p| chooser::fits(p, &e.name))));
    }
    pub fn colour(&self) -> Option<Color> {
        self.kept.colour.map(smooth_core::color::rgb)
    }
    pub fn keep_colour(&mut self, c: Color) {
        let part = |v: f32| (v * 255.0).round() as u32;
        self.kept.colour = Some(part(c.r) << 16 | part(c.g) << 8 | part(c.b));
    }
    /// Put it where theirs is.
    pub fn place(&self, win: isize) {
        let h = util::hwnd(win);
        let (r, above) = dialog::place(self.theirs);
        unsafe {
            // It has no place among the windows: it belongs to the one of the program.
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_APPWINDOW.0 as isize) | WS_EX_TOOLWINDOW.0 as isize);
            let st = GetWindowLongPtrW(h, GWL_STYLE);
            SetWindowLongPtrW(h, GWL_STYLE, st & !((WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize));
            let mut flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            let (_, _, w, hh) = frame::client(win);
            let (l, t, rr, b) = frame::work_area((r.0 + r.2) / 2, (r.1 + r.3) / 2);
            let x = ((r.0 + r.2 - w) / 2).clamp(l, (rr - w).max(l));
            let y = ((r.1 + r.3 - hh) / 2).clamp(t, (b - hh).max(t));
            if std::env::var_os("SMOOTH_TEST").is_some() {
                flags |= SWP_NOMOVE;
            }
            let _ = SetWindowPos(h, Some(if above { HWND_TOPMOST } else { HWND_TOP }), x, y, 0, 0, flags);
        }
    }
    pub fn stands(&self) {
        dialog::stand(self.theirs);
    }
    /// When ours is closed without an answer, so is theirs.
    pub fn leave(&self) {
        if dialog::now(self.theirs) != Now::Gone {
            dialog::cancel(self.theirs);
        }
        let since = Instant::now();
        while dialog::now(self.theirs) != Now::Gone && since.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    /// The program goes on where it was.
    pub fn back(&self, win: isize) {
        unsafe {
            if GetForegroundWindow() == util::hwnd(win) && IsWindow(Some(util::hwnd(self.owner))).as_bool() {
                util::foreground(util::hwnd(self.owner));
            }
        }
    }
}

/// Where everything below the list is, from its top.
struct Foot {
    label: f32,
    name: Rect,
    kind: Option<Rect>,
    yes: Rect,
    no: Rect,
    fold: Option<Rect>,
    /// As in Windows, beside the buttons, if there is room.
    tools: Option<Rect>,
}

impl App {
    /// How high the part below the list is.
    pub fn foot(&self) -> f32 {
        self.picker.as_ref().map_or(super::view::FOOT, |p| p.foot())
    }
    pub fn folded(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.folded())
    }
    pub fn questioned(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.question.is_some())
    }
    fn labels(&self) -> (String, String) {
        match self.picker.as_ref().map(|p| p.asked.kind) {
            Some(Kind::Folder) => (format!("{}:", tr("Folder")), String::new()),
            Some(Kind::Save) => (tr("File name:").into(), tr("Save as type:").into()),
            _ => (tr("File name:").into(), String::new()),
        }
    }
    /// The button says what it does: with a folder chosen it opens that.
    fn yes(&self) -> String {
        let Some(p) = &self.picker else { return String::new() };
        if p.asked.kind != Kind::Folder && !p.typed && self.chosen_folder().is_some() || p.asked.yes.is_empty() {
            tr("Open").into()
        } else {
            p.asked.yes.clone()
        }
    }
    fn chosen_folder(&self) -> Option<&Entry> {
        self.chosen.on.first().filter(|_| self.chosen.on.len() == 1).and_then(|i| self.entries.get(*i)).filter(|e| e.folder)
    }
    fn foot_parts(&self) -> Option<Foot> {
        let p = self.picker.as_ref()?;
        let (w, _) = self.unit();
        let wide = |s: &str, weight| self.gfx.shared.measure(s, 13.0, weight, None).0.ceil();
        let (a, b) = self.labels();
        let label = wide(&a, 400).max(wide(&b, 400)).max(70.0);
        let x = SIDE + label + 10.0;
        let end = w - SIDE;
        let save = p.asked.kind == Kind::Save;
        let none = p.asked.kinds.is_empty();
        let side = if save || none { 0.0 } else { (w * 0.3).clamp(130.0, 280.0) };
        let name = rect(x, 14.0, end - x - if side > 0.0 { side + 8.0 } else { 0.0 }, FIELD);
        let kind = match (none, save) {
            (true, _) => None,
            (_, true) => Some(rect(x, 14.0 + FIELD + 8.0, end - x, FIELD)),
            _ => Some(rect(end - side, 14.0, side, FIELD)),
        };
        let y = p.foot() - SIDE - FIELD;
        let button = |s: &str| (wide(s, 600) + 34.0).max(104.0);
        let (yes, cancel) = (button(&self.yes()), button(&p.asked.no));
        let no = rect(end - cancel, y, cancel, FIELD);
        let fold = save.then(|| rect(SIDE - 6.0, y, wide(self.fold_text(), 400) + 44.0, FIELD));
        let yes = rect(no.x - 8.0 - yes, y, yes, FIELD);
        let long = wide(tr("Tools"), 400) + 44.0;
        let tools = Some(rect(yes.x - 10.0 - long, y, long, FIELD)).filter(|t| t.x > fold.map_or(SIDE, |f| f.right()) + 6.0);
        Some(Foot { label, name, kind, yes, no, fold, tools })
    }
    fn fold_text(&self) -> &'static str {
        if self.folded() {
            tr("Browse Folders")
        } else {
            tr("Hide Folders")
        }
    }
    /// Where the name is typed, in the window.
    pub fn name_rect(&self) -> Rect {
        let Some(f) = self.foot_parts() else { return Rect::default() };
        let less = if self.picker.as_ref().is_some_and(|p| !p.kept.names.is_empty()) { 34.0 } else { 0.0 };
        Rect { w: f.name.w - less, ..f.name }.offset(0.0, self.unit().1 - self.foot())
    }
    pub fn name_now(&self) -> String {
        match (&self.edit, &self.picker) {
            (Some(e), _) if e.what == What::Name => e.t.text.clone(),
            (_, Some(p)) => p.name.clone(),
            _ => String::new(),
        }
    }

    /// The row of buttons above the list, and everything below it.
    pub fn choosing_spots(&self, v: &mut Vec<Spot>) {
        let Some(p) = &self.picker else { return };
        let (w, h) = self.unit();
        let wide = |s: &str| self.gfx.shared.measure(s, 13.0, 400, None).0.ceil();
        let spot = |r, act, label: &str| Spot { r, act, label: label.into(), radius: 9.0, on: false, alive: true, glyph: None, text: false, arrow: false, dent: 0.0, pill: 0 };
        if !p.folded() && !self.seeking() && !self.in_gallery() {
            let y = HEAD + 3.0;
            let x = 10.0;
            let a = rect(x, y, wide(tr("Organize")) + 40.0, 32.0);
            v.push(Spot { text: true, arrow: true, ..spot(a, Act::Organize, tr("Organize")) });
            let b = rect(a.right() + 4.0, y, wide(tr("New folder")) + 46.0, 32.0);
            v.push(Spot { glyph: Some(glyph::NEW_FOLDER), text: true, alive: self.can().make, ..spot(b, Act::NewFolder, tr("New folder")) });
            let mut x = w - 14.0;
            for (act, icon, label, arrow) in
                [(Act::Help, '\u{E897}', tr("Help"), false), (Act::Preview, glyph::PREVIEW, tr("Preview pane"), false), (Act::ViewMenu, super::view::view_glyph(self.view()), tr("View"), true)]
            {
                let wide = if arrow { 46.0 } else { 34.0 };
                x -= wide + 2.0;
                let on = act == Act::Preview && self.manner.preview;
                v.push(Spot { glyph: Some(icon), arrow, on, ..spot(rect(x, y, wide, 32.0), act, label) });
            }
        }
        let Some(f) = self.foot_parts() else { return };
        let y = h - p.foot();
        let at = |r: Rect| r.offset(0.0, y);
        if !p.kept.names.is_empty() {
            v.push(spot(at(rect(f.name.right() - 32.0, f.name.y + 2.0, 30.0, f.name.h - 4.0)), Act::NameMenu, tr("Recent")));
        }
        v.push(spot(at(f.name), Act::Name, &self.labels().0));
        if let Some(r) = f.kind {
            v.push(spot(at(r), Act::OfKindMenu, tr("Type")));
        }
        v.push(spot(at(f.yes), Act::Accept, &self.yes()));
        v.push(spot(at(f.no), Act::Close, &p.asked.no));
        if let Some(r) = f.tools {
            v.push(spot(at(r), Act::ToolsMenu, tr("Tools")));
        }
        if let Some(r) = f.fold {
            v.push(spot(at(r), Act::Fold, self.fold_text()));
        }
    }
    /// The card with a question lies above everything else, and nothing else can be pressed.
    pub fn question_spots(&self, v: &mut Vec<Spot>) {
        if !self.questioned() {
            return;
        }
        let (w, h) = self.unit();
        let c = self.card().0;
        let spot = |r, act, label: &str, alive| Spot { r, act, label: label.into(), radius: 9.0, on: false, alive, glyph: None, text: false, arrow: false, dent: 0.0, pill: 0 };
        let wide = |s: &str| (self.gfx.shared.measure(s, 13.0, 600, None).0.ceil() + 34.0).max(96.0);
        let (a, b) = (wide(tr("Yes")), wide(tr("No")));
        let y = c.bottom() - SIDE - FIELD;
        let mut all = vec![
            spot(rect(c.right() - SIDE - b - 8.0 - a, y, a, FIELD), Act::Reply(true), tr("Yes"), true),
            spot(rect(c.right() - SIDE - b, y, b, FIELD), Act::Reply(false), tr("No"), true),
            spot(rect(0.0, 0.0, w, h), Act::None, "", false),
        ];
        all.append(v);
        *v = all;
    }
    fn card(&self) -> (Rect, String) {
        let (w, h) = self.unit();
        let name = self.picker.as_ref().and_then(|p| p.sent.as_ref()).and_then(|s| s.0.first()).map(|p| p.rsplit('\\').next().unwrap_or(p).to_string()).unwrap_or_default();
        let text = tr("{} already exists. Do you want to replace it?").replace("{}", &name);
        let cw = (w - 60.0).min(420.0);
        let th = self.gfx.shared.measure(&text, 13.5, 400, Some(cw - 40.0)).1.ceil();
        let ch = 56.0 + th + 22.0 + FIELD + SIDE;
        (rect(((w - cw) / 2.0).round(), ((h - ch) / 2.0).max(4.0).round(), cw, ch), text)
    }
    pub fn paint_question(&self, p: &smooth_compose::Painter) {
        let pal = &self.pal;
        let (c, text) = self.card();
        p.fill(p.area(), CORNER, smooth_core::color::rgb(0).alpha(0.38));
        p.fill(c, 16.0, pal.solid);
        p.stroke(c.inset(0.5, 0.5), 15.5, 1.0, pal.line);
        p.text(tr("Confirm Save As"), rect(c.x + 20.0, c.y + 14.0, c.w - 40.0, 26.0), Ui::style(15.0, 600, pal.text, Align::Left));
        p.text(&text, rect(c.x + 20.0, c.y + 52.0, c.w - 40.0, c.h), TextStyle { wrap: true, ..Ui::style(13.5, 400, pal.text, Align::Left) });
        // The safe answer is the one Enter gives, as in Windows.
        for (n, s) in self.spots.iter().enumerate().take(2) {
            self.button(p, s.r, &s.label, n == self.focus.unwrap_or(1), self.hover == Hover::Spot(n));
        }
    }
    fn button(&self, p: &smooth_compose::Painter, r: Rect, label: &str, main: bool, over: bool) {
        let pal = &self.pal;
        let (back, front) = if main { (pal.accent, pal.on_accent) } else { (pal.raised, pal.text) };
        p.fill(r, 9.0, back);
        if over {
            p.fill(r, 9.0, if main { pal.on_accent.alpha(0.1) } else { pal.glow });
        }
        p.text(label, r, Ui::style(13.0, 600, front, Align::Center));
    }
    /// The name, the kind of file and the buttons.
    pub fn paint_choosing(&self, p: &mut smooth_compose::Painter, w: f32) {
        let (Some(f), Some(k)) = (self.foot_parts(), &self.picker) else { return };
        let pal = &self.pal;
        let high = k.foot();
        // It goes on above, so that only the corners at the bottom are round.
        p.fill(rect(0.0, -60.0, w, high + 60.0), CORNER, pal.raised.alpha(pal.raised.a * 0.4));
        p.fill(rect(0.0, 0.0, w, 1.0), 0.0, pal.line);
        let over = |a: &Act| matches!(self.hover, Hover::Spot(n) if self.spots.get(n).is_some_and(|s| s.act == *a));
        let (a, b) = self.labels();
        let label = |p: &smooth_compose::Painter, s: &str, y: f32| p.text(s, rect(SIDE, y, f.label + 2.0, FIELD), Ui::style(13.0, 400, pal.dim, Align::Right));
        label(p, &a, f.name.y);
        let field = |p: &smooth_compose::Painter, r: Rect, act: &Act| {
            p.fill(r, 9.0, pal.raised.alpha(pal.raised.a * 0.75));
            if over(act) {
                p.fill(r, 9.0, pal.glow);
            }
        };
        field(p, f.name, &Act::Name);
        p.stroke(f.name.inset(0.5, 0.5), 8.5, 1.0, pal.line);
        if self.edit.as_ref().is_none_or(|e| e.what != What::Name) {
            p.clip(f.name.inset(11.0, 0.0));
            p.text(&k.name, rect(f.name.x + 12.0, f.name.y, 4000.0, FIELD), Ui::style(13.0, 400, pal.text, Align::Left));
            p.unclip();
        }
        if !k.kept.names.is_empty() {
            p.icon(g::DOWN, rect(f.name.right() - 32.0, f.name.y + 1.0, 30.0, FIELD), 8.0, if over(&Act::NameMenu) { pal.text } else { pal.dim });
        }
        if let Some(r) = f.kind {
            if !b.is_empty() {
                label(p, &b, r.y);
            }
            field(p, r, &Act::OfKindMenu);
            let t = k.asked.kinds.get(k.asked.of).map_or("", |s| s.as_str());
            let room = r.w - 42.0;
            // Better small than cut off.
            let size = if p.measure(t, 13.0, 400) > room { 11.0 } else { 13.0 };
            p.clip(Rect { w: room + 2.0, ..r.offset(12.0, 0.0) });
            p.text(t, rect(r.x + 12.0, r.y, 4000.0, r.h), Ui::style(size, 400, pal.text, Align::Left));
            p.unclip();
            p.icon(g::DOWN, rect(r.right() - 32.0, r.y + 1.0, 30.0, r.h), 8.0, pal.dim);
        }
        if let Some(r) = f.fold {
            let col = if over(&Act::Fold) { pal.text } else { pal.dim };
            p.icon(if k.folded() { g::DOWN } else { g::UP }, rect(r.x + 4.0, r.y + 1.0, 20.0, r.h), 9.0, col);
            p.text(self.fold_text(), rect(r.x + 30.0, r.y, r.w, r.h), Ui::style(13.0, 400, col, Align::Left));
        }
        self.button(p, f.yes, &self.yes(), true, over(&Act::Accept));
        self.button(p, f.no, &k.asked.no, false, false);
        if let Some(r) = f.tools {
            p.text(tr("Tools"), rect(r.x + 12.0, r.y, r.w, r.h), Ui::style(13.0, 400, pal.text, Align::Left));
            p.icon(g::DOWN, rect(r.right() - 24.0, r.y + 1.0, 16.0, r.h), 8.0, pal.dim);
        }
    }

    // ---- What happens in it

    /// Once it can be seen.
    pub fn begin_choosing(&mut self) {
        if self.picker.is_some() {
            if let Some(p) = &self.picker {
                p.stands();
            }
            self.edit_name();
            self.after(Tick::Theirs, 120);
        }
    }
    pub fn edit_name(&mut self) {
        let mut t = TextBox::new(&self.name_now());
        t.select_all();
        self.start_edit(What::Name, t);
    }
    pub fn typed_name(&mut self) {
        if let Some(p) = &mut self.picker {
            p.typed = true;
            self.stale.foot = true;
        }
    }
    fn set_name(&mut self, name: String) {
        if let Some(e) = self.edit.as_mut().filter(|e| e.what == What::Name) {
            e.t = TextBox::new(&name);
            e.from = 0.0;
        }
        if let Some(p) = &mut self.picker {
            p.name = name;
        }
        (self.stale.foot, self.stale.field, self.dirty) = (true, true, true);
    }
    /// What is chosen in the list is in the field.
    pub fn follow_chosen(&mut self) {
        let Some(p) = &mut self.picker else { return };
        if p.seen == self.chosen.on {
            return;
        }
        if !p.asked.many && self.chosen.on.len() > 1 {
            let i = if self.chosen.has(self.chosen.at) { self.chosen.at } else { self.chosen.on.first().copied().unwrap_or(0) };
            self.chosen.only(i);
        }
        p.seen = self.chosen.on.clone();
        let folders = p.asked.kind == Kind::Folder;
        let whole = self.found.is_some() || !matches!(self.trail.here(), Place::Folder(_));
        let v: Vec<&Entry> = self.chosen.on.iter().filter_map(|i| self.entries.get(*i)).filter(|e| e.folder == folders).collect();
        let v: Vec<String> = v.into_iter().map(|e| if whole { e.path.clone() } else { e.name.clone() }).collect();
        if !self.chosen.on.is_empty() {
            p.typed = false;
        }
        if !v.is_empty() {
            self.set_name(chooser::text(&v));
        }
        // The button may have another name now.
        self.spots();
        (self.stale.foot, self.dirty) = (true, true);
    }
    /// The name as a whole path. `None` if there is no folder it could be in.
    fn whole(&self, name: &str) -> Option<String> {
        let name = name.replace('/', "\\");
        let name: String = name.split('%').enumerate().map(|(n, s)| if n % 2 == 1 { std::env::var(s).unwrap_or_else(|_| format!("%{s}%")) } else { s.into() }).collect();
        let path = match (self.trail.here(), name.chars().nth(1) == Some(':') || name.starts_with(r"\\")) {
            (_, true) if name.len() == 2 => name + "\\",
            (_, true) => name,
            (Place::Folder(dir), _) if name.starts_with('\\') => format!("{}{name}", dir.get(..2)?),
            (Place::Folder(dir), _) => files::join(dir, &name),
            _ => return None,
        };
        Some(std::path::absolute(&path).map_or(path, |p| p.to_string_lossy().into_owned()))
    }
    /// In another folder nothing is chosen yet.
    pub fn moved_on(&mut self) {
        if let Some(p) = &mut self.picker {
            p.seen.clear();
            if p.asked.kind != Kind::Save && !p.typed {
                self.set_name(String::new());
            }
        }
    }
    /// From the field on to the next thing.
    pub fn leave_name(&mut self, back: bool) {
        self.stop_edit(true);
        if back {
            if self.chosen.on.is_empty() && !self.entries.is_empty() {
                self.chosen.only(0);
            }
        } else {
            self.focus = self.spots.iter().position(|s| s.act == Act::OfKindMenu).or_else(|| self.spots.iter().position(|s| s.act == Act::Accept));
        }
        self.dirty = true;
    }
    /// `true` if the key means something here that it does not mean in the file manager.
    pub fn choosing_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, alt: bool) -> bool {
        let Some(p) = &self.picker else { return false };
        if p.question.is_some() {
            match k {
                VK_Y => self.reply(true),
                VK_N | VK_ESCAPE => self.reply(false),
                VK_RETURN | VK_SPACE => self.reply(self.focus == Some(0)),
                VK_TAB | VK_LEFT | VK_RIGHT => self.focus = Some((self.focus != Some(0)) as usize ^ 1),
                _ => {}
            }
            self.dirty = true;
            return true;
        }
        let save = p.asked.kind == Kind::Save;
        let act = match k {
            VK_N if alt => Act::Name,
            VK_T if alt => Act::OfKindMenu,
            VK_S if alt && save => Act::Accept,
            VK_O if alt && !save => Act::Accept,
            _ => return false,
        };
        let at = self.spots.iter().find(|s| s.act == act).cloned();
        if let Some(s) = at.filter(|_| !ctrl) {
            self.press_spot(s);
        }
        true
    }
    pub fn accept(&mut self) {
        self.follow_chosen();
        let text = self.name_now().trim().to_string();
        let Some(p) = &self.picker else { return };
        if p.sent.is_some() {
            return;
        }
        let kind = p.asked.kind;
        let folder = self.chosen_folder().map(|e| e.path.clone());
        if kind != Kind::Folder && (!p.typed || text.is_empty()) {
            if let Some(d) = folder {
                return self.go(Place::Folder(d));
            }
        }
        if text.is_empty() && kind != Kind::Folder {
            return self.edit_name();
        }
        if text.contains(['*', '?']) && !text.contains('\\') {
            if let Some(p) = &mut self.picker {
                p.only = Some(text);
            }
            return self.ask();
        }
        let names = if text.is_empty() { vec![self.trail.here().path().to_string()] } else { chooser::names(&text) };
        let Some(v) = names.iter().map(|n| self.whole(n)).collect::<Option<Vec<_>>>().filter(|_| !self.trail.here().path().starts_with("::") || names.iter().all(|n| n.contains('\\'))) else {
            return self.say(tr("Choose a folder first").into());
        };
        if let [one] = &v[..] {
            let at = std::path::Path::new(one);
            if kind != Kind::Folder && at.is_dir() {
                let to = one.clone();
                self.set_name(String::new());
                return self.go(Place::Folder(to));
            }
            if kind == Kind::Open && one.to_lowercase().ends_with(".lnk") {
                if let Some(d) = folder::shortcut_folder(one) {
                    return self.go(Place::Folder(d));
                }
            }
        }
        let Some(p) = &mut self.picker else { return };
        if dialog::answer(p.theirs, &chooser::text(&v)) {
            p.sent = Some((v, Instant::now()));
            self.after(Tick::Theirs, 15);
        } else {
            self.say(tr("Something went wrong").into());
        }
    }
    /// How theirs is doing. It may be closed by its program, and it may have a question.
    pub fn look_at_theirs(&mut self) {
        let Some(p) = &mut self.picker else { return };
        if let Some(many) = p.many.as_ref().and_then(|m| m.try_recv().ok()) {
            (p.asked.many, p.many) = (many, None);
        }
        let mut next = if p.sent.is_some() { 25 } else { 120 };
        if p.late.is_some() {
            let gone_on = self.trail.can(false) || p.typed;
            let at = dialog::at(p.theirs).filter(|_| !gone_on);
            if gone_on || at.is_some() || p.late.is_some_and(|t| Instant::now() > t) {
                p.late = None;
            }
            if let Some(d) = at {
                self.go(Place::of(&Picker::folder(&d)));
                return self.after(Tick::Theirs, next);
            }
        }
        match dialog::now(p.theirs) {
            Now::Gone => {
                if let Some((v, _)) = p.sent.take() {
                    let save = p.asked.kind == Kind::Save;
                    let first = |all: &mut Vec<String>, s: String| {
                        all.retain(|x| !files::same(x, &s));
                        all.insert(0, s);
                        all.truncate(MANY);
                    };
                    if let Some(d) = v.first().and_then(|f| files::parent(f)) {
                        first(&mut p.kept.places, d);
                    }
                    if let Some(n) = v.first().filter(|_| save && v.len() == 1).and_then(|f| f.rsplit('\\').next()) {
                        first(&mut p.kept.names, n.to_string());
                    }
                }
                self.quit = true;
                return;
            }
            Now::Says(q) => {
                if p.question.is_none() {
                    let end = p.asked.kinds.get(p.asked.of).map(|k| chooser::patterns(k)).unwrap_or_default();
                    let end = chooser::ending(&end).map(String::from);
                    let there = |f: &String| std::path::Path::new(f).exists() || end.as_ref().is_some_and(|e| std::path::Path::new(&format!("{f}.{e}")).exists());
                    if p.asked.kind == Kind::Save && p.sent.as_ref().is_some_and(|s| s.0.iter().any(there)) && dialog::hush(q) {
                        p.question = Some(q);
                        util::foreground(util::hwnd(self.win));
                        self.stop_edit(true);
                        self.relay();
                    } else if p.said == Some(q) {
                        // It wants an answer after all.
                        dialog::give_back(q);
                    } else if p.asked.kind != Kind::Save && p.sent.as_ref().is_some_and(|s| s.0.iter().any(|f| !std::path::Path::new(f).exists())) && dialog::hush(q) {
                        (p.said, p.sent) = (Some(q), None);
                        dialog::heard(q);
                        util::foreground(util::hwnd(self.win));
                        let folder = p.asked.kind == Kind::Folder;
                        self.say(tr(if folder { "There is no such folder" } else { "There is no such file" }).into());
                        self.edit_name();
                        return self.after(Tick::Theirs, 400);
                    }
                }
                next = 60;
            }
            Now::Waits => {
                p.said = None;
                if p.question.take().is_some() {
                    self.relay();
                }
                let Some(p) = &mut self.picker else { return };
                if p.sent.as_ref().is_some_and(|s| s.1.elapsed() > Duration::from_millis(1200)) {
                    // The program did not want it, and has said so.
                    p.sent = None;
                }
                if dialog::in_front(p.theirs) {
                    util::foreground(util::hwnd(self.win));
                }
            }
        }
        self.after(Tick::Theirs, next);
    }
    fn reply(&mut self, yes: bool) {
        let Some(p) = &mut self.picker else { return };
        let Some(q) = p.question else { return };
        dialog::reply(q, yes);
        if !yes {
            p.question = None;
            p.sent = None;
            self.relay();
            self.edit_name();
        }
        self.after(Tick::Theirs, 40);
    }
    /// What is only there while a file is being chosen, and what is not. `true` if that was all.
    pub fn choosing_act(&mut self, a: &Act, at: Option<(i32, i32)>) -> bool {
        let Some(p) = &self.picker else { return false };
        match a {
            Act::Minimize | Act::Maximize | Act::Tab(_) | Act::NewTab | Act::CloseTab(_) | Act::CloseOthers(_) | Act::Beside(_) | Act::Window(_) | Act::NewWindow => {}
            Act::Close => self.quit = true,
            Act::Accept => self.accept(),
            Act::Name => self.edit_name(),
            Act::Reply(yes) => self.reply(*yes),
            Act::Help => {
                let win = self.win;
                fileop::alone(move || {
                    let _ = fileop::open(HELP, win);
                });
            }
            Act::NameMenu => {
                // What begins with what was typed comes first.
                let now = self.name_now().to_lowercase();
                let fits = |n: &&String| now.is_empty() || !p.typed || n.to_lowercase().starts_with(&now);
                let folders = p.asked.kind == Kind::Folder;
                let here = self.entries.iter().filter(|e| p.typed && !now.is_empty() && e.folder == folders).map(|e| &e.name);
                let mut all: Vec<String> = vec![];
                for n in here.chain(&p.kept.names).filter(fits) {
                    if all.len() < MANY && !all.contains(n) {
                        all.push(n.clone());
                    }
                }
                if !all.is_empty() {
                    self.open_menu(all.iter().map(|n| Item::row(g::FILE, n, "", Act::Named(n.clone()))).collect(), at, false);
                }
            }
            Act::Named(n) => {
                self.set_name(n.clone());
                self.typed_name();
            }
            Act::WhereMenu => {
                let m: Vec<Item> = p.kept.places.iter().map(|d| Item::row(g::FOLDER, d, "", Act::Go(Place::Folder(d.clone())))).collect();
                if !m.is_empty() {
                    self.open_menu(m, at, false);
                }
            }
            Act::OfKindMenu => {
                let m = p.asked.kinds.iter().enumerate().map(|(n, k)| Item::choice(n == p.asked.of, k, Act::OfKind(n))).collect();
                self.open_menu(m, at, false);
            }
            Act::OfKind(n) => {
                let name = self.name_now();
                let theirs = p.theirs;
                dialog::write(theirs, &name);
                let name = dialog::take_kind(theirs, *n).unwrap_or(name);
                if let Some(p) = &mut self.picker {
                    (p.asked.of, p.only) = (*n, None);
                }
                self.set_name(name);
                self.ask();
            }
            Act::ToolsMenu => self.open_menu(Self::drive_rows().into(), at, false),
            Act::Fold => self.fold(),
            Act::Organize => {
                let c = self.can();
                let all = [
                    (c.change, glyph::CUT, tr("Cut"), Act::Cut),
                    (c.copy, g::COPY, tr("Copy"), Act::Copy),
                    (c.make && c.clip, g::PASTE, tr("Paste"), Act::Paste),
                    (!self.undo.is_empty(), glyph::UNDO, tr("Undo"), Act::Undo),
                    (!self.redo.is_empty(), glyph::REDO, tr("Redo"), Act::Redo),
                ];
                let mut m: Vec<Item> = all.into_iter().filter(|x| x.0).map(|(_, g, l, a)| Item::row(g, l, "", a)).collect();
                if p.asked.many {
                    m.push(Item::row(glyph::SELECT, tr("Select all"), "", Act::All));
                }
                if !m.is_empty() {
                    m.push(Item::Line);
                }
                m.push(Item::choice(self.manner.pane, tr("Details pane"), Act::Pane));
                m.push(Item::choice(self.manner.preview, tr("Preview pane"), Act::Preview));
                m.push(Item::Line);
                if c.change {
                    m.push(Item::row(g::DELETE, tr("Delete"), "", Act::Delete));
                    m.push(Item::row(glyph::RENAME, tr("Rename"), "", Act::Rename));
                }
                if c.some {
                    m.push(Item::row(g::INFO, tr("Properties"), "", Act::Properties));
                    m.push(Item::Line);
                }
                m.push(Item::row(g::CLOSE, tr("Close"), "", Act::Close));
                self.open_menu(m, at, false);
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }
    fn fold(&mut self) {
        let now = self.unit().1;
        let Some(p) = &mut self.picker else { return };
        if !p.kept.folded {
            p.kept.height = now;
        }
        p.kept.folded ^= true;
        let high = if p.kept.folded { HEAD + p.foot() } else { p.kept.height };
        let w = self.size.0;
        unsafe {
            let _ = SetWindowPos(util::hwnd(self.win), None, 0, 0, w, (high * self.k).round() as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.relay();
    }
    /// Double click or Enter in the list.
    pub fn open_chosen(&mut self) {
        match self.chosen_folder().map(|e| e.path.clone()) {
            Some(d) => self.go(Place::Folder(d)),
            None => self.accept(),
        }
    }
    pub fn end_choosing(&mut self) {
        self.keep_choosing();
        if let Some(p) = &self.picker {
            p.leave();
            p.back(self.win);
        }
    }
    fn keep_choosing(&mut self) {
        let (w, h) = self.unit();
        let m = (self.manner.pane, self.manner.preview);
        let Some(p) = &mut self.picker else { return };
        (p.kept.pane, p.kept.preview, p.kept.width) = (m.0, m.1, w);
        if !p.kept.folded {
            p.kept.height = h;
        }
        let _ = store::save(&kept_file(), &p.kept);
    }
}

/// Instead of the window with this number.
pub fn run(theirs: isize) -> Result<()> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        dialog::give_back(theirs);
        before(p);
    }));
    // What takes longest does not have to wait for theirs.
    let gfx = Gfx::new().ok();
    let Some(mut p) = Picker::new(theirs) else { return Ok(()) };
    p.gfx = gfx;
    super::start(&p.start(), Some(p))
}
