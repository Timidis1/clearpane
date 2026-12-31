//! The pages with one switch after another: updates, storage, privacy, time, games, and parts of others.
use super::prefs::{parts, List, Pick};
use super::*;
use smooth_core::night::{Night, When};
use smooth_platform::admin::Task;
use smooth_platform::dials::{Dial, DOUBLE, TRAILS};
use smooth_platform::knobs::{Knob, Right, DESKTOP};
use smooth_platform::space::Kind as Folder;

const fn gl(c: char) -> IconRef {
    IconRef::Glyph(c)
}
fn set(d: Do) -> Act {
    Act::Desk(d)
}
impl List<'_, '_, '_> {
    fn knob(&mut self, icon: char, k: Knob, name: &str, sub: &str) {
        let on = self.ui.st.desk.facts.knobs.contains(&k);
        self.switch(icon, name, sub, on, set(Do::Knob(k, !on)));
    }
    /// One that is on or off, if this computer has it.
    fn dial(&mut self, icon: char, d: Dial, name: &str, sub: &str) {
        let Some(v) = self.ui.st.desk.facts.dials.get(&d).copied() else { return };
        self.switch(icon, name, sub, v == 1, set(if d.shared() { Do::Admin(Task::Dial(d, 1 - v.min(1))) } else { Do::Dial(d, 1 - v.min(1)) }));
    }
    /// A name of any length, over as many lines as it takes.
    fn tall(&mut self, icon: char, title: &str, sub: &str) {
        let w = self.w - 31.0;
        let h = self.ui.p.shared().measure(title, 13.0, 400, Some(w)).1;
        let Some(r) = self.take(h + if sub.is_empty() { 14.0 } else { 32.0 }) else { return };
        let c = self.ui.c;
        self.ui.p.icon(icon, rect(r.x, r.y + 6.0, 20.0, 20.0), 15.0, c.dim);
        self.ui.para(title, rect(r.x + 31.0, r.y + 7.0, w, h), 13.0, c.text);
        if !sub.is_empty() {
            self.ui.text(sub, rect(r.x + 31.0, r.y + 7.0 + h, w, 18.0), 12.0, 400, c.dim);
        }
    }
}

/// Of today, the time is what matters.
fn moment(st: &State, utc: i64) -> String {
    use smooth_platform::util::{now, to_local};
    let t = to_local(utc);
    if t.div_euclid(86400) == to_local(now()).div_euclid(86400) {
        st.clock(t.rem_euclid(86400) / 60)
    } else {
        date(st, utc)
    }
}
fn date(st: &State, utc: i64) -> String {
    let d = smooth_core::date::Date::from_days(smooth_platform::util::to_local(utc).div_euclid(86400));
    if d.y == st.today().y {
        smooth_core::i18n::long_date(d)
    } else {
        format!("{} {}", smooth_core::i18n::long_date(d), d.y)
    }
}

pub(super) fn updates(l: &mut List) {
    let st = l.ui.st;
    let d = &st.desk;
    let Some(u) = &d.updates else {
        l.note(tr("Looking for updates…"));
        return parts(l, Topic::Updates);
    };
    let looked = u.looked.map_or(String::new(), |t| tr("Last checked: {}").replace("{}", &moment(st, t)));
    match d.busy {
        Some(Busy::Look) => {
            l.row(gl(g::REFRESH), tr("Looking for updates…"), &looked, 0.0);
        }
        Some(Busy::Install) => {
            l.row(gl(g::DOWNLOAD), tr("Installing updates…"), tr("This can take a while. You can go on using your PC."), 0.0);
        }
        None => {
            if u.restart {
                let sure = d.sure.as_deref() == Some("restart");
                l.button(gl(g::RESTART), tr("Restart to finish the updates"), "", if sure { tr("Restart now?") } else { tr("Restart") }, Kind::Primary, set(Do::Restart));
            }
            if u.waiting.is_empty() {
                l.button(gl(g::CHECK), tr("Windows is up to date"), &looked, tr("Check for updates"), Kind::Normal, set(Do::LookForUpdates));
            } else {
                l.button(gl(g::DOWNLOAD), tr("Updates are ready"), &looked, tr("Install"), Kind::Primary, set(Do::Admin(Task::InstallUpdates)));
            }
        }
    }
    for t in &u.waiting {
        l.tall(g::DOWNLOAD, t, "");
    }
    l.section(tr("Pause"));
    match u.paused.as_deref().and_then(day) {
        Some(p) => l.button(gl(g::PAUSE), &tr("Paused until {}").replace("{}", &smooth_core::i18n::long_date(p)), "", tr("Resume"), Kind::Normal, set(Do::Admin(Task::PauseUpdates(0)))),
        None => {
            let v: Vec<Pick> = (1..=5).map(|w| (weeks(w), false, set(Do::Admin(Task::PauseUpdates(w * 7))))).collect();
            l.choose("pause", g::PAUSE, tr("Pause updates"), "", tr("Off"), &v);
        }
    }
    l.dial(g::BOLT, Dial::Newest, tr("Get the latest updates as soon as they are available"), tr("New features before they are there for everybody"));
    parts(l, Topic::Updates);
    if !u.done.is_empty() {
        l.section(tr("Recently installed"));
        for (at, name, ok) in u.done.iter().take(12) {
            let when = date(st, *at);
            l.tall(if *ok { g::CHECK } else { g::CLOSE }, name, &if *ok { when } else { format!("{}, {when}", tr("That did not work")) });
        }
    }
}
fn weeks(n: u32) -> String {
    if n == 1 {
        tr("1 week").into()
    } else {
        tr("{} weeks").replace("{}", &n.to_string())
    }
}
fn day(s: &str) -> Option<smooth_core::date::Date> {
    let mut p = s.get(..10)?.split('-');
    let mut n = || p.next()?.parse::<i32>().ok();
    let (y, m, d) = (n()?, n()?, n()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| smooth_core::date::Date::new(y, m as _, d as _))
}

