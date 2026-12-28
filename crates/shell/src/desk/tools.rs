//! What can be done with the row that is chosen, along the bottom of the Task Manager.
use super::tasks::{find, main_of, meant, name, starter_name, status};
use super::*;
use smooth_core::procs::Kind as Sort;
use smooth_platform::services::{State as Run, Turn};

const LINE: f32 = 28.0;
const AIR: f32 = 7.0;

/// Something in there, and where, counted from the top left of the bar.
enum Item {
    Text(String, f32, u16, bool),
    Pill(Pill),
    Picture(IconRef),
    Field,
}
struct Pill {
    label: String,
    act: Act,
    kind: Kind,
    /// Of several that belong together or a switch, whether it is on.
    on: Option<bool>,
}
fn pill(label: &str, act: Do) -> Pill {
    Pill { label: label.into(), act: Act::Desk(act), kind: Kind::Normal, on: None }
}
fn lit(label: &str, on: bool, act: Do) -> Pill {
    Pill { on: Some(on), ..pill(label, act) }
}
/// Some have a picture instead of a word.
fn glyph(s: &str) -> Option<char> {
    s.chars().next().filter(|ch| ('\u{E000}'..'\u{F8FF}').contains(ch))
}
struct Flow {
    w: f32,
    x: f32,
    y: f32,
    out: Vec<(Rect, Item)>,
}
impl Flow {
    fn next(&mut self) {
        if self.x > 0.0 {
            (self.x, self.y) = (0.0, self.y + LINE + AIR);
        }
    }
    fn put(&mut self, w: f32, item: Item) {
        let w = w.min(self.w);
        if self.x > 0.0 && self.x + w > self.w {
            self.next();
        }
        self.out.push((rect(self.x, self.y, w, LINE), item));
        self.x += w + AIR;
    }
    fn pill(&mut self, ui: &Ui, p: Pill) {
        let w = if glyph(&p.label).is_some() { LINE } else { ui.p.measure(&p.label, 12.5, 600).ceil() + 24.0 };
        self.put(w.max(LINE), Item::Pill(p));
    }
    /// A name in front of what belongs to it.
    fn label(&mut self, ui: &Ui, s: &str) {
        self.next();
        let w = ui.p.measure(s, 12.5, 400).ceil() + 10.0;
        self.put(w, Item::Text(s.into(), 12.5, 400, true));
    }
    /// A short fact: what it is, and its value.
    fn fact(&mut self, ui: &Ui, name: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        let (a, b) = (ui.p.measure(name, 12.0, 400).ceil() + 1.0, ui.p.measure(value, 12.0, 600).ceil() + 1.0);
        if self.x > 0.0 && self.x + a + b + 6.0 > self.w {
            (self.x, self.y) = (0.0, self.y + 21.0);
        }
        let y = self.y;
        self.out.push((rect(self.x, y, a, 20.0), Item::Text(name.into(), 12.0, 400, true)));
        let left = self.w - self.x - a - 6.0;
        self.out.push((rect(self.x + a + 6.0, y, b.min(left), 20.0), Item::Text(value.into(), 12.0, 600, false)));
        self.x += a + b.min(left) + 24.0;
    }
}
/// The desktop of Windows and the taskbar. It is started again instead.
pub fn is_explorer(g: &Group) -> bool {
    g.key.ends_with(r"\windows\explorer.exe") && g.kind != Sort::Behind
}
/// Many of Windows' own share a program, and have nothing else in common.
pub fn endable(g: &Group, one: bool) -> bool {
    one || g.kind != Sort::Windows || g.procs.len() == 1 || is_explorer(g)
}

