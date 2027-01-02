//! The settings of Windows and our own, in the places Windows has them. What a program can change properly is here; the rest
//! is one press away in Windows' own.
use super::*;
use crate::views::settings::{chips, fill};
use smooth_core::color::Color;
use smooth_core::config::Glass;
use smooth_core::i18n::percent;
use smooth_core::removal::Remove;
use smooth_platform::prefs::{Aid, Waits, SPEEDS};

const SIDE: f32 = 153.0;
/// The most a line of the list at the side takes; it is less in a low window.
const NAV: f32 = 40.0;
/// Room for the highlight around what stands in the scrolled part.
pub(super) const AIR: f32 = 12.0;
const BUTTON: f32 = 32.0;
/// Inside a card, and how round it is.
const PAD: f32 = 16.0;
pub(super) const ROUND: f32 = 14.0;
/// The card of a row from what is in it.
pub(super) fn card(r: Rect) -> Rect {
    r.inset(-PAD, 0.0)
}

pub(super) fn topic(t: Topic) -> (char, &'static str) {
    match t {
        Topic::System => (super::glyph::LAPTOP, tr("System")),
        Topic::Bluetooth => (g::BLUETOOTH, tr("Bluetooth & devices")),
        Topic::Internet => (g::GLOBE, tr("Network & internet")),
        Topic::Personal => (g::BRUSH, tr("Personalization")),
        Topic::Apps => (g::APPS, tr("Apps")),
        Topic::Account => (g::PERSON, tr("Accounts")),
        Topic::Time => (g::CLOCK, tr("Time & language")),
        Topic::Gaming => (super::glyph::GAME, tr("Gaming")),
        Topic::Access => (g::ACCESS, tr("Accessibility")),
        Topic::Privacy => (g::SHIELD, tr("Privacy & security")),
        Topic::Updates => (g::RESTART, tr("Windows Update")),
        Topic::Own => (g::ISLANDS, smooth_core::APP),

        Topic::Display => (g::SCREEN, tr("Display")),
        Topic::Sound => (g::VOLUME[3], tr("Sound")),
        Topic::Alerts => (g::BELL, tr("Notifications")),
        Topic::Power => (g::POWER, tr("Power")),
        Topic::Storage => (g::DISK, tr("Storage")),
        Topic::Tasking => (g::TASK_VIEW, tr("Multitasking")),
        Topic::Clips => (g::PASTE, tr("Clipboard")),
        Topic::Recover => (g::REFRESH, tr("Recovery")),
        Topic::About => (g::INFO, tr("About")),
        Topic::Graphics => (g::CPU, tr("Graphics")),
        Topic::Mouse => (super::glyph::MOUSE, tr("Mouse")),
        Topic::Cameras => (g::CAMERA, tr("Cameras")),
        Topic::Region => (g::GLOBE, tr("Language and region")),
        Topic::Options => (g::SETTINGS, tr("Advanced options")),

        Topic::Paper => (g::PICTURE, tr("Background")),
        Topic::Colors => ('\u{E790}', tr("Colors")),
        Topic::Themes => (g::BRUSH, tr("Themes")),
        Topic::Lock => (g::LOCK, tr("Lock screen")),
        Topic::Start => (g::APPS, tr("Start")),
        Topic::Bar | Topic::Islands | Topic::Icons => (g::BAR, tr("Taskbar")),
        Topic::Fonts => (g::TEXT, tr("Fonts")),
        Topic::Glass => (g::STASH, tr("Glass")),
        Topic::Motion => (g::BOLT, tr("Animations")),
        Topic::Home => (g::HOME, tr("Home panel")),
        Topic::Quick => (g::SLIDERS, tr("Quick settings")),

        Topic::General => (g::SETTINGS, tr("General")),
        Topic::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Topic::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Topic::Sports => (g::STAR, tr("Sports")),
        Topic::Discord => (g::HEADPHONES, "Discord"),
        Topic::Ai => (g::BOLT, tr("AI limits")),
        Topic::Version => (g::INFO, tr("About")),
    }
}
/// The pages that only Windows has.
fn more(t: Topic) -> Vec<(char, &'static str, &'static str)> {
    match t {
        Topic::System => vec![(super::glyph::HELP, tr("Troubleshooting"), "ms-settings:troubleshoot")],
        Topic::Lock => vec![(g::LOCK, tr("Lock screen"), "ms-settings:lockscreen")],
        Topic::Fonts => vec![(g::TEXT, tr("Fonts"), "run:control.exe fonts")],
        Topic::Themes => vec![(super::glyph::POINTER, tr("Mouse pointer"), "run:control.exe main.cpl,,1"), (g::SPEAKER, tr("System sounds"), "own:sound")],
        Topic::Recover => vec![(super::glyph::HELP, tr("Troubleshooting"), "ms-settings:troubleshoot"), (g::REFRESH, tr("Recovery"), "ms-settings:recovery")],
        Topic::Graphics => vec![(g::CPU, tr("Graphics"), "ms-settings:display-advancedgraphics")],
        Topic::Mouse => vec![(super::glyph::MOUSE, tr("Mouse"), "run:control.exe main.cpl"), (super::glyph::POINTER, tr("Mouse pointer"), "run:control.exe main.cpl,,1")],
        Topic::Options => vec![(g::SETTINGS, tr("Advanced options"), "ms-settings:windowsupdate-options")],
        Topic::Alerts => vec![(g::BELL, tr("Notifications"), "ms-settings:notifications")],
        Topic::Tasking => vec![(g::TASK_VIEW, tr("Multitasking"), "ms-settings:multitasking")],
        Topic::Clips => vec![(g::PASTE, tr("Clipboard"), "ms-settings:clipboard")],
        Topic::Updates => vec![(g::SHIELD, tr("Windows Security"), "windowsdefender:")],
        Topic::Storage => vec![(g::DELETE, tr("Disk Cleanup"), "run:cleanmgr.exe"), (g::SPEED, tr("Optimize drives"), "run:dfrgui.exe")],
        Topic::Cameras => vec![(g::CAMERA, tr("Cameras"), "ms-settings:camera")],
        Topic::Region => vec![(g::GLOBE, tr("Language and region"), "ms-settings:regionlanguage")],
        Topic::Internet => vec![(g::SHIELD, tr("VPN"), "ms-settings:network-vpn"), (g::ETHERNET, tr("Network adapters"), "run:control.exe ncpa.cpl")],
        Topic::Sound => vec![(super::glyph::HELP, tr("Troubleshooting"), "ms-settings:troubleshoot"), (g::SPEAKER, tr("Sound devices"), "run:control.exe mmsys.cpl")],
        Topic::Apps => vec![(g::CHECK, tr("Default apps"), "ms-settings:defaultapps"), (g::ADD, tr("Optional features"), "run:optionalfeatures.exe")],
        Topic::Account => vec![
            (g::PERSON, tr("Accounts"), "ms-settings:yourinfo"),
            (g::KEY, tr("Ways to sign in"), "ms-settings:signinoptions"),
            (g::LINK, tr("Email and accounts"), "ms-settings:emailandaccounts"),
            (g::HOME, tr("Other users"), "ms-settings:otherusers"),
            (g::STASH, tr("Backup"), "ms-settings:backup"),
        ],
        Topic::Privacy => vec![(g::SHIELD, tr("Windows Security"), "windowsdefender:"), (g::LOCK, tr("All permissions"), "ms-settings:privacy")],
        Topic::Time => vec![(g::TEXT, tr("Formats"), "run:control.exe intl.cpl"), (g::CLOCK, tr("Set the time manually"), "run:control.exe timedate.cpl")],
        Topic::Gaming => vec![(g::CPU, tr("Graphics"), "own:graphics")],
        Topic::Access => vec![
            (g::TEXT, tr("Text size"), "ms-settings:easeofaccess-display"),
            (g::BRUSH, tr("Color filters"), "ms-settings:easeofaccess-colorfilter"),
            (g::SUN, tr("Contrast themes"), "ms-settings:easeofaccess-highcontrast"),
            (g::FILE, tr("Captions"), "ms-settings:easeofaccess-closedcaptioning"),
        ],
        _ => vec![],
    }
}
/// Where such a page is: in Windows' settings, or one of its older windows.
pub(super) fn page(to: &'static str) -> Act {
    if let Some(t) = to.strip_prefix("own:").and_then(Topic::from_word) {
        return Act::Desk(Do::Go(t));
    }
    to.strip_prefix("run:").map_or_else(|| Act::Url(to.into()), |p| Act::Desk(Do::Panel(p)))
}
/// What is on our own pages, for the search.
fn here(t: Topic) -> Vec<&'static str> {
    match t {
        Topic::Paper => vec![tr("Wallpaper")],
        Topic::Lock => vec![tr("Picture on the lock screen"), tr("Screen saver"), tr("Fun facts and tips on the lock screen")],
        Topic::Cameras => vec![tr("Cameras")],
        Topic::Region => {
            vec![tr("Windows display language"), tr("Preferred languages"), tr("Country or region"), tr("Regional format"), tr("First day of the week"), tr("Short date"), tr("Short time")]
        }
        Topic::Colors => vec![tr("Light"), tr("Dark"), tr("Accent"), tr("Follow the sun"), tr("Your own color"), tr("Transparent windows"), tr("Start and taskbar")],
        Topic::Motion => vec![tr("Animations")],
        Topic::Display => vec![tr("Brightness"), tr("Night light"), tr("Resolution"), tr("Refresh rate"), tr("Scale"), tr("Orientation"), tr("Main screen"), tr("Several screens"), "HDR"],
        Topic::Power => vec![tr("Screen off after"), tr("Sleep after"), tr("Mode"), tr("Power and sleep")],
        Topic::About => vec![tr("Name of this PC"), tr("Processor"), tr("Memory"), tr("About this PC")],
        Topic::Updates => vec![tr("Pause updates"), tr("Recently installed"), tr("Get the latest updates as soon as they are available")],
        Topic::Options => vec![tr("Receive updates for other Microsoft products"), tr("Download updates over metered connections"), tr("Get me up to date"), tr("Tell me when a restart is needed")],
        Topic::Recover => vec![tr("Reset this PC"), tr("Advanced startup")],
        Topic::Graphics => vec![tr("Graphics card for each app"), tr("Optimizations for windowed games"), tr("Variable refresh rate"), tr("Hardware-accelerated GPU scheduling")],
        Topic::Mouse => vec![
            tr("Mouse speed"),
            tr("Swap the mouse buttons"),
            tr("Pointer precision"),
            tr("Lines per notch of the wheel"),
            tr("Scroll inactive windows"),
            tr("Double-click speed"),
            tr("Pointer trails"),
            tr("Hide pointer while typing"),
            tr("Show the pointer with Ctrl"),
            tr("Snap to the default button"),
            tr("ClickLock"),
        ],
        Topic::Storage => vec![tr("Disks"), tr("Storage Sense"), tr("Recycle Bin"), tr("Temporary files older than a week")],
        Topic::Bluetooth => vec!["Bluetooth", tr("Add a device"), tr("Touchpad"), tr("Keyboard"), tr("Delay before a key repeats"), tr("Printers and scanners")],
        Topic::Internet => vec![tr("Wi-Fi"), tr("VPN"), tr("Airplane mode"), tr("Mobile hotspot"), tr("Proxy")],
        Topic::Sound => vec![
            tr("Volume"),
            tr("Output"),
            tr("Input"),
            tr("Microphone"),
            tr("Volume mixer"),
            tr("Other sounds during a call"),
            tr("Mono sound"),
            tr("Quality"),
            tr("Balance"),
            tr("Spatial sound"),
            tr("Audio enhancements"),
            tr("Listen to this device"),
            tr("Speaker setup"),
            tr("Sound scheme"),
            tr("Play the startup sound"),
        ],
        Topic::Apps => vec![tr("Installed apps"), tr("Startup apps"), tr("Uninstall"), tr("Start with Windows")],
        Topic::Account => vec![tr("Lock"), tr("Sign out")],
        Topic::Privacy => vec![tr("Location"), tr("Camera"), tr("Personalized ads in apps"), tr("What apps may use")],
        Topic::Time => vec![tr("Date and time"), tr("Time zone"), tr("Typing"), tr("Mark misspelled words"), tr("Correct misspelled words")],
        Topic::Gaming => vec![tr("Game Mode"), tr("Record recent gameplay")],
        Topic::Access => vec![
            tr("Sticky keys"),
            tr("Toggle keys"),
            tr("Filter keys"),
            tr("High contrast"),
            tr("Pointer size"),
            tr("Magnifier"),
            tr("Narrator"),
            tr("On-screen keyboard"),
            tr("Live captions"),
            tr("Voice access"),
        ],
        // Of the rest every row is found by itself.
        _ => vec![],
    }
}
/// A few words about a page, for those who choose among several.
fn about(t: Topic) -> String {
    let v = match t {
        Topic::Alerts => vec![tr("Do not disturb"), tr("Where they pop up"), tr("For how long")],
        Topic::Tasking => vec!["Alt+Tab"],
        Topic::Clips => vec![tr("Remember what I copy")],
        Topic::Themes => vec![tr("Wallpaper"), tr("Colors"), tr("System sounds")],
        Topic::Options => vec![tr("Download updates over metered connections"), tr("Get me up to date")],
        Topic::Cameras => vec![],
        Topic::Graphics => vec![tr("Graphics card for each app"), tr("Variable refresh rate")],
        Topic::Start => vec![tr("Start button"), tr("Show pinned apps"), tr("Search")],
        Topic::Bar => vec![tr("Place on the screen"), tr("Islands"), tr("Apps")],
        Topic::Fonts => vec![tr("Typeface")],
        Topic::Glass => vec![tr("Tint"), tr("Shadows"), tr("Round corners")],
        Topic::Motion => vec![tr("Character"), tr("Speed")],
        Topic::Home => vec![tr("Music"), tr("Timer and focus"), tr("To do")],
        Topic::Quick => vec![tr("Wide tiles"), tr("Small tiles"), tr("Sliders")],
        Topic::General => vec![tr("Size"), tr("Start with Windows"), tr("Replace the taskbar")],
        Topic::Keys => vec![tr("Windows key"), tr("Volume keys"), tr("All shortcuts")],
        Topic::Feeds => vec![tr("Weather"), tr("Calendars"), "GitHub"],
        Topic::Sports => vec![tr("Teams")],
        Topic::Discord => vec![tr("Show my voice channel")],
        Topic::Ai => vec!["Claude", "Codex", "GitHub Copilot"],
        Topic::Version => vec![tr("Version"), tr("Look for new versions")],
        t => here(t).into_iter().take(3).collect(),
    };
    v.join(smooth_core::i18n::comma())
}