pub(super) fn storage(l: &mut List) {
    let st = l.ui.st;
    let d = &st.desk;
    super::prefs::disks(l);
    l.section(tr("Clean up"));
    match &d.space {
        None => l.note(tr("Looking…")),
        Some(s) => {
            let one = |l: &mut List, icon, name: &str, n: u64, key: &str, label: &str, act: Do| {
                if n == 0 {
                    l.row(gl(icon), name, tr("Nothing to clean up"), 0.0);
                } else {
                    let sure = d.sure.as_deref() == Some(key);
                    let label = if sure { tr("Delete for good?") } else { label };
                    l.button(gl(icon), name, &bytes(n), label, if sure { Kind::Primary } else { Kind::Normal }, set(act));
                }
            };
            one(l, g::FILE, tr("Temporary files older than a week"), s.temp, "temp", tr("Delete"), Do::CleanTemp);
            one(l, g::DELETE, tr("Recycle Bin"), s.bin, "bin", tr("Empty"), Do::EmptyBin);
        }
    }
    l.section(tr("Clean up automatically"));
    let f = &d.facts;
    l.knob(g::REFRESH, Knob::StorageSense, tr("Storage Sense"), tr("Windows removes files you no longer need"));
    if f.knobs.contains(&Knob::StorageSense) {
        let v = [(0, tr("When space runs low")), (1, tr("Every day")), (7, tr("Every week")), (30, tr("Every month"))].map(|(n, s)| (s.to_string(), f.sense.0 == n, set(Do::SenseEvery(n))));
        l.choose("sense", g::CALENDAR, tr("How often"), "", v.iter().find(|x| x.1).map_or("", |x| x.0.as_str()), &v);
        let v = [0, 1, 14, 30, 60].map(|n| (days(n), f.sense.1 == n, set(Do::SenseBin(n))));
        l.choose("sense-bin", g::DELETE, tr("Empty the Recycle Bin after"), "", v.iter().find(|x| x.1).map_or("", |x| x.0.as_str()), &v);
        l.knob(g::FILE, Knob::CleanTemp, tr("Remove temporary files"), "");
    }
    if let Some(s) = &d.space {
        l.section(tr("Your folders"));
        for (k, path, n) in &s.folders {
            let (icon, name) = match k {
                Folder::Downloads => (g::DOWNLOAD, tr("Downloads")),
                Folder::Documents => (g::FILE, tr("Documents")),
                Folder::Pictures => (g::PICTURE, tr("Pictures")),
                Folder::Videos => (g::PLAY, tr("Videos")),
                Folder::Music => (g::HEADPHONES, tr("Music")),
                Folder::Desktop => (g::SCREEN, tr("Desktop")),
            };
            if let Some(r) = l.row(gl(icon), name, "", 100.0) {
                let c = l.ui.c;
                l.ui.right(&bytes(*n), r, 13.0, 400, c.dim);
                l.ui.spot(super::prefs::card(r), name, super::prefs::ROUND, set(Do::Folder(path.clone())));
            }
        }
    }
}
fn days(n: u32) -> String {
    match n {
        0 => tr("Never").into(),
        1 => tr("1 day").into(),
        n => tr("{} days").replace("{}", &n.to_string()),
    }
}

