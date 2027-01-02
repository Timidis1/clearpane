//! Everything about sound: what plays, what listens, the programs, calls, and the sounds of Windows itself.
use super::prefs::{List, Pick};
use super::*;
use smooth_core::i18n::percent;
use smooth_platform::chimes;
use smooth_platform::gear::{Detail, Fix, Listen, Piece, Quality, There};

const PHONE: char = '\u{E717}';
const TUNE: char = '\u{E9E9}';
const WAVES: char = '\u{E8D6}';
const PADDING: f32 = 14.0;
const HEAD: f32 = 58.0;
const ROW: f32 = 46.0;
/// How high the output or the input is while it is folded.
const SHUT: f32 = 72.0;

fn set(d: Do) -> Act {
    Act::Desk(d)
}
fn fix(id: &str, f: Fix) -> Act {
    set(Do::Fix(id.into(), f))
}
fn picture(p: &Piece) -> char {
    match p.form {
        3 | 5 => g::HEADPHONES,
        8 | 9 if !p.input => g::SCREEN,
        _ if p.input => g::MIC,
        _ => g::SPEAKER,
    }
}
impl Desk {
    pub fn piece(&self, id: &str) -> Option<&Piece> {
        self.gear.all.iter().find(|p| p.id == id)
    }
}

pub(super) fn page(l: &mut List) {
    let st = l.ui.st;
    if let Some(p) = st.desk.device.as_ref().and_then(|id| st.desk.piece(id)) {
        return one(l, p);
    }
    cards(l);
    l.whole(g::ADD, tr("Add a device"), set(Do::Go(Topic::Bluetooth)));
    let rest: Vec<&Piece> = st.desk.gear.all.iter().filter(|p| p.there != There::Ready).collect();
    if l.fold("sound:rest", g::HIDE, tr("Off or unplugged"), "", &rest.len().to_string(), !rest.is_empty()) {
        for p in rest {
            let sub = if p.there == There::Off { tr("Turned off") } else { tr("Not plugged in") };
            if let Some(r) = l.row(IconRef::Glyph(picture(p)), &p.name, &format!("{}, {sub}", p.of), 24.0) {
                let c = l.ui.c;
                l.ui.p.icon(g::RIGHT, rect(r.right() - 18.0, r.y, 18.0, r.h), 11.0, c.dim);
                l.ui.spot(super::prefs::card(r), &p.name, super::prefs::ROUND, set(Do::Device(Some(p.id.clone())))).detail = format!("{}, {sub}", p.of);
            }
        }
    }
    programs(l);
    calls(l);
    windows(l);
}