/// Only our own pages are here: the settings of Windows are kept, or one has gone to ours.
pub(super) fn alone(st: &State) -> bool {
    !st.cfg.general.replace_settings || st.desk.own.is_some()
}
/// Those of Windows are only a step away.
pub(super) fn returns(st: &State) -> bool {
    st.cfg.general.replace_settings && st.desk.own.is_some()
}
/// What leads to those of Windows, at the end of the list.
fn way_out(st: &State) -> (char, &'static str, Act) {
    if returns(st) {
        (g::BACK, tr("Return to Windows settings"), Act::Desk(Do::Return))
    } else {
        (g::WINDOW, tr("Windows settings"), Act::Url("ms-settings:".into()))
    }
}
/// How wide the list at the side is: every name in it is there whole, in every language.
fn side(ui: &Ui) -> f32 {
    let names = Topic::list(alone(ui.st)).iter().map(|x| ui.p.measure(topic(*x).1, 13.0, 600));
    let most = names.fold(ui.p.measure(way_out(ui.st).1, 12.5, 400), f32::max);
    (most.ceil() + 50.0).max(SIDE)
}
/// What is typed into the search, in small letters.
fn looked(st: &State) -> Option<String> {
    let t = st.draft(Field::Find).trim();
    (!t.is_empty()).then(|| flat(t))
}