fn right(r: Right) -> (char, &'static str) {
    match r {
        Right::Place => (g::PLACE, tr("Location")),
        Right::Camera => (g::CAMERA, tr("Camera")),
        Right::Microphone => (g::MIC, tr("Microphone")),
        Right::Notifications => (g::BELL, tr("Notifications")),
        Right::Account => (g::PERSON, tr("Account info")),
        Right::Contacts => (g::PERSON, tr("Contacts")),
        Right::Calendar => (g::CALENDAR, tr("Calendar")),
        Right::Calls => ('\u{E717}', tr("Calls")),
        Right::Email => ('\u{E715}', tr("Email")),
        Right::Messages => ('\u{E8BD}', tr("Messages")),
        Right::Documents => (g::FILE, tr("Documents")),
        Right::Pictures => (g::PICTURE, tr("Pictures")),
        Right::Videos => (g::PLAY, tr("Videos")),
        Right::Music => (g::HEADPHONES, tr("Music")),
        Right::Files => (g::FOLDER, tr("All files")),
        Right::PhoneCalls => ('\u{E717}', tr("Phone calls")),
        Right::Tasks => (g::TODO, tr("Tasks")),
        Right::Radios => (g::WIFI[4], tr("Wi-Fi and Bluetooth switches")),
        Right::Devices => (g::BLUETOOTH, tr("Other devices")),
        Right::Diagnostics => (g::INFO, tr("Info about other apps")),
        Right::Downloads => (g::DOWNLOAD, tr("Downloads")),
        Right::Capture => (g::SCREEN, tr("Screenshots and recordings")),
        Right::Borderless => (super::glyph::TITLE_BAR, tr("Screenshots without a border")),
        Right::Models => (g::BOLT, tr("Text and image generation")),
        Right::Passkeys => (g::KEY, tr("Passkeys")),
    }
}
/// What people call an app of which only its family is known.
fn app(st: &State, family: &str) -> (IconRef, String) {
    if family == DESKTOP {
        return (gl(super::glyph::LAPTOP), tr("Desktop apps").into());
    }
    let of = |id: &str| id.split_once('!').is_some_and(|x| x.0.eq_ignore_ascii_case(family));
    st.apps.iter().find(|a| of(&a.id)).map_or_else(|| (gl(g::APPS), family.split('_').next().unwrap_or(family).into()), |a| (IconRef::App(a.id.clone()), a.name.clone()))
}
pub(super) fn privacy(l: &mut List) {
    let st = l.ui.st;
    l.section(tr("What apps may use"));
    for (r, c) in &st.desk.facts.rights {
        let (icon, name) = right(*r);
        let key = format!("right:{name}");
        let now = if c.on && !c.locked { tr("On") } else { tr("Off") };
        if !l.fold(&key, icon, name, "", now, true) {
            continue;
        }
        if c.locked {
            l.note(tr("Switched off for everybody on this PC"));
            continue;
        }
        l.switch(icon, tr("Allow apps to use this"), "", c.on, set(Do::Right(*r, None, !c.on)));
        for (family, on) in c.apps.iter().filter(|_| c.on) {
            let (icon, name) = app(st, family);
            l.switch_of(icon, &name, "", *on, set(Do::Right(*r, Some(family.clone()), !on)));
        }
        l.y += 6.0;
    }
    l.section(tr("Your data in Windows"));
    l.knob(g::PERSON, Knob::Advertising, tr("Personalized ads in apps"), "");
    l.knob(g::INFO, Knob::Tailored, tr("Tips and ads from your diagnostic data"), "");
    l.knob(g::APPS, Knob::Launches, tr("Remember which apps you open"), "");
    l.knob(g::GLOBE, Knob::SiteLanguages, tr("Websites may see your languages"), "");
    l.knob(g::MIC, Knob::OnlineSpeech, tr("Online speech recognition"), tr("Your voice is sent to Microsoft"));
}

pub(super) fn time(l: &mut List) {
    let st = l.ui.st;
    let c = &st.desk.facts.clock;
    l.section(tr("Date and time"));
    l.switch(g::CLOCK, tr("Set the time automatically"), "", c.auto, set(Do::Admin(Task::AutoTime(!c.auto))));
    l.switch(g::PLACE, tr("Set the time zone automatically"), "", c.auto_zone, set(Do::Admin(Task::AutoZone(!c.auto_zone))));
    let now = st.desk.zones.iter().find(|z| z.0 == c.zone).map_or(c.zone.as_str(), |z| z.1.as_str());
    if c.auto_zone {
        l.tall(g::GLOBE, now, "");
    } else if l.fold("zone", g::GLOBE, tr("Time zone"), now, "", true) {
        for (key, name) in &st.desk.zones {
            l.one_of(g::PLACE, name, "", *key == c.zone, set(Do::Zone(key.clone())));
        }
    }
    l.button(gl(g::REFRESH), tr("Sync the clock with the internet"), "", tr("Sync now"), Kind::Normal, set(Do::Admin(Task::SetClock)));
    l.section(tr("Typing"));
    l.knob(g::TEXT, Knob::Spelling, tr("Mark misspelled words"), "");
    l.knob(g::EDIT, Knob::Autocorrect, tr("Correct misspelled words"), "");
    l.knob(g::KEYBOARD, Knob::Predictions, tr("Suggest words while typing"), "");
}

pub(super) fn gaming(l: &mut List) {
    l.knob(g::SPEED, Knob::GameMode, tr("Game Mode"), tr("Games come before background apps"));
    l.knob(g::APPS, Knob::GameBar, tr("Open the Game Bar with a controller"), "");
    l.knob(g::PLAY, Knob::Captures, tr("Record recent gameplay"), tr("Always on while you play; games may run a little slower"));
}