/// What plays beside what listens.
fn cards(l: &mut List) {
    let st = l.ui.st;
    let of = |input| st.desk.gear.all.iter().filter(move |p| p.input == input && p.there == There::Ready).collect::<Vec<_>>();
    let both = [of(false), of(true)];
    let folded = st.desk.unfolded.map(|open| !open);
    let most = both.iter().zip(folded).filter(|(_, f)| !f).map(|(v, _)| v.len()).max().unwrap_or(0).max(1) as f32;
    // Two open ones are as high as each other. One that is folded has nothing but its head.
    let heights = folded.map(|f| if f { SHUT } else { HEAD + 58.0 + most * ROW + 2.0 * PADDING });
    let h = heights[0].max(heights[1]);
    let Some(r) = l.take(h + 6.0) else { return };
    let r = rect(r.x, r.y, r.w, h);
    for ((n, all), r) in both.iter().enumerate().zip(r.columns(2, 12.0)) {
        card(l.ui, rect(r.x, r.y, r.w, heights[n]), n == 1, all);
    }
}
fn card(ui: &mut Ui, r: Rect, input: bool, all: &[&Piece]) {
    let (st, c) = (ui.st, ui.c);
    let d = &st.desk;
    ui.p.fill(r, 18.0, c.card);
    let mut a = r.inset(PADDING, PADDING);
    let id = if input { &d.mics.device } else { &st.sound.device };
    let now = d.piece(id);
    let title = if input { tr("Input") } else { tr("Output") };

    let shut = !d.unfolded[input as usize];
    let (v, muted) = if input { (d.mics.volume, d.mics.muted) } else { (st.sound.volume, st.sound.muted) };
    let shown = if muted { 0.0 } else { v };
    let head = a.cut_top(HEAD);
    ui.p.icon(now.map_or(if input { g::MIC } else { g::SPEAKER }, picture), rect(head.x, head.y, 38.0, 44.0), 32.0, c.text);
    let room = head.w - 50.0 - 74.0;
    let sub = now.map_or(if input { tr("No microphone") } else { tr("No output") }, |p| p.name.as_str());
    // The picture says which of the two it is. How loud it is would be out of sight otherwise.
    let (first, sub) = match shut {
        true if now.is_some() => (sub, if muted { tr("Muted").into() } else { percent((shown * 100.0).round() as u32) }),
        true => (sub, String::new()),
        false => (title, sub.into()),
    };
    ui.text(first, rect(head.x + 50.0, head.y + 1.0, room, 22.0), 15.5, 600, c.text);
    ui.text(&sub, rect(head.x + 50.0, head.y + 23.0, room, 18.0), 12.5, 400, c.dim);
    let fold = rect(head.right() - 32.0, head.y + 5.0, 34.0, 34.0);
    let s = ui.icon_button(fold, if shut { g::DOWN } else { g::UP }, if shut { tr("Expand") } else { tr("Collapse") }, set(Do::Fold(input)));
    s.detail = title.into();
    let Some(now) = now else { return };
    let b = rect(fold.x - 36.0, head.y + 5.0, 34.0, 34.0);
    if input {
        let (gl, label) = if d.testing { (g::STOP, tr("Stop")) } else { (g::PLAY, tr("Test")) };
        ui.icon_button(b, gl, label, set(Do::TestMic(!d.testing))).detail = title.into();
    } else {
        ui.icon_button(b, g::PLAY, tr("Test"), set(Do::Ring(now.id.clone()))).detail = title.into();
    }
    if shut {
        return;
    }

    let meter = a.cut_top(14.0);
    level(ui, rect(meter.x, meter.y, meter.w, 5.0), d.meters[input as usize]);
    let line = a.cut_top(44.0);
    let gl = match (muted, input) {
        (true, _) => g::MUTE,
        (_, true) => g::MIC,
        _ => g::VOLUME[3],
    };
    let mute = if input { set(Do::MuteMic(!muted)) } else { Act::Mute };
    ui.icon_button(rect(line.x - 6.0, line.y + 1.0, 32.0, 32.0), gl, if muted { tr("Unmute") } else { tr("Mute") }, mute).detail = title.into();
    ui.slider(rect(line.x + 32.0, line.y + 4.0, line.w - 78.0, 26.0), shown, None, &format!("{title}, {}", tr("Volume")), if input { Slide::Mic } else { Slide::Volume });
    ui.right(&percent((shown * 100.0).round() as u32), rect(line.right() - 44.0, line.y, 44.0, 34.0), 12.5, 400, c.dim);

    for p in all {
        let r = a.cut_top(ROW);
        let on = p.id == *id;
        let r = rect(r.x, r.y + 1.0, r.w, ROW - 2.0);
        if on {
            ui.p.fill(r, 12.0, c.raised);
        }
        ui.p.icon(picture(p), rect(r.x + 8.0, r.y, 20.0, r.h), 16.0, if on { c.accent } else { c.text });
        let call = d.gear.calls[input as usize] == p.id && d.gear.calls[input as usize] != *id;
        let right = r.right() - 34.0;
        let w = right - r.x - 38.0 - if call { 24.0 } else { 0.0 };
        ui.text(&p.name, rect(r.x + 38.0, r.cy() - 18.0, w, 19.0), 13.0, 600, c.text);
        ui.text(&p.of, rect(r.x + 38.0, r.cy() + 1.0, w, 17.0), 11.5, 400, c.dim);
        if call {
            ui.p.icon(PHONE, rect(right - 22.0, r.y, 20.0, r.h), 13.0, c.dim);
        }
        let act = set(if input { Do::Mic(p.id.clone()) } else { Do::Output(p.id.clone()) });
        let s = ui.spot(rect(r.x, r.y, r.w - 36.0, r.h), &p.name, 12.0, act);
        (s.role, s.detail) = (Role::Radio(on), p.of.clone());
        ui.icon_button(rect(right, r.cy() - 16.0, 32.0, 32.0), g::RIGHT, tr("Options"), set(Do::Device(Some(p.id.clone())))).detail = p.name.clone();
    }
}
fn level(ui: &mut Ui, r: Rect, v: f32) {
    let c = ui.c;
    ui.p.fill(r, r.h / 2.0, c.track);
    if v > 0.005 {
        ui.p.fill(rect(r.x, r.y, (r.w * v.min(1.0)).max(r.h), r.h), r.h / 2.0, c.good);
    }
}