/// Whose settings they are.
fn owner(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let p = rect(r.x + 4.0, r.cy() - 21.0, 42.0, 42.0);
    face(ui, p);
    let x = p.right() + 12.0;
    ui.text(&st.user, rect(x, r.cy() - 19.0, r.right() - x, 20.0), 14.0, 600, c.text);
    ui.text(&st.desk.facts.about.name, rect(x, r.cy() + 1.0, r.right() - x, 18.0), 12.0, 400, c.dim);
    ui.spot(r, &st.user, 12.0, Act::Desk(Do::Go(Topic::Account))).detail = tr("Accounts").into();
}
fn face(ui: &mut Ui, p: Rect) {
    let c = ui.c;
    match ui.st.desk.facts.face.as_ref().and_then(|p| ui.st.icon(&format!("{}{p}", crate::icons::FACE))) {
        Some(b) => ui.p.image(&b, p, p.w / 2.0, 1.0),
        None => {
            ui.p.fill(p, p.w / 2.0, c.track);
            ui.p.icon(g::PERSON, p, p.w * 0.44, c.text);
        }
    }
}

pub fn draw(ui: &mut Ui, t: Topic) {
    let c = ui.c;
    let area = ui.p.area();
    let side = side(ui);
    let mut nav = rect(MARGIN, TOP, side, area.h - TOP - MARGIN);
    let finding = looked(ui.st).is_some();
    // In a low window the list comes first.
    let alone = alone(ui.st);
    if nav.h > 560.0 && !alone {
        owner(ui, nav.cut_top(58.0));
        nav.cut_top(6.0);
    }
    ui.field(nav.cut_top(34.0), Field::Find, tr("Find a setting"), Some(g::SEARCH), 13.0);
    nav.cut_top(8.0);
    let line = ((nav.h - 9.0) / (Topic::list(alone).len() + 1) as f32).clamp(24.0, NAV);
    let at = t.head(alone);
    for x in Topic::list(alone) {
        if *x == Topic::Own {
            let r = nav.cut_top(9.0);
            ui.p.fill(rect(r.x + 10.0, r.y + 4.0, r.w - 20.0, 1.0), 0.0, c.line);
        }
        let r = nav.cut_top(line);
        let r = rect(r.x, r.y, r.w, line - 3.0);
        let on = *x == at && !finding;
        let (gl, name) = topic(*x);
        if on {
            ui.p.fill(r, 11.0, c.raised);
        }
        let i = rect(r.x + 11.0, r.y, 18.0, r.h);
        if *x == Topic::Own {
            crate::views::welcome::mark(ui, i.center(18.0, 18.0));
        } else {
            ui.p.icon(gl, i, 16.0, if on { c.accent } else { c.dim });
        }
        ui.text(name, rect(r.x + 41.0, r.y, r.w - 44.0, r.h), 13.0, 600, c.text);
        ui.spot(r, name, 11.0, Act::Desk(Do::Go(*x))).role = Role::Radio(on);
        if *x == if alone { Topic::Version } else { Topic::Own } && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 12.0, r.cy(), 3.5, c.accent);
        }
    }
    if nav.h >= line - 4.0 {
        let r = nav.cut_bottom(line - 3.0);
        let (gl, name, act) = way_out(ui.st);
        ui.p.icon(gl, rect(r.x + 11.0, r.y, 18.0, r.h), 14.0, c.dim);
        ui.text(name, rect(r.x + 41.0, r.y, r.w - 44.0, r.h), 12.5, 400, c.dim);
        ui.spot(r, name, 11.0, act);
    }
    let x = MARGIN + side + 12.0;
    let mut a = rect(x, TOP, area.w - x - 7.0, area.h - TOP - 8.0);
    let h = a.cut_top(46.0);
    head(ui, rect(h.x + AIR, h.y, h.w - 2.0 * AIR, 38.0), t, finding);
    display::trial(ui, &mut a);
    toast(ui, &mut a);
    let mut l = List { ui, w: a.w - 2.0 * AIR, y: 0.0, dry: true };
    rows(&mut l, t);
    let h = l.y;
    if h < 1.0 {
        ui.empty(a, g::SEARCH, tr("Nothing found"), "");
    } else {
        ui.out.body = Some((a, h + 16.0));
    }
}
/// Where one is, and the way back.
fn head(ui: &mut Ui, r: Rect, t: Topic, finding: bool) {
    const SIZE: f32 = 21.0;
    let c = ui.c;
    if finding {
        return ui.text(tr("Search"), r, SIZE, 600, c.text);
    }
    let mut x = r.x;
    let alone = alone(ui.st);
    let mut way: Vec<Topic> = std::iter::successors(t.over(alone), |t| t.over(alone)).collect();
    way.reverse();
    for up in way {
        let name = topic(up).1;
        let w = ui.p.measure(name, SIZE, 600).ceil();
        ui.text(name, rect(x, r.y, w + 2.0, r.h), SIZE, 600, c.dim);
        ui.spot(rect(x - 8.0, r.y, w + 16.0, r.h), name, 10.0, Act::Desk(Do::Go(up))).detail = tr("Back").into();
        ui.p.icon(g::RIGHT, rect(x + w + 10.0, r.y + 1.0, 16.0, r.h), 12.0, c.dim);
        x += w + 36.0;
    }
    ui.text(topic(t).1, rect(x, r.y, r.right() - x, r.h), SIZE, 600, c.text);
}
pub fn body(ui: &mut Ui, t: Topic) {
    let w = ui.p.area().w - 2.0 * AIR;
    rows(&mut List { ui, w, y: 0.0, dry: false }, t);
}