pub(super) fn night(l: &mut List) {
    let st = l.ui.st;
    let Some((on, n)) = &st.desk.facts.night else { return };
    l.section(tr("Night light"));
    l.switch(g::NIGHT, tr("On now"), "", *on, set(Do::Night(!on)));
    l.slider(g::SUN, tr("Warmth"), n.warmth, Slide::Warmth);
    let when = |w: When| set(Do::NightPlan(Night { when: w, ..*n }));
    l.pick(g::CLOCK, tr("Schedule"), &[(When::Never, tr("Off")), (When::Sunset, tr("At sunset")), (When::Hours, tr("Set times"))].map(|(w, s)| (s.to_string(), n.when == w, when(w))));
    if n.when == When::Hours {
        for (key, name, now, from) in [("night-from", tr("Starts at"), n.from, true), ("night-to", tr("Ends at"), n.to, false)] {
            let mut v: Vec<u16> = (0..24).map(|h| h * 60).collect();
            if !v.contains(&now) {
                v.push(now);
                v.sort_unstable();
            }
            let v: Vec<Pick> = v.into_iter().map(|m| (st.clock(m as i64), m == now, set(Do::NightPlan(if from { Night { from: m, ..*n } } else { Night { to: m, ..*n } })))).collect();
            l.choose(key, g::CLOCK, name, "", &st.clock(now as i64), &v);
        }
    }
}

pub(super) fn nearby(l: &mut List) {
    let st = l.ui.st;
    let d = &st.desk;
    if let Some((pin, ask)) = &d.pin {
        if *ask {
            l.button(gl(g::KEY), pin, tr("Does the device show the same number?"), tr("Connect"), Kind::Primary, set(Do::Same(true)));
            l.button(gl(g::CLOSE), tr("They are different"), "", tr("Cancel"), Kind::Normal, set(Do::Same(false)));
        } else {
            l.row(gl(g::KEY), pin, tr("Type this on the device"), 0.0);
        }
        return;
    }
    let Some(v) = &d.nearby else {
        return l.button(gl(g::ADD), tr("Add a device"), tr("Switch it on and make it visible first"), tr("Search"), Kind::Primary, set(Do::Nearby(true)));
    };
    if d.seeking {
        l.button(gl(g::SEARCH), tr("Looking for devices…"), "", tr("Stop"), Kind::Normal, set(Do::Nearby(false)));
    } else {
        l.button(gl(g::SEARCH), if v.is_empty() { tr("No devices found") } else { tr("Add a device") }, "", tr("Search"), Kind::Normal, set(Do::Nearby(true)));
    }
    for (id, name) in v {
        if d.joining.as_ref() == Some(id) {
            l.row(gl(g::BLUETOOTH), name, tr("Connecting…"), 0.0);
        } else {
            l.button(gl(g::BLUETOOTH), name, "", tr("Connect"), Kind::Normal, set(Do::Join(id.clone(), name.clone())));
        }
    }
}

pub(super) fn pointer(l: &mut List) {
    let f = &l.ui.st.desk.facts;
    l.switch(super::glyph::POINTER, tr("Pointer precision"), tr("Slow movements are more exact"), f.precise, set(Do::Precise(!f.precise)));
    if let Some(v) = f.dials.get(&Dial::Trail).copied() {
        l.pick(
            super::glyph::POINTER,
            tr("Pointer trails"),
            &[(tr("Off"), v == 0, 0), (tr("Short"), (1..5).contains(&v), 3), (tr("Long"), v > 4, TRAILS)].map(|(s, on, n)| (s.to_string(), on, set(Do::Dial(Dial::Trail, n)))),
        );
    }
    l.dial(g::KEYBOARD, Dial::Vanish, tr("Hide pointer while typing"), "");
    l.dial(g::SEARCH, Dial::Sonar, tr("Show the pointer with Ctrl"), tr("Circles show where it is"));
    l.dial(g::CHECK, Dial::Snap, tr("Snap to the default button"), tr("When a window asks something"));
}
/// How fast a double click has to be: 0 for the slowest.
pub(super) fn quick(ms: u32) -> f32 {
    let (from, to) = (*DOUBLE.start(), *DOUBLE.end());
    (to - ms.clamp(from, to)) as f32 / (to - from) as f32
}
pub(super) fn clicks(l: &mut List) {
    l.dial(g::SCREEN, Dial::Hover, tr("Scroll inactive windows"), tr("The one under the pointer, without a click"));
    l.section(tr("Clicking"));
    if let Some(ms) = l.ui.st.desk.facts.dials.get(&Dial::Double).copied() {
        l.slider_of(super::glyph::MOUSE, tr("Double-click speed"), quick(ms), &format!("{ms} ms"), Slide::Double);
    }
    l.dial(g::LOCK, Dial::ClickLock, tr("ClickLock"), tr("Drag without holding the button: hold it briefly first"));
}