/// Each program, how loud it is, and what it plays through.
fn programs(l: &mut List) {
    let st = l.ui.st;
    // One that only listens has something to set as well.
    let only: Vec<String> = st.desk.routes.iter().filter(|(exe, r)| r.listens && !st.sound.sessions.iter().any(|s| s.exe == **exe)).map(|r| r.0.clone()).collect();
    if st.sound.sessions.is_empty() && only.is_empty() {
        return;
    }
    l.section(tr("Volume mixer"));
    if let Some(r) = l.over(30.0) {
        let w = l.ui.p.measure(tr("Reset"), 12.5, 600).ceil() + 24.0;
        let s = l.ui.button(rect(r.right() - w, r.y + 1.0, w, 27.0), None, tr("Reset"), Kind::Normal, set(Do::ResetMix));
        s.detail = tr("Volume mixer").into();
    }
    let mut all: Vec<(String, Option<(f32, bool)>)> = st.sound.sessions.iter().map(|s| (s.exe.clone(), Some((s.volume, s.muted)))).collect();
    let mut only = only;
    only.sort();
    all.extend(only.into_iter().map(|e| (e, None)));
    // The longest name decides how long the sliders are, all of them.
    let named = all.iter().map(|(exe, _)| l.ui.p.measure(&program_name(st, exe), 13.0, 600).ceil()).fold(0.0, f32::max);
    let own = l.ui.p.measure(tr("System sounds"), 13.0, 600).ceil();
    for two in all.chunks(2) {
        if let Some(r) = l.take(46.0) {
            for ((exe, v), r) in two.iter().zip(r.columns(2, 26.0)) {
                program(l.ui, r, exe, *v, slider(r.w, named, own));
            }
        }
        for (exe, _) in two {
            let key = format!("mix:{exe}");
            if st.desk.open.contains(&key) {
                routes(l, exe);
            }
        }
    }
}
fn program_name(st: &State, exe: &str) -> String {
    if exe.is_empty() {
        tr("System sounds").into()
    } else {
        st.app_name(exe)
    }
}
/// Where a program unfolds.
const MORE: f32 = 28.0;
/// How long a slider is beside names of that length. It never gets so short that it is hard to use, and gives way a little
/// more for the one name that is always there, `own`.
fn slider(w: f32, name: f32, own: f32) -> f32 {
    let beside = |name: f32| w - MORE - 70.0 - name;
    beside(name).min(w * 0.4).max(beside(own).clamp(w * 0.25, w * 0.34)).floor()
}
/// `wide`: how long its slider is.
fn program(ui: &mut Ui, r: Rect, exe: &str, v: Option<(f32, bool)>, wide: f32) {
    let (st, c) = (ui.st, ui.c);
    let name = program_name(st, exe);
    match exe {
        "" => ui.p.icon(g::BELL, rect(r.x, r.y, 20.0, r.h), 16.0, c.text),
        _ => ui.picture(&IconRef::App(exe.into()), rect(r.x - 2.0, r.cy() - 12.0, 24.0, 24.0)),
    }
    let x = r.right() - MORE - wide;
    ui.text(&name, rect(r.x + 31.0, r.y, x - r.x - 68.0, r.h), 13.0, 600, c.text);
    if let Some((v, muted)) = v {
        let b = rect(x - 36.0, r.cy() - 16.0, 32.0, 32.0);
        ui.icon_button(b, if muted { g::MUTE } else { g::VOLUME[3] }, if muted { tr("Unmute") } else { tr("Mute") }, Act::MuteApp(exe.into(), !muted)).detail = name.clone();
        ui.slider(rect(x, r.cy() - 13.0, wide, 26.0), if muted { 0.0 } else { v }, None, &name, Slide::App(exe.into()));
    }
    // The sounds of Windows itself always go where everything goes.
    if st.desk.routes.contains_key(exe) {
        let key = format!("mix:{exe}");
        let open = st.desk.open.contains(&key);
        let b = rect(r.right() - MORE + 2.0, r.cy() - 14.0, 28.0, 28.0);
        ui.icon_button(b, if open { g::UP } else { g::DOWN }, tr("Options"), set(Do::Unfold(key))).detail = name;
    }
}
fn routes(l: &mut List, exe: &str) {
    let st = l.ui.st;
    let Some(route) = st.desk.routes.get(exe) else { return };
    let name = program_name(st, exe);
    for input in [false, true] {
        let to = &route.to[input as usize];
        let mut v: Vec<Pick> = vec![(tr("Whatever is in use").into(), to.is_empty(), set(Do::Route(exe.into(), input, String::new())))];
        v.extend(st.desk.gear.all.iter().filter(|p| p.input == input && p.there == There::Ready).map(|p| (whole(p), p.id == *to, set(Do::Route(exe.into(), input, p.id.clone())))));
        if let Some(r) = l.take(30.0) {
            let c = l.ui.c;
            l.ui.text(&format!("{name}: {}", if input { tr("Input") } else { tr("Output") }), rect(r.x + 31.0, r.y, r.w - 31.0, r.h), 12.5, 400, c.dim);
        }
        l.chips(&name, &v);
    }
}
/// With what it belongs to: most of them are called "Speakers".
fn whole(p: &Piece) -> String {
    if p.of.is_empty() {
        p.name.clone()
    } else {
        format!("{} ({})", p.name, p.of)
    }
}