/// Let rows of the other kind go on at `y`. Returns where they end.
fn high(y: f32, f: impl FnOnce(Rect) -> f32, w: f32) -> f32 {
    const ROOM: f32 = 1e5;
    y + ROOM - f(rect(AIR, y, w, ROOM))
}

/// Rows from top to bottom. A dry one only measures.
pub(super) struct List<'u, 'a, 'p> {
    pub ui: &'u mut Ui<'a, 'p>,
    pub w: f32,
    pub y: f32,
    dry: bool,
}
pub(super) type Pick = (String, bool, Act);

impl List<'_, '_, '_> {
    pub fn take(&mut self, h: f32) -> Option<Rect> {
        let r = rect(AIR, self.y, self.w, h);
        self.y += h;
        (!self.dry).then_some(r)
    }
    pub fn gap(&mut self, h: f32) {
        self.y += h;
    }
    /// The line that was just drawn, for something at its end.
    pub fn over(&mut self, h: f32) -> Option<Rect> {
        (!self.dry).then(|| rect(AIR, self.y - h, self.w, h))
    }
    pub fn section(&mut self, s: &str) {
        self.y += if self.y > 0.0 { 12.0 } else { 4.0 };
        if let Some(r) = self.take(30.0) {
            self.ui.text(s, r, 13.0, 400, self.ui.c.dim);
        }
    }
    /// The whole row, once its picture and its text are there. `ctl`: how much of it the control needs.
    pub fn row(&mut self, icon: IconRef, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.take(if sub.is_empty() { 50.0 } else { 62.0 })?.inset(0.0, 3.0);
        let c = self.ui.c;
        self.ui.plate(r, ROUND, c.card);
        let r = r.inset(PAD, 0.0);
        match icon {
            IconRef::Glyph(gl) => self.ui.p.icon(gl, rect(r.x, r.y, 20.0, r.h), 17.0, c.text),
            i => self.ui.picture(&i, rect(r.x - 2.0, r.cy() - 12.0, 24.0, 24.0)),
        }
        let w = r.w - 31.0 - ctl - 12.0;
        if sub.is_empty() {
            self.ui.text(title, rect(r.x + 31.0, r.y, w, r.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(r.x + 31.0, r.cy() - 19.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(r.x + 31.0, r.cy() + 1.0, w, 18.0), 12.0, 400, c.dim);
        }
        Some(r)
    }
    pub fn switch(&mut self, gl: char, title: &str, sub: &str, on: bool, act: Act) {
        self.switch_of(IconRef::Glyph(gl), title, sub, on, act);
    }
    pub fn switch_of(&mut self, i: IconRef, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.row(i, title, sub, 44.0) {
            self.ui.toggle(card(r), PAD, ROUND, on, title, act);
        }
    }
    pub fn pick(&mut self, gl: char, title: &str, items: &[Pick]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 22.0;
        // The choices may have what the name leaves.
        let left = self.w - 2.0 * PAD - self.ui.p.measure(title, 13.5, 400) - 52.0;
        let w = (w * items.len() as f32).min(left.max(self.w * 0.5));
        let Some(r) = self.row(IconRef::Glyph(gl), title, "", w) else { return };
        let from = self.ui.out.spots.len();
        self.ui.segments(rect(r.right() - w, r.cy() - 17.0, w, 34.0), items);
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    pub fn slider(&mut self, gl: char, title: &str, v: f32, s: Slide) {
        self.slider_of(gl, title, v, &percent((v * 100.0).round() as u32), s);
    }
    /// With what it is now in words of its own.
    pub fn slider_of(&mut self, gl: char, title: &str, v: f32, now: &str, s: Slide) {
        let w = self.w * 0.42;
        if let Some(r) = self.row(IconRef::Glyph(gl), title, "", w + 50.0) {
            self.ui.slider(rect(r.right() - w, r.cy() - 13.0, w, 26.0), v, None, title, s);
            let c = self.ui.c;
            self.ui.right(now, rect(r.right() - w - 58.0, r.y, 46.0, r.h), 12.5, 400, c.dim);
        }
    }
    pub fn button(&mut self, i: IconRef, title: &str, sub: &str, label: &str, kind: Kind, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600).ceil() + 30.0;
        if let Some(r) = self.row(i, title, sub, w) {
            self.ui.button(rect(r.right() - w, r.cy() - BUTTON / 2.0, w, BUTTON), None, label, kind, act).detail = title.into();
        }
    }
    /// One of several, marked when it is the one.
    pub fn one_of(&mut self, gl: char, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.row(IconRef::Glyph(gl), title, sub, 24.0) {
            let c = self.ui.c;
            if on {
                self.ui.p.icon(g::CHECK, rect(r.right() - 24.0, r.y, 20.0, r.h), 14.0, c.accent);
            }
            self.ui.spot(card(r), title, ROUND, act).role = Role::Radio(on);
        }
    }
    /// What it is now; pressed, there is more below it. True if it is open.
    pub fn fold(&mut self, key: &str, gl: char, title: &str, sub: &str, now: &str, some: bool) -> bool {
        self.fold_of(key, IconRef::Glyph(gl), title, sub, now, some)
    }
    pub fn fold_of(&mut self, key: &str, i: IconRef, title: &str, sub: &str, now: &str, some: bool) -> bool {
        let open = self.ui.st.desk.open.contains(key);
        let w = self.ui.p.measure(now, 13.0, 400).ceil() + 26.0;
        if let Some(r) = self.row(i, title, sub, w) {
            let c = self.ui.c;
            self.ui.right(now, rect(r.right() - w, r.y, w - 24.0, r.h), 13.0, 400, c.dim);
            if some {
                self.ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - 18.0, r.y, 18.0, r.h), 11.0, c.dim);
                self.ui.spot(card(r), title, ROUND, Act::Desk(Do::Unfold(key.into()))).detail = now.into();
            }
        }
        open && some
    }
    /// What it is now; pressed, what else it could be.
    pub fn choose(&mut self, key: &str, gl: char, title: &str, sub: &str, now: &str, items: &[Pick]) {
        // With nothing to choose from it only says so.
        if self.fold(key, gl, title, sub, now, items.len() > 1) {
            self.chips(title, items);
        }
    }
    /// All of them at once, as many in a line as fit.
    pub fn chips(&mut self, title: &str, items: &[Pick]) {
        let (w, y) = (self.w, self.y);
        self.y += chips(self.ui, None, AIR, y, w, title, items);
        if !self.dry {
            chips(self.ui, Some(()), AIR, y, w, title, items);
        }
    }
    /// The way to another page.
    pub fn leads(&mut self, gl: char, title: &str, sub: &str, act: Act) {
        if let Some(r) = self.row(IconRef::Glyph(gl), title, sub, 24.0) {
            let c = self.ui.c;
            self.ui.p.icon(g::RIGHT, rect(r.right() - 18.0, r.y, 18.0, r.h), 11.0, c.dim);
            self.ui.spot(card(r), title, ROUND, act).detail = sub.into();
        }
    }
    /// What Clearpane has on that page.
    fn ours(&mut self, p: Page) {
        self.y = high(self.y, |a| fill(self.ui, a, self.dry, p), self.w);
    }
    /// The row is the button.
    pub fn whole(&mut self, gl: char, title: &str, act: Act) {
        if let Some(r) = self.row(IconRef::Glyph(gl), title, "", 0.0) {
            self.ui.spot(card(r), title, ROUND, act);
        }
    }
    pub fn note(&mut self, s: &str) {
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(self.w)).1;
        if let Some(r) = self.take(h + 12.0) {
            let c = self.ui.c;
            self.ui.para(s, rect(r.x, r.y + 4.0, r.w, h), 12.5, c.dim);
        }
    }
    /// Pages of Windows, two in a row.
    fn links(&mut self, v: &[(char, &'static str, &'static str)]) {
        self.section(tr("More in Windows"));
        for two in v.chunks(2) {
            let Some(r) = self.take(38.0) else { continue };
            let c = self.ui.c;
            for ((gl, name, to), r) in two.iter().zip(r.columns(2, 12.0)) {
                let r = r.inset(0.0, 1.0);
                self.ui.p.icon(*gl, rect(r.x, r.y, 20.0, r.h), 15.0, c.dim);
                self.ui.text(name, rect(r.x + 31.0, r.y, r.w - 34.0, r.h), 13.0, 400, c.text);
                self.ui.spot(rect(r.x - 10.0, r.y, r.w + 6.0, r.h), name, 11.0, page(to));
            }
        }
    }
}