pub(super) fn graphics(l: &mut List) {
    let st = l.ui.st;
    l.dial(super::glyph::TITLE_BAR, Dial::Windowed, tr("Optimizations for windowed games"), tr("Less delay in games that do not fill the screen"));
    l.dial(g::REFRESH, Dial::Variable, tr("Variable refresh rate"), tr("For games that cannot do it themselves, if the screen can"));
    l.dial(g::CPU, Dial::Scheduler, tr("Hardware-accelerated GPU scheduling"), tr("Takes effect after a restart"));
    l.section(tr("Graphics card for each app"));
    for (app, v) in &st.desk.facts.cards {
        let (name, icon) = match st.app(app) {
            Some(a) => (a.name.clone(), IconRef::App(a.id.clone())),
            None => (st.names.get(app).cloned().unwrap_or_else(|| smooth_platform::util::file_stem(app)), IconRef::App(app.clone())),
        };
        let now = [tr("Let Windows decide"), tr("Power saving"), tr("High performance")];
        let key = format!("card:{app}");
        if l.fold_of(&key, icon, &name, "", now[(*v).min(2) as usize], true) {
            let mut all: Vec<Pick> = now.iter().enumerate().map(|(n, s)| (s.to_string(), *v == n as u32, set(Do::Card(app.clone(), Some(n as u32))))).collect();
            all.push((tr("Remove").into(), false, set(Do::Card(app.clone(), None))));
            l.chips(&name, &all);
        }
    }
    l.button(gl(g::ADD), tr("Add an app"), tr("Takes effect when the app starts again"), tr("Browse…"), Kind::Normal, set(Do::AddCard));
}

pub(super) fn recover(l: &mut List) {
    let sure = l.ui.st.desk.sure.as_deref() == Some("repair");
    l.button(gl(g::REFRESH), tr("Reset this PC"), tr("Installs Windows again. You choose whether your files stay"), tr("Open"), Kind::Normal, set(Do::Renew));
    l.button(
        gl(g::RESTART),
        tr("Advanced startup"),
        tr("Restarts to repair Windows or to start from a USB drive"),
        if sure { tr("Restart now?") } else { tr("Restart") },
        if sure { Kind::Primary } else { Kind::Normal },
        set(Do::Repair),
    );
}
pub(super) fn options(l: &mut List) {
    l.dial(g::APPS, Dial::Others, tr("Receive updates for other Microsoft products"), tr("Updates for Office and more come along"));
    l.dial(g::BOLT, Dial::Hurry, tr("Get me up to date"), tr("Restart as soon as possible, with a warning before"));
    l.dial(g::DOWNLOAD, Dial::Metered, tr("Download updates over metered connections"), tr("That can cost money"));
    l.dial(g::BELL, Dial::Remind, tr("Tell me when a restart is needed"), "");
}