fn calls(l: &mut List) {
    let st = l.ui.st;
    let names = [tr("Mute all other sounds"), tr("80% quieter"), tr("50% quieter"), tr("Leave them alone")];
    let now = st.desk.chimes.as_ref().map_or(1, |c| c.in_calls);
    l.section(tr("Calls"));
    let v: Vec<Pick> = (0..4).map(|n| (names[n].to_string(), now == n as u32, set(Do::InCalls(n as u32)))).collect();
    l.choose("sound:calls", PHONE, tr("Other sounds during a call"), "", names[now.min(3) as usize], &v);
    pages::mono(l);
}

/// Which sound there is for what.
fn windows(l: &mut List) {
    let st = l.ui.st;
    let Some(c) = &st.desk.chimes else { return };
    l.section(tr("System sounds"));
    l.switch(g::POWER, tr("Play the startup sound"), "", c.startup, set(Do::StartupSound(!c.startup)));
    let now = c.sets.iter().find(|s| s.0 == c.set).map_or(tr("Changed"), |s| s.1.as_str());
    let v: Vec<Pick> = c.sets.iter().map(|s| (s.1.clone(), s.0 == c.set, set(Do::ChimeSet(s.0.clone())))).collect();
    l.choose("sound:sets", WAVES, tr("Sound scheme"), "", now, &v);
    pages::typed(l, g::STASH, tr("Save as a new scheme"), "", Field::Chimes);
    if c.sets.iter().any(|s| s.0 == c.set) && ![chimes::USUAL, chimes::SILENT].contains(&c.set.as_str()) {
        let key = format!("chimes:{}", c.set);
        let sure = st.desk.sure.as_ref() == Some(&key);
        l.button(
            IconRef::Glyph(g::DELETE),
            tr("Delete this scheme"),
            now,
            if sure { tr("Really?") } else { tr("Delete") },
            if sure { Kind::Primary } else { Kind::Normal },
            set(Do::DeleteChimes(c.set.clone())),
        );
    }
    let mut last = "";
    for x in &c.all {
        let group = format!("chimes:{}", x.app);
        if last != x.app {
            last = &x.app;
            let n = c.all.iter().filter(|y| y.app == x.app).count();
            l.fold(&group, g::BELL, &x.app_name, "", &n.to_string(), true);
        }
        if !st.desk.open.contains(&group) {
            continue;
        }
        let stem = |f: &str| if f.is_empty() { tr("None").to_string() } else { smooth_platform::util::file_stem(f) };
        let key = format!("chime:{}:{}", x.app, x.key);
        let open = l.fold(&key, if x.file.is_empty() { g::MUTE } else { WAVES }, &x.name, "", &stem(&x.file), true);
        if !open {
            continue;
        }
        if let Some(r) = l.take(40.0) {
            let mut at = r.x + 31.0;
            let mut one = |label: &str, kind, act| {
                let w = l.ui.p.measure(label, 13.0, 600).ceil() + 30.0;
                l.ui.button(rect(at, r.y + 2.0, w, 32.0), None, label, kind, act).detail = x.name.clone();
                at += w + 8.0;
            };
            if !x.file.is_empty() {
                one(tr("Play"), Kind::Primary, set(Do::PlayChime(x.file.clone())));
            }
            one(tr("Choose a file"), Kind::Normal, set(Do::FindChime(x.app.clone(), x.key.clone())));
        }
        let mut v: Vec<Pick> = vec![(tr("None").into(), x.file.is_empty(), set(Do::Chime(x.app.clone(), x.key.clone(), String::new())))];
        v.extend(c.files.iter().map(|f| (stem(f), f.eq_ignore_ascii_case(&x.file), set(Do::Chime(x.app.clone(), x.key.clone(), f.clone())))));
        l.chips(&x.name, &v);
    }
}