fn rows(l: &mut List, t: Topic) {
    let st = l.ui.st;
    let f = &st.desk.facts;
    if let Some(q) = looked(st) {
        return found(l, &q);
    }
    if [Topic::Bar, Topic::Islands, Topic::Icons].contains(&t) {
        if let Some(r) = l.take(44.0) {
            let go = |x: Topic, name: &str| (name.to_string(), x == t, Act::Desk(Do::Go(x)));
            l.ui.segments(rect(r.x, r.y + 2.0, r.w, 36.0), &[go(Topic::Bar, tr("Bar")), go(Topic::Islands, tr("Islands")), go(Topic::Icons, tr("Apps and windows"))]);
        }
    }
    if alone(st) {
        parts(l, t);
        if let Some(p) = t.ours() {
            l.ours(p);
        }
        return;
    }
    let set = |d: Do| Act::Desk(d);
    let gl = IconRef::Glyph;
    match t {
        Topic::Personal => themes::head(l),
        Topic::Paper => papers(l),
        Topic::Colors => {
            looks(l);
            themes::rows(l);
        }
        Topic::Themes => themes::tiles(l),
        Topic::Lock => pages::lock(l),
        Topic::Cameras => pages::cameras(l),
        Topic::Region => pages::region(l),
        Topic::Motion => {
            l.section("Windows");
            l.switch(g::BOLT, tr("Animations"), "", st.look.animations, set(Do::Animations(!st.look.animations)));
        }
        Topic::Display => {
            display::rows(l);
            pages::night(l);
        }
        Topic::Mouse => {
            l.switch(super::glyph::SWAP, tr("Swap the mouse buttons"), "", f.mouse.swapped, set(Do::Swap(!f.mouse.swapped)));
            l.slider(super::glyph::MOUSE, tr("Mouse speed"), (f.mouse.speed.max(1) - 1) as f32 / (SPEEDS - 1) as f32, Slide::Mouse);
            pages::pointer(l);
            l.section(tr("Scrolling"));
            // More than a page at once is what Windows calls a very large number.
            let mut v = vec![1, 3, 5, 10];
            if !v.contains(&f.mouse.lines) && f.mouse.lines < 100 {
                v.push(f.mouse.lines);
                v.sort_unstable();
            }
            l.pick(g::DOWN, tr("Lines per notch of the wheel"), &v.iter().map(|n| (n.to_string(), *n == f.mouse.lines, set(Do::Wheel(*n)))).collect::<Vec<_>>());
            pages::clicks(l);
        }
        Topic::Graphics => pages::graphics(l),
        Topic::Recover => pages::recover(l),
        Topic::Options => pages::options(l),
        Topic::Updates => pages::updates(l),
        Topic::Storage => pages::storage(l),
        Topic::Privacy => pages::privacy(l),
        Topic::Time => pages::time(l),
        Topic::Gaming => pages::gaming(l),
        Topic::About => {
            l.row(gl(super::glyph::LAPTOP), "Windows", &f.about.windows, 0.0);
            pages::typed(l, g::EDIT, tr("Name of this PC"), &f.about.name, Field::Computer);
            l.row(gl(g::CPU), tr("Processor"), &f.about.processor, 0.0);
            let s = &st.stats;
            l.row(gl(g::MEMORY), tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)), 0.0);
        }
        Topic::Power => {
            if let Some(b) = &st.battery {
                let how = if b.charging {
                    tr("Charging")
                } else if b.plugged {
                    tr("Plugged in")
                } else {
                    tr("On battery")
                };
                l.row(gl(g::BATTERY[(b.percent / 10).min(10) as usize]), &percent(b.percent), how, 0.0);
            }
            if let Some(m) = st.mode {
                use smooth_platform::power::Mode::*;
                l.pick(g::SPEED, tr("Mode"), &[(Efficiency, tr("Efficiency")), (Balanced, tr("Balanced")), (Performance, tr("Performance"))].map(|(x, s)| (s.to_string(), m == x, Act::Mode(x))));
            } else if st.plans.len() > 1 {
                for p in &st.plans {
                    l.one_of(g::SPEED, &p.name, "", p.active, Act::Plan(p.id));
                }
            }
            for (w, battery) in [(f.waits, false), (f.on_battery.filter(|_| st.battery.is_some()), true)] {
                let Some(w) = w else { continue };
                if battery {
                    l.section(tr("On battery"));
                }
                l.pick(g::SCREEN, tr("Screen off after"), &waits(w, battery, true));
                l.pick(g::MOON, tr("Sleep after"), &waits(w, battery, false));
            }
        }
        Topic::Bluetooth => {
            match st.net.bluetooth {
                Some(on) => {
                    l.switch(g::BLUETOOTH, "Bluetooth", "", on, Act::Bluetooth(!on));
                    if on && st.net.devices.is_empty() {
                        l.note(tr("No paired devices"));
                    }
                    for d in st.net.devices.iter().filter(|_| on) {
                        let mut sub = if d.connected { tr("Connected") } else { tr("Paired") }.to_string();
                        if let Some(b) = d.battery {
                            sub += &format!(", {}", percent(b));
                        }
                        let sure = st.desk.sure.as_ref() == Some(&d.name);
                        let (label, kind) = if sure { (tr("Remove for good?"), Kind::Primary) } else { (tr("Remove"), Kind::Normal) };
                        l.button(gl(if d.connected { g::CHECK } else { g::LINK }), &d.name, &sub, label, kind, set(Do::Forget(d.name.clone())));
                    }
                    if on {
                        pages::nearby(l);
                    }
                }
                None => l.note(&format!("Bluetooth: {}", tr("Not available"))),
            }
            pages::gear(l);
        }
        Topic::Internet => {
            internet(l);
            pages::network(l);
        }
        Topic::Sound => sound::page(l),
        Topic::Apps => apps(l),
        Topic::Account => {
            if let Some(r) = l.take(84.0) {
                let c = l.ui.c;
                let p = rect(r.x, r.y + 10.0, 64.0, 64.0);
                face(l.ui, p);
                l.ui.text(&st.user, rect(p.right() + 16.0, p.y + 9.0, r.w - 84.0, 26.0), 19.0, 700, c.text);
                l.ui.text(&f.about.name, rect(p.right() + 16.0, p.y + 35.0, r.w - 84.0, 20.0), 13.0, 400, c.dim);
            }
            l.whole(g::LOCK, tr("Lock"), Act::Session(Session::Lock));
            l.whole(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut));
        }
        Topic::Access => {
            l.section(tr("Keyboard"));
            for (a, on, name, sub) in [
                (Aid::Sticky, f.sticky, tr("Sticky keys"), tr("Press Shift, Ctrl, Alt and Win one after another")),
                (Aid::Toggle, f.toggle, tr("Toggle keys"), tr("A sound for Caps Lock and Num Lock")),
                (Aid::Filter, f.filter, tr("Filter keys"), tr("Short or repeated presses do not count")),
            ] {
                l.switch(g::KEYBOARD, name, sub, on, set(Do::Aid(a, !on)));
            }
            l.section(tr("Seeing"));
            l.switch(g::BOLT, tr("Animations"), "", st.look.animations, set(Do::Animations(!st.look.animations)));
            pages::seeing(l);
            for (gl, name, exe) in [
                (g::SEARCH, tr("Magnifier"), "magnify.exe"),
                (g::SPEAKER, tr("Narrator"), "narrator.exe"),
                (g::KEYBOARD, tr("On-screen keyboard"), "osk.exe"),
                (g::TEXT, tr("Live captions"), "LiveCaptions.exe"),
                (g::MIC, tr("Voice access"), "VoiceAccess.exe"),
            ] {
                l.button(IconRef::Glyph(gl), name, "", tr("Open"), Kind::Normal, set(Do::Program(exe)));
            }
        }
        _ => {}
    }
    // Below the updates is a long list, so they put these above it.
    if t != Topic::Updates {
        parts(l, t);
    }
    if let Some(p) = t.ours() {
        l.ours(p);
    }
    let v = more(t);
    if !v.is_empty() {
        l.links(&v);
    }
}
/// The pages that this one leads to.
pub(super) fn parts(l: &mut List, t: Topic) {
    let alone = alone(l.ui.st);
    for x in t.parts().iter().filter(|x| x.fit(alone) == **x) {
        let (gl, name) = topic(*x);
        l.leads(gl, name, &about(*x), Act::Desk(Do::Go(*x)));
    }
}