/// The name, its picture, what can be done at once, and what else there is.
type Bar = (String, Option<IconRef>, Vec<Pill>, bool);
fn bar(st: &State, key: &str) -> Option<Bar> {
    let d = &st.desk;
    let sure = d.sure.as_deref() == Some(key);
    let main = |label: &str, act: Do| Pill { kind: Kind::Primary, ..pill(if sure { tr("Really?") } else { label }, act) };
    if let Some(n) = key.strip_prefix("service:") {
        let s = d.services.iter().find(|s| s.name == n)?;
        let mut v = vec![pill(tr("Search online"), Do::Online(s.title.clone()))];
        if s.pid > 0 {
            v.push(pill(tr("Details"), Do::ToDetails(s.pid)));
        }
        v.push(pill(tr("Open services"), Do::Program("services.msc")));
        let turn = |label: &str, t| main(label, Do::Service(n.into(), t));
        match s.state {
            Run::Running | Run::Paused => {
                v.push(pill(tr("Restart"), Do::Service(n.into(), Turn::Restart)));
                v.push(turn(tr("Stop"), Turn::Stop));
            }
            Run::Stopped => v.push(turn(tr("Start"), Turn::Start)),
            Run::Busy => {}
        }
        return Some((s.title.clone(), None, v, false));
    }
    if let Some(app) = key.strip_prefix("used:") {
        if !app.contains('\\') {
            return None;
        }
        let name = st.names.get(app).cloned().unwrap_or_else(|| smooth_platform::util::file_stem(app));
        return Some((name.clone(), Some(IconRef::App(app.into())), vec![pill(tr("Search online"), Do::Online(name)), pill(tr("Open file location"), Do::Place(app.into()))], false));
    }
    if let Some(k) = key.strip_prefix("start:") {
        let (n, s) = d.facts.starters.iter().enumerate().find(|s| s.1.key() == k)?;
        let (name, icon) = starter_name(st, s);
        let mut v = vec![pill(tr("Search online"), Do::Online(name.clone()))];
        if !s.exe.is_empty() {
            v.push(pill(tr("Properties"), Do::Properties(s.exe.clone())));
            v.push(pill(tr("Open file location"), Do::Place(s.exe.clone())));
        }
        v.push(Pill { kind: Kind::Primary, ..pill(if s.on { tr("Switch off") } else { tr("Switch on") }, Do::Start(n, !s.on)) });
        return Some((name, Some(icon), v, false));
    }
    if let Some(id) = key.strip_prefix("session:") {
        let id: u32 = id.parse().ok()?;
        let s = d.sessions.iter().find(|s| s.id == id)?;
        let v = vec![
            Pill { act: Act::Url("ms-settings:otherusers".into()), ..pill(tr("Manage accounts"), Do::More) },
            pill(if d.sure.as_deref() == Some("leave") { tr("Really?") } else { tr("Disconnect") }, Do::Leave(id)),
            main(tr("Sign out"), Do::SignOut(id)),
        ];
        return Some((s.user.clone(), Some(IconRef::Glyph(g::PERSON)), v, !s.mine));
    }
    let (g, one) = find(st, key)?;
    let p = main_of(st, key)?;
    let title = one.map_or_else(|| name(st, g), |p| d.titles.get(&p.pid).cloned().unwrap_or_else(|| p.image.clone()));
    let app = if !g.app.is_empty() && st.app(&g.app).is_some() { g.app.clone() } else { g.exe.clone() };
    let icon = if app.is_empty() { IconRef::Glyph(g::SETTINGS) } else { IconRef::App(app) };
    let mut v = vec![];
    let eco = one.map_or_else(|| g.procs.iter().all(|p| p.eco), |p| p.eco);
    if g.kind != Sort::Windows {
        v.push(lit(tr("Efficiency"), eco, Do::Eco(!eco)));
    }
    if d.leaf != Leaf::Details {
        v.push(pill(tr("Details"), Do::ToDetails(p.pid)));
    }
    if !g.exe.is_empty() {
        v.push(pill(tr("Folder"), Do::Place(g.exe.clone())));
    }
    if endable(g, one.is_some()) {
        v.push(main(if one.is_none() && is_explorer(g) { tr("Restart") } else { tr("End") }, Do::End(key.into())));
    }
    Some((title, Some(icon), v, true))
}

/// What else can be done with a program, and what is known about it.
fn more(ui: &Ui, f: &mut Flow, key: &str, facts: bool) {
    let st = ui.st;
    let d = &st.desk;
    if key.starts_with("session:") {
        f.next();
        let w = ui.p.measure(tr("Send"), 12.5, 600).ceil() + 30.0;
        f.put(f.w - w - AIR, Item::Field);
        f.pill(ui, Pill { kind: Kind::Primary, ..pill(tr("Send"), Do::Tell) });
        return;
    }
    let (Some(p), Some((_, who))) = (main_of(st, key), meant(st, key)) else { return };
    let about = d.about.as_ref().filter(|a| a.pid == p.pid).cloned().unwrap_or_default();
    if facts {
        f.next();
        f.fact(ui, "PID", &p.pid.to_string());
        f.fact(ui, tr("Status"), status(p));
        f.fact(ui, tr("User"), d.owners.get(&p.pid).map_or("", |s| s));
        f.fact(ui, tr("Administrator"), about.admin.map_or("", |on| if on { tr("Yes") } else { tr("No") }));
        f.fact(ui, tr("Type"), about.built);
        f.fact(ui, tr("Threads"), &p.threads.to_string());
        f.fact(ui, tr("Handles"), &p.handles.to_string());
        f.fact(ui, tr("Publisher"), &about.publisher);
        f.fact(ui, tr("Version"), &about.version);
        f.fact(ui, tr("Command line"), &about.command);
        f.x = 0.0;
        f.y += 27.0;
    }
    if let Some(rank) = about.rank {
        f.label(ui, tr("Priority"));
        let names = [tr("Low"), tr("Below normal"), tr("Normal"), tr("Above normal"), tr("High"), tr("Realtime")];
        for (n, s) in names.into_iter().enumerate() {
            f.pill(ui, lit(s, n == rank, Do::Rank(n)));
        }
    }
    if let Some((mine, all)) = about.cores.filter(|c| c.1.count_ones() > 1) {
        f.label(ui, tr("Processors"));
        f.pill(ui, lit(tr("All"), mine == all, Do::Cores(all)));
        for n in (0..64).filter(|n| all >> n & 1 == 1) {
            let on = mine >> n & 1 == 1;
            // From all of them the first press chooses only that one. One has to stay.
            let to = if mine == all { 1 << n } else { mine ^ 1 << n };
            f.pill(ui, lit(&n.to_string(), on && mine != all, Do::Cores(if to == 0 { mine } else { to })));
        }
    }
    f.next();
    f.pill(ui, pill(tr("Search online"), Do::Online(find(st, key).map_or(String::new(), |(g, _)| if g.kind == Sort::Windows { p.image.clone() } else { name(st, g) }))));
    if !p.exe.is_empty() {
        f.pill(ui, pill(tr("Properties"), Do::Properties(p.exe.clone())));
    }
    if d.services.iter().any(|s| s.pid == p.pid) || p.image.eq_ignore_ascii_case("svchost.exe") {
        f.pill(ui, pill(tr("Go to services"), Do::ToServices(p.pid)));
    }
    f.pill(ui, pill(tr("Analyze wait chain"), Do::Waits(p.pid)));
    f.pill(ui, pill(tr("Create dump file"), Do::Dump(p.pid)));
    if let Some(on) = about.pretend {
        f.pill(ui, lit(tr("UAC virtualization"), on, Do::Pretend(!on)));
    }
    if who.len() == 1 {
        let sure = d.sure.as_deref() == Some("tree");
        f.pill(ui, pill(if sure { tr("Really?") } else { tr("End process tree") }, Do::EndTree(p.pid)));
    }
}