/// Everything a fold can turn into, one below the other.
fn long(l: &mut List, key: &str, gl: char, title: &str, now: &str, all: &[(String, String)], act: impl Fn(&str) -> Do) {
    let shown = all.iter().find(|n| n.0 == now).map_or(now, |n| n.1.as_str());
    if l.fold(key, gl, title, shown, "", all.len() > 1) {
        for (id, name) in all {
            l.one_of(gl, name, "", id == now, set(act(id)));
        }
    }
}
pub(super) fn lock(l: &mut List) {
    let st = l.ui.st;
    let f = &st.desk.facts;
    l.button(gl(g::PICTURE), tr("Picture on the lock screen"), "", tr("Browse…"), Kind::Normal, set(Do::LockPaper));
    l.knob(g::INFO, Knob::Facts, tr("Fun facts and tips on the lock screen"), "");
    l.section(tr("Screen saver"));
    let now = f.saver.clone().unwrap_or_default();
    let mut all: Vec<Pick> = vec![(tr("None").into(), f.saver.is_none(), set(Do::Saver(None)))];
    let same = |p: &str| smooth_platform::util::file_stem(p).eq_ignore_ascii_case(&smooth_platform::util::file_stem(&now));
    all.extend(st.desk.savers.iter().map(|(p, name)| (name.clone(), same(p), set(Do::Saver(Some(p.clone()))))));
    let shown = all.iter().find(|p| p.1).map_or_else(|| smooth_platform::util::file_stem(&now), |p| p.0.clone());
    l.choose("saver", g::SCREEN, tr("Screen saver"), "", &shown, &all);
    if f.saver.is_some() {
        if let Some(s) = f.dials.get(&Dial::Saver).copied() {
            let mut v = vec![1, 3, 5, 10, 15, 30, 60];
            let m = s.div_ceil(60).max(1);
            if !v.contains(&m) {
                v.push(m);
                v.sort_unstable();
            }
            let name = |m: u32| format!("{m} {}", tr("min"));
            let v: Vec<Pick> = v.into_iter().map(|n| (name(n), n == m, set(Do::Dial(Dial::Saver, n * 60)))).collect();
            l.choose("saver-wait", g::CLOCK, tr("Wait"), "", &name(m), &v);
        }
        l.dial(g::LOCK, Dial::SaverLock, tr("On resume, display logon screen"), "");
        l.button(gl(g::PLAY), tr("Preview"), tr("Ends when you move the mouse"), tr("Show"), Kind::Normal, set(Do::ShowSaver(now)));
    }
    l.leads(g::POWER, tr("Screen off after"), "", set(Do::Go(Topic::Power)));
}
pub(super) fn cameras(l: &mut List) {
    let v = &l.ui.st.desk.cameras;
    if v.is_empty() {
        l.note(tr("No cameras found"));
    }
    for c in v {
        l.switch(g::CAMERA, &c.name, "", c.on, set(Do::Admin(Task::Camera(c.id.clone(), !c.on))));
    }
    l.leads(g::SHIELD, tr("What apps may use"), tr("Camera"), set(Do::Go(Topic::Privacy)));
}
pub(super) fn region(l: &mut List) {
    let st = l.ui.st;
    let r = &st.desk.facts.region;
    let name = |v: &[(String, String)], id: &str| v.iter().find(|n| n.0 == id).map_or_else(|| id.to_string(), |n| n.1.clone());
    l.section(tr("Language"));
    let local = |x: Local| set(Do::Local(x));
    let v: Vec<Pick> = r.displays.iter().map(|(t, n)| (n.clone(), *t == r.display, local(Local::Display(t.clone())))).collect();
    let sub = if v.len() > 1 { tr("Takes effect after you sign in again") } else { "" };
    l.choose("display-language", g::GLOBE, tr("Windows display language"), sub, &name(&r.displays, &r.display), &v);
    l.section(tr("Preferred languages"));
    for (n, (tag, name)) in r.languages.iter().enumerate() {
        let key = format!("language:{tag}");
        if n == 0 && r.languages.len() == 1 {
            l.row(gl(g::TEXT), name, tr("Apps use this one if they can"), 0.0);
        } else if l.fold(&key, g::TEXT, name, if n == 0 { tr("Apps use this one if they can") } else { "" }, "", true) {
            let mut v: Vec<Pick> = vec![];
            if n > 0 {
                v.push((tr("Move to the top").into(), false, local(Local::Prefer(tag.clone()))));
            }
            v.push((tr("Remove").into(), false, local(Local::Forget(tag.clone()))));
            l.chips(name, &v);
        }
    }
    l.button(gl(g::ADD), tr("Add a language"), "", tr("Add"), Kind::Normal, super::prefs::page("ms-settings:regionlanguage-adddisplaylanguage"));
    l.section(tr("Region"));
    long(l, "country", g::PLACE, tr("Country or region"), &r.country, &st.desk.countries, |c| Do::Local(Local::Country(c.into())));
    long(l, "format", g::GLOBE, tr("Regional format"), &r.format, &st.desk.formats, |c| Do::Local(Local::Format(c.into())));
    let days: Vec<Pick> = (0..7).map(|d| (smooth_core::i18n::weekday(d).to_string(), d == r.first_day, local(Local::FirstDay(d)))).collect();
    l.choose("first-day", g::CALENDAR, tr("First day of the week"), "", smooth_core::i18n::weekday(r.first_day), &days);
    let v: Vec<Pick> = r.dates.iter().map(|(p, s)| (s.clone(), *p == r.date, local(Local::Date(p.clone())))).collect();
    l.choose("short-date", g::CALENDAR, tr("Short date"), "", &name(&r.dates, &r.date), &v);
    let v: Vec<Pick> = r.times.iter().map(|(p, s)| (s.clone(), *p == r.time, local(Local::Time(p.clone())))).collect();
    l.choose("short-time", g::CLOCK, tr("Short time"), "", &name(&r.times, &r.time), &v);
}

/// Keyboard, touchpad and printers.
pub(super) fn gear(l: &mut List) {
    use smooth_platform::prefs::{Keyboard, REPEATS};
    let st = l.ui.st;
    let f = &st.desk.facts;
    if f.touchpad {
        l.section(tr("Touchpad"));
        l.knob(super::glyph::MOUSE, Knob::TouchTap, tr("Tap to click"), "");
        l.knob(super::glyph::SWAP, Knob::TouchScroll, tr("Scroll with two fingers"), "");
        l.knob(g::SEARCH, Knob::TouchZoom, tr("Pinch to zoom"), "");
    }
    l.section(tr("Keyboard"));
    let k = f.keyboard;
    l.pick(
        g::TIMER,
        tr("Delay before a key repeats"),
        &[250, 500, 750, 1000].iter().enumerate().map(|(n, ms)| (format!("{ms} ms"), k.delay == n as u32, set(Do::Keyboard(Keyboard { delay: n as u32, ..k })))).collect::<Vec<_>>(),
    );
    l.slider(g::KEYBOARD, tr("Repeat speed"), k.speed as f32 / REPEATS as f32, Slide::Repeat);
    l.section(tr("Printers and scanners"));
    for p in &st.desk.printers {
        let (sub, label, act) = if p.usual { (tr("Default printer"), tr("Queue"), Do::Queue(p.name.clone())) } else { ("", tr("Make default"), Do::Printer(p.name.clone())) };
        l.button(gl(super::glyph::PRINT), &p.name, sub, label, Kind::Normal, set(act));
    }
    l.button(gl(g::ADD), tr("Add a printer"), "", tr("Add"), Kind::Normal, set(Do::AddPrinter));
}