/// Everything about one device.
fn one(l: &mut List, p: &Piece) {
    let st = l.ui.st;
    let n = p.input as usize;
    if let Some(r) = l.take(52.0) {
        let c = l.ui.c;
        l.ui.p.icon(g::BACK, rect(r.x, r.y, 20.0, r.h), 14.0, c.dim);
        l.ui.p.icon(picture(p), rect(r.x + 34.0, r.y, 30.0, r.h), 24.0, c.text);
        l.ui.text(&p.name, rect(r.x + 78.0, r.y + 5.0, r.w - 80.0, 22.0), 15.5, 600, c.text);
        l.ui.text(&p.of, rect(r.x + 78.0, r.y + 27.0, r.w - 80.0, 18.0), 12.5, 400, c.dim);
        l.ui.spot(r.inset(-10.0, 0.0), tr("Back"), 12.0, set(Do::Device(None))).detail = p.name.clone();
    }
    l.gap(6.0);
    if p.there != There::Unplugged {
        l.switch(g::POWER, tr("Turned on"), "", p.there == There::Ready, fix(&p.id, Fix::On(p.there != There::Ready)));
    }
    pages::typed(l, g::TEXT, tr("Name"), &p.name, Field::Device);
    let d = st.desk.detail.as_ref().filter(|d| d.id == p.id);
    if p.there == There::Ready {
        let g_ = &st.desk.gear;
        let usual = g_.usual[n] == p.id;
        l.one_of(if p.input { g::MIC } else { g::VOLUME[3] }, tr("Use for everything"), "", usual && g_.calls[n] == p.id, fix(&p.id, Fix::Use));
        l.one_of(PHONE, tr("Use for calls"), "", g_.calls[n] == p.id, fix(&p.id, Fix::UseForCalls));
        if let Some(d) = d {
            ready(l, p, d);
        }
    } else if p.there == There::Unplugged {
        l.note(tr("Not plugged in"));
    }
    if let Some(d) = d.filter(|d| !d.instance.is_empty()) {
        l.button(IconRef::Glyph(g::SETTINGS), tr("Driver"), "", tr("Open"), Kind::Normal, set(Do::Driver(d.instance.clone())));
    }
}
fn ready(l: &mut List, p: &Piece, d: &Detail) {
    let st = l.ui.st;
    let id = p.id.as_str();
    l.section(tr("Volume"));
    if let Some(r) = l.take(16.0) {
        level(l.ui, rect(r.x, r.y + 2.0, r.w, 5.0), st.desk.meters[p.input as usize]);
    }
    l.slider(if d.muted { g::MUTE } else { g::VOLUME[3] }, tr("Volume"), if d.muted { 0.0 } else { d.volume }, Slide::Piece);
    l.switch(g::MUTE, tr("Mute"), "", d.muted, fix(id, Fix::Mute(!d.muted)));
    if p.input {
        l.button(IconRef::Glyph(g::MIC), tr("Test"), tr("Say something and watch the bar"), if st.desk.testing { tr("Stop") } else { tr("Test") }, Kind::Normal, set(Do::TestMic(!st.desk.testing)));
    } else {
        l.button(IconRef::Glyph(g::PLAY), tr("Test"), "", tr("Play"), Kind::Normal, set(Do::Ring(id.into())));
    }
    for (n, x) in d.gains.iter().enumerate() {
        // Drivers name it in the language of Windows, if at all.
        let name = if x.name.is_empty() { tr("Boost") } else { &x.name };
        l.slider_of(g::MIC, name, (x.now - x.from) / (x.to - x.from), &format!("+{} dB", x.now.round()), Slide::Gain(n));
    }
    if let Some(on) = d.levels_itself {
        l.switch(TUNE, tr("Adjust the level by itself"), "", on, fix(id, Fix::LevelsItself(!on)));
    }
    if d.sides.len() > 1 {
        let even = d.sides.iter().all(|s| (s - d.sides[0]).abs() < 0.01);
        if l.fold("sound:sides", super::glyph::SWAP, tr("Balance"), "", if even { tr("Even") } else { tr("Changed") }, true) {
            for (n, v) in d.sides.iter().enumerate() {
                l.slider(g::SPEAKER, side(d, n), *v, Slide::Side(n as u32));
            }
        }
    }
    l.section(tr("Sound"));
    if d.quality.rate > 0 {
        let v: Vec<Pick> = d.qualities.iter().map(|q| (say(*q), *q == d.quality, fix(id, Fix::Quality(*q)))).collect();
        l.choose("sound:quality", TUNE, tr("Quality"), "", &say(d.quality), &v);
    }
    if d.setups.len() > 1 {
        let v: Vec<Pick> = d.setups.iter().map(|m| (setup(*m).to_string(), *m == d.setup, fix(id, Fix::Setup(*m)))).collect();
        l.choose("sound:setup", g::SPEAKER, tr("Speaker setup"), "", setup(d.setup), &v);
    }
    if let Some(on) = d.full_range {
        l.switch(g::SPEAKER, tr("Full-range speakers"), tr("Large ones that play deep sounds themselves"), on, fix(id, Fix::FullRange(!on)));
    }
    if !d.spaces.is_empty() {
        let mut v: Vec<Pick> = vec![(tr("Off").into(), d.space.is_empty(), fix(id, Fix::Space(String::new())))];
        v.extend(d.spaces.iter().map(|s| (s.1.clone(), s.0.eq_ignore_ascii_case(&d.space), fix(id, Fix::Space(s.0.clone())))));
        let now = v.iter().find(|x| x.1).map_or(String::new(), |x| x.0.clone());
        l.choose("sound:space", g::HEADPHONES, tr("Spatial sound"), "", &now, &v);
    }
    if let Some(on) = d.effects {
        l.switch(WAVES, tr("Audio enhancements"), "", on, fix(id, Fix::Effects(!on)));
    }
    if let Some(x) = &d.listen {
        l.gap(10.0);
        l.switch(g::HEADPHONES, tr("Listen to this device"), "", x.on, fix(id, Fix::Listen(Listen { on: !x.on, ..x.clone() })));
        let to = |to: &str| fix(id, Fix::Listen(Listen { to: to.into(), ..x.clone() }));
        let mut v: Vec<Pick> = vec![(tr("Whatever is in use").into(), x.to.is_empty(), to(""))];
        v.extend(st.desk.gear.all.iter().filter(|p| !p.input && p.there == There::Ready).map(|p| (whole(p), p.id == x.to, to(&p.id))));
        let now = v.iter().find(|x| x.1).map_or(tr("Not plugged in").to_string(), |x| x.0.clone());
        l.choose("sound:listen", g::SPEAKER, tr("Play through"), "", &now, &v);
        l.switch(g::POWER, tr("Also on battery"), "", x.on_battery, fix(id, Fix::Listen(Listen { on_battery: !x.on_battery, ..x.clone() })));
    }
    l.section(tr("Exclusive use"));
    l.switch(g::LOCK, tr("Programs may use it alone"), tr("Nothing else is heard then"), d.alone.0, fix(id, Fix::Alone(!d.alone.0)));
    if d.alone.0 {
        l.switch(g::UP, tr("Those programs go first"), "", d.alone.1, fix(id, Fix::AloneFirst(!d.alone.1)));
    }
    l.button(IconRef::Glyph(g::RESTART), tr("Defaults"), tr("Quality and exclusive use"), tr("Reset"), Kind::Normal, fix(id, Fix::Defaults));
}
fn say(q: Quality) -> String {
    let khz = q.rate as f32 / 1000.0;
    let khz = if q.rate.is_multiple_of(1000) { format!("{khz:.0}") } else { format!("{khz:.1}") };
    let khz = if smooth_core::i18n::decimal_comma() { khz.replace('.', ",") } else { khz };
    format!("{} bit, {khz} kHz", q.bits)
}
fn setup(mask: u32) -> &'static str {
    match mask {
        4 => tr("Mono"),
        3 => tr("Stereo"),
        0x33 => tr("Quadraphonic"),
        0x3f => "5.1",
        0x60f => "5.1 Surround",
        0x63f => "7.1 Surround",
        _ => tr("Other"),
    }
}
/// The name of a speaker, by its place among those there are.
fn side(d: &Detail, n: usize) -> &'static str {
    let bit = (0..18).map(|b| 1u32 << b).filter(|b| d.setup & b != 0).nth(n).unwrap_or(0);
    match (bit, d.sides.len()) {
        (1, 2) => tr("Left"),
        (2, 2) => tr("Right"),
        (1, _) => tr("Front left"),
        (2, _) => tr("Front right"),
        (4, _) => tr("Center"),
        (8, _) => tr("Subwoofer"),
        (0x10, _) => tr("Rear left"),
        (0x20, _) => tr("Rear right"),
        (0x200, _) => tr("Side left"),
        (0x400, _) => tr("Side right"),
        _ => tr("Other"),
    }
}