/// How full they are.
pub(super) fn disks(l: &mut List) {
    let st = l.ui.st;
    l.section(tr("Disks"));
    for d in &st.stats.disks {
        let name = if d.label.is_empty() { format!("{}:", d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
        let w = l.w * 0.36;
        if let Some(r) = l.row(IconRef::Glyph(g::DISK), &name, &format!("{} / {}", tr("{} free").replace("{}", &bytes(d.free)), bytes(d.total)), w) {
            let c = l.ui.c;
            let b = rect(r.right() - w, r.cy() - 3.5, w, 7.0);
            let used = 1.0 - d.free as f32 / d.total.max(1) as f32;
            l.ui.p.fill(b, 3.5, c.track);
            l.ui.p.fill(rect(b.x, b.y, (b.w * used).max(7.0), b.h), 3.5, if used > 0.93 { c.warn } else { c.accent });
        }
    }
}
fn waits(w: Waits, battery: bool, screen: bool) -> Vec<Pick> {
    let now = if screen { w.screen } else { w.sleep } / 60;
    let mut v = vec![5, 10, 15, 30, 60];
    if now > 0 && !v.contains(&now) {
        v.push(now);
        v.sort_unstable();
    }
    v.push(0);
    let name = |m: u32| match m {
        0 => tr("Never").to_string(),
        m if m % 60 == 0 => format!("{} {}", m / 60, tr("h")),
        m => format!("{m} {}", tr("min")),
    };
    v.into_iter().map(|m| (name(m), m == now, Act::Desk(Do::Wait(battery, screen, m * 60)))).collect()
}

/// Three pictures of the desktop: by day, by night, and both.
fn looks(l: &mut List) {
    let w = (l.w - 2.0 * 16.0) / 3.0;
    let h = (w * 0.6).min(150.0);
    let Some(r) = l.take(h + 40.0) else { return };
    let (c, st) = (l.ui.c, l.ui.st);
    let now = if st.cfg.look.sun { 2 } else { st.desk.facts.dark as u8 };
    for (n, (r, name)) in rect(r.x, r.y + 5.0, r.w, h).columns(3, 16.0).into_iter().zip([tr("Light"), tr("Dark"), tr("Follow the sun")]).enumerate() {
        let on = now == n as u8;
        match st.desktops.values().next() {
            Some(b) => l.ui.p.image(b, r, 11.0, 1.0),
            None => l.ui.p.fill(r, 11.0, c.track),
        }
        let pane = |ui: &mut Ui, dark: bool, r: Rect| {
            let (glass, ink) = if dark { (Color::BLACK.alpha(0.72), Color::WHITE) } else { (Color::WHITE.alpha(0.84), Color::BLACK) };
            ui.p.fill(r, 7.0, glass);
            // Also there on a black wallpaper.
            ui.p.stroke(r, 7.0, 1.0, ink.alpha(0.16));
            ui.p.icon(if dark { g::MOON } else { g::SUN }, r, (r.h * 0.42).min(22.0), ink.alpha(0.85));
        };
        let p = r.center(r.w * 0.56, r.h * 0.52);
        match n {
            0 => pane(l.ui, false, p),
            1 => {
                l.ui.p.fill(r, 11.0, Color::BLACK.alpha(0.42));
                pane(l.ui, true, p);
            }
            _ => {
                let two = r.inset(r.w * 0.1, r.h * 0.24).columns(2, 8.0);
                pane(l.ui, false, two[0]);
                pane(l.ui, true, two[1]);
            }
        }
        if on {
            l.ui.p.stroke(r.inset(-3.5, -3.5), 14.0, 2.5, c.accent);
        }
        l.ui.center(name, rect(r.x, r.bottom() + 7.0, r.w, 22.0), 13.0, if on { 600 } else { 400 }, c.text);
        let s = l.ui.spot(r, name, 11.0, Act::Desk(Do::Part(Part::Theme, n as u8)));
        s.role = Role::Radio(on);
    }
}
fn papers(l: &mut List) {
    let st = l.ui.st;
    let across = ((l.w + 10.0) / 116.0).floor().max(3.0) as usize;
    // Two rows, and in the last place the way to all others.
    let v: Vec<Option<&String>> = st.wallpapers.iter().take(across * 2 - 1).map(Some).chain([None]).collect();
    let w = (l.w - (across - 1) as f32 * 10.0) / across as f32;
    let h = (w * 0.6).round();
    for some in v.chunks(across) {
        let Some(r) = l.take(h + 10.0) else { continue };
        let c = l.ui.c;
        for (n, p) in some.iter().enumerate() {
            let r = rect(r.x + n as f32 * (w + 10.0), r.y, w, h);
            let Some(p) = p else {
                l.ui.p.fill(r, 9.0, c.card);
                l.ui.p.icon(g::PICTURE, rect(r.x, r.y + 4.0, r.w, r.h - 24.0), 16.0, c.dim);
                l.ui.center(tr("Browse…"), rect(r.x, r.bottom() - 26.0, r.w, 20.0), 12.0, 400, c.text);
                l.ui.spot(r, tr("Browse…"), 9.0, Act::Desk(Do::Browse));
                continue;
            };
            match st.icon(&format!("wall:{p}")) {
                Some(b) if l.ui.p.sees(r) => l.ui.p.image(&b, r, 9.0, 1.0),
                _ => l.ui.p.fill(r, 9.0, c.card),
            }
            let on = st.desk.facts.paper.as_ref().is_some_and(|x| x.eq_ignore_ascii_case(p));
            if on {
                l.ui.p.stroke(r.inset(-2.5, -2.5), 11.0, 2.0, c.accent);
            }
            let name = smooth_platform::util::file_stem(p);
            l.ui.spot(r, &name, 9.0, Act::Desk(Do::Paper(p.to_string()))).role = Role::Radio(on);
        }
    }
}

fn internet(l: &mut List) {
    let st = l.ui.st;
    let n = &st.net;
    let gl = IconRef::Glyph;
    let glyph = if !n.online {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[(n.bars as usize).min(4)]
    } else {
        g::ETHERNET
    };
    l.row(gl(glyph), if n.name.is_empty() { tr("Network") } else { &n.name }, if n.online { tr("Connected") } else { tr("Not connected") }, 0.0);
    let Some(on) = n.wifi else { return };
    l.switch(g::WIFI[4], tr("Wi-Fi"), "", on, Act::Wifi(!on));
    if !on {
        return;
    }
    if n.blocked {
        l.button(gl(g::PLACE), tr("Windows hides the network list"), tr("Allow location access for desktop apps"), tr("Open settings"), Kind::Normal, Act::Desk(Do::Go(Topic::Privacy)));
        return;
    }
    l.section(tr("Network"));
    if n.networks.is_empty() {
        l.note(tr("Looking for networks…"));
    }
    for w in &n.networks {
        let ask = w.secure && !w.known;
        let sub = if w.connected {
            tr("Connected")
        } else if n.failed.as_deref() == Some(&w.ssid) {
            tr("Could not connect")
        } else {
            ""
        };
        let i = gl(g::WIFI[(w.signal as usize / 25).clamp(1, 4)]);
        if st.wifi_ask.as_deref() == Some(&w.ssid) {
            let bw = l.ui.p.measure(tr("Connect"), 13.0, 600).ceil() + 30.0;
            let fw = l.w * 0.34;
            if let Some(r) = l.row(i, &w.ssid, sub, bw + fw + 8.0) {
                l.ui.button(rect(r.right() - bw, r.cy() - 16.0, bw, 32.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword)).detail = w.ssid.clone();
                l.ui.field(rect(r.right() - bw - 8.0 - fw, r.cy() - 16.0, fw, 32.0), Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
            }
        } else if w.connected {
            l.button(i, &w.ssid, sub, tr("Disconnect"), Kind::Normal, Act::Disconnect);
        } else {
            l.button(i, &w.ssid, sub, tr("Connect"), Kind::Normal, Act::Connect(w.ssid.clone(), ask));
        }
    }
}

fn apps(l: &mut List) {
    let st = l.ui.st;
    let d = &st.desk;
    if let Some(r) = l.take(46.0) {
        l.ui.segments(
            rect(r.x, r.y + 3.0, r.w, 34.0),
            &[(tr("Installed apps").into(), !d.starting, Act::Desk(Do::Starting(false))), (tr("Startup apps").into(), d.starting, Act::Desk(Do::Starting(true)))],
        );
    }
    if let Some(r) = l.take(42.0) {
        l.ui.field(rect(r.x, r.y, r.w, 34.0), Field::Desk, tr("Search"), Some(g::SEARCH), 13.0);
    }
    let query = Some(flat(st.draft(Field::Desk).trim())).filter(|q| !q.is_empty());
    let hit = |name: &str| query.as_ref().is_none_or(|q| flat(name).contains(q));
    if d.starting {
        for (n, s, (name, i)) in d.facts.starters.iter().enumerate().map(|(n, s)| (n, s, super::tasks::starter_name(st, s))) {
            if !hit(&name) {
                continue;
            }
            // Windows asks before one that starts for everybody is changed.
            l.switch_of(i, &name, if s.shared { tr("For everybody on this PC") } else { "" }, s.on, Act::Desk(Do::Start(n, !s.on)));
        }
        return;
    }
    if st.apps.is_empty() {
        l.note(tr("Looking…"));
    }
    for a in st.apps.iter().filter(|a| hit(&a.name)) {
        let i = IconRef::App(a.id.clone());
        let sure = d.sure.as_ref() == Some(&a.id);
        match &a.remove {
            Remove::No => {
                l.row(i, &a.name, "", 0.0);
            }
            Remove::List => l.button(i, &a.name, "", tr("Uninstall…"), Kind::Normal, Act::Url("ms-settings:appsfeatures".into())),
            _ if sure => l.button(i, &tr("Uninstall {}?").replace("{}", &a.name), "", tr("Uninstall"), Kind::Primary, Act::Desk(Do::Remove(a.id.clone()))),
            _ => l.button(i, &a.name, "", tr("Uninstall…"), Kind::Normal, Act::Desk(Do::Remove(a.id.clone()))),
        }
    }
}

/// Everything that fits what was typed, ours first.
fn found(l: &mut List, q: &str) {
    let hit = |s: &str| flat(s).split_whitespace().any(|w| w.starts_with(q)) || flat(s).contains(q) && q.chars().count() > 2;
    let mut seen = HashSet::new();
    let alone = alone(l.ui.st);
    for t in Topic::ALL.into_iter().filter(|t| t.fit(alone) == *t) {
        let (gl, name) = topic(t);
        // What else is there belongs to Windows.
        for s in std::iter::once(name).chain(here(t).into_iter().filter(|_| !alone)).filter(|s| hit(s)) {
            if !seen.insert(s) {
                continue;
            }
            l.leads(gl, s, if s == name { "" } else { name }, Act::Desk(Do::Go(t)));
        }
    }
    l.y = high(l.y, |a| crate::views::settings::found(l.ui, a, l.dry), l.w);
    for t in Topic::ALL {
        for (gl, s, to) in more(t).into_iter().filter(|m| hit(m.1)) {
            if !seen.insert(s) {
                continue;
            }
            if let Some(r) = l.row(IconRef::Glyph(gl), s, tr("Windows settings"), 24.0) {
                let c = l.ui.c;
                l.ui.p.icon(g::WINDOW, rect(r.right() - 22.0, r.y, 20.0, r.h), 13.0, c.faint);
                l.ui.spot(card(r), s, ROUND, page(to));
            }
        }
    }
}

/// Made-up facts for pictures of it.
pub fn demo_prefs(st: &mut State) {
    use smooth_platform::prefs::{About, Mouse};
    st.desk.facts = Facts {
        about: About { name: "LAKE".into(), windows: "Windows 11 Home 25H2 (26200.7462)".into(), processor: "AMD Ryzen 7 7800X3D 8-Core Processor".into() },
        mouse: Mouse { speed: 10, lines: 3, swapped: false },
        waits: Some(Waits { screen: 600, sleep: 1800 }),
        on_battery: Some(Waits { screen: 300, sleep: 600 }),
        dark: st.pal.dark,
        ..Default::default()
    };
    st.cfg.look.glass = Glass::Live;
    display::demo(st);
    themes::demo(st);
    pages::demo(st);
    sound::demo(st);
}