pub(super) fn network(l: &mut List) {
    let st = l.ui.st;
    let n = &st.net;
    if !n.vpns.is_empty() {
        l.section(tr("VPN"));
        for v in &n.vpns {
            match &n.dialing {
                Some((name, true)) if *name == v.name => drop(l.row(gl(g::VPN), name, tr("Connecting…"), 0.0)),
                _ if v.connected => l.button(gl(g::VPN), &v.name, tr("Connected"), tr("Disconnect"), Kind::Normal, Act::Vpn(v.name.clone(), false)),
                _ => l.button(gl(g::VPN), &v.name, tr("Not connected"), tr("Connect"), Kind::Normal, Act::Vpn(v.name.clone(), true)),
            }
        }
    }
    l.section(tr("Connection"));
    if n.wifi.is_some() || n.bluetooth.is_some() {
        let on = n.wifi != Some(true) && n.bluetooth != Some(true);
        l.switch(g::OFFLINE, tr("Airplane mode"), tr("Wi-Fi and Bluetooth off"), on, set(Do::Flight(!on)));
    }
    if let Some((on, name, word)) = &st.desk.hotspot {
        l.switch(g::WIFI[4], tr("Mobile hotspot"), "", *on, set(Do::Hotspot(!on)));
        if *on {
            l.tall(g::KEY, name, &format!("{}: {word}", tr("Password")));
        }
    }
    let f = &st.desk.facts;
    if !f.proxy.is_empty() {
        l.knob(g::LINK, Knob::Proxy, tr("Proxy"), "");
    }
    typed(l, g::LINK, tr("Proxy address"), if f.proxy.is_empty() { tr("None") } else { &f.proxy }, Field::Proxy);
}
/// Something with a text of its own, which can be changed.
pub(super) fn typed(l: &mut List, icon: char, name: &str, now: &str, field: Field) {
    if l.ui.st.field != Some(field) {
        return l.button(gl(icon), name, now, if field == Field::Chimes { tr("Save") } else { tr("Change") }, Kind::Normal, set(Do::Write(field)));
    }
    let bw = l.ui.p.measure(tr("Save"), 13.0, 600).ceil() + 30.0;
    let fw = l.w * 0.4;
    if let Some(r) = l.row(gl(icon), name, "", bw + fw + 8.0) {
        l.ui.button(rect(r.right() - bw, r.cy() - 16.0, bw, 32.0), None, tr("Save"), Kind::Primary, Act::Submit(field)).detail = name.into();
        l.ui.field(rect(r.right() - bw - 8.0 - fw, r.cy() - 16.0, fw, 32.0), field, name, None, 13.0);
    }
}

pub(super) fn mono(l: &mut List) {
    l.knob(g::HEADPHONES, Knob::Mono, tr("Mono sound"), tr("Takes effect after a restart"));
}
pub(super) fn seeing(l: &mut List) {
    let f = &l.ui.st.desk.facts;
    let themes = &l.ui.st.desk.colours.contrasts;
    if themes.is_empty() {
        l.switch(g::SUN, tr("High contrast"), "", f.contrast, set(Do::Contrast(!f.contrast)));
    } else {
        let now = themes.iter().position(|t| t.on).filter(|_| f.contrast);
        let mut v: Vec<Pick> = vec![(tr("None").into(), !f.contrast, set(Do::Contrasts(None)))];
        v.extend(themes.iter().enumerate().map(|(n, t)| (t.name.clone(), now == Some(n), set(Do::Contrasts(Some(n))))));
        let shown = now.map_or(if f.contrast { tr("On") } else { tr("None") }, |n| themes[n].name.as_str());
        l.choose("contrast", g::SUN, tr("Contrast themes"), "", shown, &v);
    }
    let mut v = vec![1, 2, 3, 5, 8];
    if !v.contains(&f.pointer) {
        v.push(f.pointer);
        v.sort_unstable();
    }
    l.pick(super::glyph::POINTER, tr("Pointer size"), &v.iter().map(|n| (n.to_string(), *n == f.pointer, set(Do::Pointer(*n)))).collect::<Vec<_>>());
}