pub fn draw(ui: &mut Ui, a: &mut Rect) {
    let (c, st) = (ui.c, ui.st);
    let d = &st.desk;
    let Some(key) = d.on.clone() else { return };
    let Some((title, icon, pills, some)) = bar(st, &key) else { return };
    let build = |ui: &Ui, facts: bool| {
        let mut f = Flow { w: a.w - 24.0, x: 0.0, y: 0.0, out: vec![] };
        let pw: f32 = pills.iter().map(|p| (ui.p.measure(&p.label, 12.5, 600).ceil() + 24.0).max(LINE) + AIR).sum::<f32>() + if some { LINE + AIR } else { 0.0 };
        let tw = ui.p.measure(&title, 13.0, 600).ceil() + 2.0;
        let front = if icon.is_some() { 32.0 } else { 0.0 };
        if let Some(i) = &icon {
            f.out.push((rect(0.0, 2.0, 24.0, 24.0), Item::Picture(i.clone())));
        }
        // The name gives way, but not altogether.
        let room = f.w - front - pw - 8.0;
        let one = room >= tw.min(110.0);
        f.out.push((rect(front, 0.0, tw.min(if one { room } else { f.w - front }), LINE), Item::Text(title.clone(), 13.0, 600, false)));
        if one {
            // A hair of room, so that rounding does not break the line.
            f.x = f.w - pw + AIR - 1.0;
        } else {
            f.y = LINE + AIR;
        }
        for p in &pills {
            f.pill(ui, Pill { label: p.label.clone(), act: p.act.clone(), ..*p });
        }
        if some {
            let gl = if d.more { g::DOWN } else { g::MORE };
            f.pill(ui, Pill { label: gl.to_string(), ..lit("", d.more, Do::More) });
        }
        if some && d.more {
            more(ui, &mut f, &key, facts);
        }
        f
    };
    let high = |f: &Flow| f.out.iter().map(|i| i.0.bottom()).fold(0.0, f32::max) + 20.0;
    let mut f = build(ui, true);
    // In a low window something of the list has to stay.
    if a.h - high(&f) < 150.0 {
        f = build(ui, false);
    }
    let mut r = a.cut_bottom(high(&f) + 8.0);
    r.cut_top(8.0);
    ui.p.fill(r, 16.0, c.raised);
    let (x, y) = (r.x + 12.0, r.y + 10.0);
    for (r, item) in f.out {
        let r = rect(x + r.x, y + r.y, r.w, r.h);
        match item {
            Item::Text(s, size, weight, dim) => ui.text(&s, r, size, weight, if dim { c.dim } else { c.text }),
            Item::Picture(IconRef::Glyph(gl)) => ui.p.icon(gl, r, 16.0, c.dim),
            Item::Picture(i) => ui.picture(&i, r),
            Item::Field => ui.field(r, Field::Note, tr("Message"), None, 13.0),
            Item::Pill(p) => {
                let on = p.on == Some(true);
                let glyph = glyph(&p.label);
                let (bg, fg) = if p.kind == Kind::Primary || on && glyph.is_none() { (c.accent, c.on_accent) } else { (c.track, c.text) };
                ui.p.fill(r, 12.0, bg);
                let label = if glyph.is_some() { tr("More") } else { &p.label };
                match glyph {
                    Some(gl) => ui.p.icon(gl, r, 13.0, fg),
                    None => ui.center(label, r.inset(5.0, 0.0), 12.5, 600, fg),
                }
                let s = ui.spot(r, label, 12.0, p.act);
                s.detail = title.clone();
                if let Some(on) = p.on {
                    s.role = Role::Toggle(on);
                }
            }
        }
    }
}