/// Made up, for pictures of it.
pub(super) fn demo(st: &mut State) {
    use smooth_platform::{chimes::Chime, gear::*};
    let piece = |id: &str, name: &str, of: &str, input, form, there| Piece { id: id.into(), name: name.into(), of: of.into(), input, form, there };
    let d = &mut st.desk;
    d.gear = Gear {
        all: vec![
            piece("a", "Headphones", "Wireless Headset", false, 3, There::Ready),
            piece("b", "Speakers", "Realtek(R) Audio", false, 1, There::Ready),
            piece("c", "Monitor", "NVIDIA High Definition Audio", false, 9, There::Ready),
            piece("o", "Digital Output", "Realtek(R) Audio", false, 8, There::Off),
            piece("Microphone (USB)", "Microphone", "USB Microphone", true, 4, There::Ready),
            piece("Webcam", "Microphone", "Webcam", true, 4, There::Ready),
            piece("l", "Line In", "Realtek(R) Audio", true, 2, There::Unplugged),
        ],
        usual: ["a".into(), "Microphone (USB)".into()],
        calls: ["b".into(), "Microphone (USB)".into()],
    };
    d.meters = [0.55, 0.35];
    let q = |rate, bits| Quality { rate, bits, room: bits };
    d.detail = Some(Detail {
        id: "a".into(),
        volume: 0.62,
        sides: vec![0.62, 0.62],
        quality: q(48000, 24),
        qualities: vec![q(44100, 16), q(44100, 24), q(48000, 16), q(48000, 24), q(96000, 24)],
        setup: 3,
        setups: vec![3, 0x63f],
        full_range: Some(true),
        alone: (true, true),
        effects: Some(true),
        spaces: vec![("s".into(), "Windows Sonic".into()), ("d".into(), "Dolby Atmos".into())],
        gains: vec![Gain { name: String::new(), from: 0.0, to: 30.0, now: 10.0 }],
        levels_itself: Some(false),
        listen: Some(Listen { on: false, to: String::new(), on_battery: true }),
        instance: "x".into(),
        ..Default::default()
    });
    d.routes = [r"C:\Windows\explorer.exe", r"C:\Windows\notepad.exe"].map(|e| (e.to_string(), Route { pids: vec![1], ..Default::default() })).into();
    let chime = |key: &str, name: &str, file: &str| Chime { app: ".Default".into(), app_name: "Windows".into(), key: key.into(), name: name.into(), file: file.into() };
    d.chimes = Some(smooth_platform::chimes::Chimes {
        sets: vec![(".Default".into(), "Windows Default".into()), (".None".into(), "No Sounds".into())],
        set: ".Default".into(),
        all: vec![chime("a", "Asterisk", r"C:\Windows\Media\chord.wav"), chime("b", "Close Program", "")],
        files: vec![r"C:\Windows\Media\chimes.wav".into(), r"C:\Windows\Media\chord.wav".into(), r"C:\Windows\Media\ding.wav".into()],
        startup: true,
        in_calls: 1,
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_slider_is_never_too_short() {
        use super::slider;
        let en = |name| slider(300.0, name, 90.0);
        assert_eq!((en(40.0), en(90.0), en(900.0)), (120.0, 112.0, 102.0));
        assert_eq!((slider(300.0, 118.0, 118.0), slider(300.0, 900.0, 900.0)), (84.0, 75.0), "a long word for the sounds of Windows");
    }
}