/// Made-up facts for pictures of it.
pub(super) fn demo(st: &mut State) {
    use smooth_platform::{audio, clock, knobs, prefs as p, printers, space, updates};
    let f = &mut st.desk.facts;
    f.knobs = [Knob::Launches, Knob::SiteLanguages, Knob::GameMode, Knob::StorageSense, Knob::CleanTemp, Knob::Spelling, Knob::Autocorrect].into();
    f.night = Some((true, Night { when: When::Hours, ..Default::default() }));
    (f.sense, f.precise, f.pointer, f.touchpad) = ((30, 30), true, 1, true);
    f.keyboard = p::Keyboard { delay: 1, speed: 31 };
    f.clock = clock::Clock { auto: true, auto_zone: false, zone: "W. Europe Standard Time".into() };
    f.rights = Right::ALL.map(|r| (r, knobs::Consent { on: r != Right::Place, locked: false, apps: vec![(DESKTOP.into(), true), ("Notes_x".into(), false)] })).into();
    f.dials = Dial::ALL.map(|d| (d, matches!(d, Dial::Hover | Dial::Vanish | Dial::Windowed | Dial::Remind) as u32)).into();
    f.dials.insert(Dial::Double, 500);
    f.saver = Some("Bubbles.scr".into());
    f.dials.insert(Dial::Saver, 600);
    let two = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    f.region = Region {
        languages: two(&[("en-US", "English (United States)"), ("pl-PL", "Polish (Poland)")]),
        display: "en-US".into(),
        displays: two(&[("en-US", "English (United States)"), ("pl-PL", "Polish (Poland)")]),
        country: "PL".into(),
        format: "en-US".into(),
        first_day: 0,
        date: "M/d/yyyy".into(),
        dates: two(&[("M/d/yyyy", "4/5/2026"), ("yyyy-MM-dd", "2026-04-05"), ("dd-MMM-yy", "05-Apr-26")]),
        time: "h:mm tt".into(),
        times: two(&[("h:mm tt", "3:07 PM"), ("HH:mm", "15:07")]),
    };
    f.cards = vec![(super::system32("notepad.exe"), 0), (super::system32("mspaint.exe"), 2)];
    let now = crate::views::bar::utc(st);
    let d = &mut st.desk;
    let talker = |id: &str, name: &str, leave| smooth_platform::notify::Talker { aumid: id.into(), name: name.into(), leave };
    d.talkers = vec![talker("MSEdge", "Microsoft Edge", [true; 5]), talker("Notes_x", "Notes", [true, true, true, true, false]), talker("Mail_x", "Mail", [false; 5])];
    d.open.insert("talker MSEdge".into());
    d.savers = two(&[("Bubbles.scr", "Bubbles"), ("Mystify.scr", "Mystify"), ("Ribbons.scr", "Ribbons")]);
    d.countries = two(&[("DE", "Germany"), ("PL", "Poland")]);
    d.formats = two(&[("en-US", "English (United States)"), ("pl-PL", "Polish (Poland)")]);
    d.cameras = vec![Camera { id: "a".into(), name: "Integrated Webcam".into(), on: true }, Camera { id: "b".into(), name: "USB3 Video".into(), on: false }];
    d.open.extend(["saver", "language:pl-PL", "short-date"].map(String::from));
    d.open.insert(format!("right:{}", right(Right::Camera).1));
    d.open.insert(format!("card:{}", super::system32("mspaint.exe")));
    d.zones = vec![("W. Europe Standard Time".into(), "(UTC+01:00) Amsterdam, Berlin, Bern, Rome, Stockholm, Vienna".into())];
    d.space = Some(space::Space {
        folders: vec![(Folder::Videos, "v".into(), 84 << 30), (Folder::Downloads, "d".into(), 21 << 30), (Folder::Pictures, "p".into(), 9 << 30), (Folder::Documents, "o".into(), 2 << 30)],
        temp: 1_400_000_000,
        bin: 0,
    });
    d.updates = Some(updates::Updates {
        waiting: vec!["2026-12 Cumulative Update for Windows 11 Version 25H2 for x64-based Systems (KB5072033) (26200.7462)".into()],
        done: vec![
            (now - 90_000, "Security Intelligence Update for Microsoft Defender Antivirus - KB2267602".into(), true),
            (now - 900_000, "Windows Malicious Software Removal Tool x64".into(), false),
        ],
        looked: Some(now - 7200),
        restart: false,
        paused: None,
    });
    d.printers = vec![printers::Printer { name: "Microsoft Print to PDF".into(), usual: true, jobs: 0 }, printers::Printer { name: "Office".into(), usual: false, jobs: 0 }];
    d.hotspot = Some((true, "LAKE 4821".into(), "h7k2m9qa".into()));
    let mic = |n: &str| audio::Device { id: n.into(), name: n.into(), headphones: false };
    d.mics = audio::Mics { all: vec![mic("Microphone (USB)"), mic("Webcam")], device: "Microphone (USB)".into(), volume: 0.8, muted: false };
}
