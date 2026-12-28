//! The settings of Windows. What a program can change properly is here; the rest is one press away in Windows' own.
use super::*;
use crate::views::settings::part_glyph;
use smooth_core::color::Color;
use smooth_core::config::Glass;
use smooth_core::i18n::percent;
use smooth_core::removal::Remove;
use smooth_platform::prefs::{Aid, Waits, SPEEDS};

const SIDE: f32 = 153.0;
/// The most a line of the list at the side takes; it is less in a low window.
const NAV: f32 = 39.0;
/// Room for the highlight around what stands in the scrolled part.
pub(super) const AIR: f32 = 12.0;
const BUTTON: f32 = 32.0;

fn topic(t: Topic) -> (char, &'static str) {
    match t {
        Topic::Look => (g::BRUSH, tr("Look")),
        Topic::Themes => ('\u{E790}', tr("Themes")),
        Topic::Display => (g::SCREEN, tr("Display")),
        Topic::System => (super::glyph::LAPTOP, tr("System")),
        Topic::Updates => (g::RESTART, tr("Updates")),
        Topic::Storage => (g::DISK, tr("Storage")),
        Topic::Privacy => (g::LOCK, tr("Privacy")),
        Topic::Time => (g::CLOCK, tr("Time and typing")),
        Topic::Gaming => (super::glyph::GAME, tr("Gaming")),
        Topic::Bluetooth => (g::BLUETOOTH, tr("Devices")),
        Topic::Internet => (g::GLOBE, tr("Internet")),
        Topic::Sound => (g::VOLUME[3], tr("Sound")),
        Topic::Apps => (g::APPS, tr("Apps")),
        Topic::Account => (g::PERSON, tr("Account")),
        Topic::Access => (g::ACCESS, tr("Accessibility")),
    }
}
/// The pages that only Windows has.
fn more(t: Topic) -> Vec<(char, &'static str, &'static str)> {
    match t {
        Topic::Look => vec![(g::LOCK, tr("Lock screen"), "ms-settings:lockscreen"), (g::TEXT, tr("Fonts"), "run:control.exe fonts")],
        Topic::Themes => vec![(super::glyph::POINTER, tr("Mouse pointer"), "run:control.exe main.cpl,,1"), (g::SPEAKER, tr("System sounds"), "run:control.exe mmsys.cpl,,2")],
        Topic::Display => vec![(g::CPU, tr("Graphics"), "ms-settings:display-advancedgraphics")],
        Topic::System => vec![(g::SHIELD, tr("Windows Security"), "windowsdefender:"), (g::REFRESH, tr("Recovery"), "ms-settings:recovery")],
        Topic::Updates => vec![(g::SETTINGS, tr("Advanced options"), "ms-settings:windowsupdate-options"), (g::SHIELD, tr("Windows Security"), "windowsdefender:")],
        Topic::Storage => vec![(g::DELETE, tr("Disk Cleanup"), "run:cleanmgr.exe"), (g::SPEED, tr("Optimize drives"), "run:dfrgui.exe")],
        Topic::Bluetooth => vec![(g::CAMERA, tr("Cameras"), "ms-settings:camera"), (super::glyph::MOUSE, tr("Mouse"), "run:control.exe main.cpl")],
        Topic::Internet => vec![(g::SHIELD, tr("VPN"), "ms-settings:network-vpn"), (g::ETHERNET, tr("Network adapters"), "run:control.exe ncpa.cpl")],
        Topic::Sound => vec![(g::SPEAKER, tr("Sound devices"), "run:control.exe mmsys.cpl")],
        Topic::Apps => vec![(g::CHECK, tr("Default apps"), "ms-settings:defaultapps"), (g::ADD, tr("Optional features"), "run:optionalfeatures.exe")],
        Topic::Account => vec![
            (g::PERSON, tr("Accounts"), "ms-settings:yourinfo"),
            (g::KEY, tr("Ways to sign in"), "ms-settings:signinoptions"),
            (g::LINK, tr("Email and accounts"), "ms-settings:emailandaccounts"),
            (g::HOME, tr("Other users"), "ms-settings:otherusers"),
            (g::STASH, tr("Backup"), "ms-settings:backup"),
        ],
        Topic::Privacy => vec![(g::SHIELD, tr("Windows Security"), "windowsdefender:"), (g::LOCK, tr("All permissions"), "ms-settings:privacy")],
        Topic::Time => vec![
            (g::GLOBE, tr("Language and region"), "ms-settings:regionlanguage"),
            (g::TEXT, tr("Formats"), "run:control.exe intl.cpl"),
            (g::CLOCK, tr("Set the time manually"), "run:control.exe timedate.cpl"),
        ],
        Topic::Gaming => vec![(g::CPU, tr("Graphics"), "ms-settings:display-advancedgraphics")],
        Topic::Access => vec![
            (g::TEXT, tr("Text size"), "ms-settings:easeofaccess-display"),
            (g::BRUSH, tr("Colour filters"), "ms-settings:easeofaccess-colorfilter"),
            (g::SUN, tr("Contrast themes"), "ms-settings:easeofaccess-highcontrast"),
            (g::FILE, tr("Captions"), "ms-settings:easeofaccess-closedcaptioning"),
        ],
    }
}
/// Where such a page is: in Windows' settings, or one of its older windows.
fn page(to: &'static str) -> Act {
    to.strip_prefix("run:").map_or_else(|| Act::Url(to.into()), |p| Act::Desk(Do::Panel(p)))
}
/// What is on our own pages, for the search.
fn here(t: Topic) -> Vec<&'static str> {
    match t {
        Topic::Look => vec![
            tr("Light"),
            tr("Dark"),
            tr("Follow the sun"),
            tr("Wallpaper"),
            tr("Lock screen"),
            tr("Transparent windows"),
            tr("Animations"),
            tr("File manager"),
            tr("Title bars"),
            tr("Task Manager"),
        ],
        Topic::Themes => vec![tr("Colours"), tr("Accent"), tr("Your own colour"), tr("Light or dark"), tr("Start and taskbar")],
        Topic::Display => vec![tr("Brightness"), tr("Night light"), tr("Resolution"), tr("Refresh rate"), tr("Scale"), tr("Orientation"), tr("Main screen"), tr("Several screens"), "HDR"],
        Topic::System => vec![tr("Power"), tr("Power and sleep"), tr("Screen off after"), tr("Sleep after"), tr("About this PC"), tr("Name of this PC"), tr("Memory"), tr("Processor")],
        Topic::Updates => vec![tr("Windows Update"), tr("Pause updates"), tr("Recently installed")],
        Topic::Storage => vec![tr("Disks"), tr("Storage Sense"), tr("Recycle Bin"), tr("Temporary files older than a week")],
        Topic::Bluetooth => vec![
            "Bluetooth",
            tr("Add a device"),
            tr("Mouse speed"),
            tr("Pointer precision"),
            tr("Swap the mouse buttons"),
            tr("Lines per notch of the wheel"),
            tr("Touchpad"),
            tr("Keyboard"),
            tr("Delay before a key repeats"),
            tr("Printers and scanners"),
        ],
        Topic::Internet => vec![tr("Wi-Fi"), tr("Flight mode"), tr("Mobile hotspot"), tr("Proxy")],
        Topic::Sound => vec![tr("Volume"), tr("Play through"), tr("Microphone"), tr("Volume mixer"), tr("Mono sound")],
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
    }
}

/// How wide the list at the side is: every name in it is there whole, in every language.
fn side(ui: &Ui) -> f32 {
    let names = Topic::ALL.map(|x| ui.p.measure(topic(x).1, 13.0, 600));
    let most = names.into_iter().fold(ui.p.measure(tr("Windows settings"), 12.5, 400), f32::max);
    (most.ceil() + 48.0).max(SIDE)
}

pub fn draw(ui: &mut Ui, t: Topic) {
    let c = ui.c;
    let area = ui.p.area();
    let side = side(ui);
    let mut nav = rect(MARGIN, TOP + 4.0, side, area.h - TOP - 4.0 - MARGIN);
    let query = wanted(ui.st).filter(|_| t != Topic::Apps);
    let line = (nav.h / (Topic::ALL.len() + 1) as f32).clamp(27.0, NAV);
    for x in Topic::ALL {
        let r = nav.cut_top(line);
        let r = rect(r.x, r.y, r.w, line - 3.0);
        let on = x == t && query.is_none();
        let (gl, name) = topic(x);
        if on {
            ui.p.fill(r, 11.0, c.raised);
        }
        ui.p.icon(gl, rect(r.x + 11.0, r.y, 18.0, r.h), 16.0, if on { c.accent } else { c.dim });
        ui.text(name, rect(r.x + 39.0, r.y, r.w - 44.0, r.h), 13.0, 600, c.text);
        ui.spot(r, name, 11.0, Act::Desk(Do::Go(x))).role = Role::Radio(on);
    }
    if nav.h >= line - 4.0 {
        let r = nav.cut_bottom(line - 3.0);
        ui.p.icon(g::WINDOW, rect(r.x + 11.0, r.y, 18.0, r.h), 14.0, c.dim);
        ui.text(tr("Windows settings"), rect(r.x + 39.0, r.y, r.w - 44.0, r.h), 12.5, 400, c.dim);
        ui.spot(r, tr("Windows settings"), 11.0, Act::Url("ms-settings:".into()));
    }
    let x = MARGIN + side + 10.0;
    let mut a = rect(x, TOP, area.w - x - 7.0, area.h - TOP - 8.0);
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
pub fn body(ui: &mut Ui, t: Topic) {
    let w = ui.p.area().w - 2.0 * AIR;
    rows(&mut List { ui, w, y: 0.0, dry: false }, t);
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
    pub fn section(&mut self, s: &str) {
        self.y += if self.y > 0.0 { 12.0 } else { 4.0 };
        if let Some(r) = self.take(30.0) {
            self.ui.text(s, r, 13.0, 400, self.ui.c.dim);
        }
    }
    /// The whole row, once its picture and its text are there. `ctl`: how much of it the control needs.
    pub fn row(&mut self, icon: IconRef, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.take(if sub.is_empty() { 42.0 } else { 52.0 })?;
        let c = self.ui.c;
        match icon {
            IconRef::Glyph(gl) => self.ui.p.icon(gl, rect(r.x, r.y, 20.0, r.h), 17.0, c.text),
            i => self.ui.picture(&i, rect(r.x - 2.0, r.cy() - 12.0, 24.0, 24.0)),
        }
        let w = r.w - 31.0 - ctl - 12.0;
        if sub.is_empty() {
            self.ui.text(title, rect(r.x + 31.0, r.y, w, r.h), 13.5, 600, c.text);
        } else {
            self.ui.text(title, rect(r.x + 31.0, r.cy() - 19.0, w, 20.0), 13.5, 600, c.text);
            self.ui.text(sub, rect(r.x + 31.0, r.cy() + 1.0, w, 18.0), 12.0, 400, c.dim);
        }
        Some(r)
    }
    pub fn switch(&mut self, gl: char, title: &str, sub: &str, on: bool, act: Act) {
        self.switch_of(IconRef::Glyph(gl), title, sub, on, act);
    }
    pub fn switch_of(&mut self, i: IconRef, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.row(i, title, sub, 44.0) {
            // Its highlight has some air, the switch itself stays in line.
            self.ui.toggle(r.inset(-10.0, 1.0), 10.0, 11.0, on, title, act);
        }
    }
    pub fn pick(&mut self, gl: char, title: &str, items: &[Pick]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 22.0;
        // The choices may have what the name leaves.
        let left = self.w - self.ui.p.measure(title, 13.0, 600) - 52.0;
        let w = (w * items.len() as f32).min(left.max(self.w * 0.5));
        let Some(r) = self.row(IconRef::Glyph(gl), title, "", w) else { return };
        let from = self.ui.out.spots.len();
        self.ui.segments(rect(r.right() - w, r.cy() - 17.0, w, 34.0), items);
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    pub fn slider(&mut self, gl: char, title: &str, v: f32, s: Slide) {
        let w = self.w * 0.42;
        if let Some(r) = self.row(IconRef::Glyph(gl), title, "", w + 50.0) {
            self.ui.slider(rect(r.right() - w, r.cy() - 13.0, w, 26.0), v, None, title, s);
            let c = self.ui.c;
            self.ui.right(&percent((v * 100.0).round() as u32), rect(r.right() - w - 58.0, r.y, 46.0, r.h), 12.5, 400, c.dim);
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
            self.ui.spot(r.inset(-10.0, 1.0), title, 11.0, act).role = Role::Radio(on);
        }
    }
    /// What it is now; pressed, there is more below it. True if it is open.
    pub fn fold(&mut self, key: &str, gl: char, title: &str, sub: &str, now: &str, some: bool) -> bool {
        let open = self.ui.st.desk.open.contains(key);
        let w = self.ui.p.measure(now, 13.0, 400).ceil() + 26.0;
        if let Some(r) = self.row(IconRef::Glyph(gl), title, sub, w) {
            let c = self.ui.c;
            self.ui.right(now, rect(r.right() - w, r.y, w - 24.0, r.h), 13.0, 400, c.dim);
            if some {
                self.ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - 18.0, r.y, 18.0, r.h), 11.0, c.dim);
                self.ui.spot(r.inset(-10.0, 1.0), title, 11.0, Act::Desk(Do::Unfold(key.into()))).detail = now.into();
            }
        }
        open && some
    }
    /// What it is now; pressed, what else it could be.
    pub fn choose(&mut self, key: &str, gl: char, title: &str, sub: &str, now: &str, items: &[Pick]) {
        // With nothing to choose from it only says so.
        if !self.fold(key, gl, title, sub, now, items.len() > 1) {
            return;
        }
        let gap = 7.0;
        let room = self.w - 31.0;
        let most = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max).ceil() + 24.0;
        let across = (((room + gap) / (most + gap)).floor().max(1.0) as usize).min(8);
        let wide = ((room + gap) / across as f32 - gap).min(most.max(104.0));
        for some in items.chunks(across) {
            let Some(r) = self.take(32.0 + gap) else { continue };
            let c = self.ui.c;
            for (n, (name, on, act)) in some.iter().enumerate() {
                let b = rect(r.x + 31.0 + n as f32 * (wide + gap), r.y, wide, 32.0);
                self.ui.p.fill(b, 10.0, if *on { c.accent } else { c.card });
                self.ui.center(name, b.inset(6.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { c.on_accent } else { c.text });
                let s = self.ui.spot(b, name, 10.0, act.clone());
                (s.role, s.detail) = (Role::Radio(*on), title.into());
            }
        }
        self.y += 5.0;
    }
    /// The row is the button.
    fn whole(&mut self, gl: char, title: &str, act: Act) {
        if let Some(r) = self.row(IconRef::Glyph(gl), title, "", 0.0) {
            self.ui.spot(r.inset(-10.0, 1.0), title, 11.0, act);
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
    if let Some(q) = wanted(st).filter(|_| t != Topic::Apps) {
        return found(l, &q);
    }
    let set = |d: Do| Act::Desk(d);
    let gl = IconRef::Glyph;
    match t {
        Topic::Look => {
            looks(l);
            l.section(tr("Use these instead of the Windows ones"));
            for (p, name) in [
                (Part::Files, tr("File manager")),
                (Part::Tasks, tr("Task Manager")),
                (Part::Prefs, tr("Settings")),
                (Part::Menu, tr("Right-click menu")),
                (Part::TitleBars, tr("Title bars")),
                (Part::Notifications, tr("Notifications")),
                (Part::Taskbar, tr("Taskbar")),
            ] {
                let on = p.is(&st.cfg);
                l.switch(part_glyph(p), name, "", on, set(Do::Part(p, !on as u8)));
            }
            papers(l);
            l.button(gl(g::LOCK), tr("Picture on the lock screen"), "", tr("Browse…"), Kind::Normal, set(Do::LockPaper));
            l.section(tr("Effects"));
            l.switch(g::STASH, tr("Transparent windows"), "", st.look.transparency, set(Do::Transparency(!st.look.transparency)));
            l.switch(g::BOLT, tr("Animations"), "", st.look.animations, set(Do::Animations(!st.look.animations)));
        }
        Topic::Themes => themes::rows(l),
        Topic::Display => {
            display::rows(l);
            pages::night(l);
        }
        Topic::Updates => pages::updates(l),
        Topic::Storage => pages::storage(l),
        Topic::Privacy => pages::privacy(l),
        Topic::Time => pages::time(l),
        Topic::Gaming => pages::gaming(l),
        Topic::System => {
            l.row(gl(super::glyph::LAPTOP), "Windows", &f.about.windows, 0.0);
            pages::typed(l, g::EDIT, tr("Name of this PC"), &f.about.name, Field::Computer);
            l.row(gl(g::CPU), tr("Processor"), &f.about.processor, 0.0);
            let s = &st.stats;
            l.row(gl(g::MEMORY), tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)), 0.0);
            l.section(tr("Power"));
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
            l.section(tr("Mouse"));
            l.slider(super::glyph::MOUSE, tr("Mouse speed"), (f.mouse.speed.max(1) - 1) as f32 / (SPEEDS - 1) as f32, Slide::Mouse);
            // More than a page at once is what Windows calls a very large number.
            let mut v = vec![1, 3, 5, 10];
            if !v.contains(&f.mouse.lines) && f.mouse.lines < 100 {
                v.push(f.mouse.lines);
                v.sort_unstable();
            }
            l.pick(g::DOWN, tr("Lines per notch of the wheel"), &v.iter().map(|n| (n.to_string(), *n == f.mouse.lines, set(Do::Wheel(*n)))).collect::<Vec<_>>());
            l.switch(super::glyph::SWAP, tr("Swap the mouse buttons"), "", f.mouse.swapped, set(Do::Swap(!f.mouse.swapped)));
            pages::gear(l);
        }
        Topic::Internet => {
            internet(l);
            pages::network(l);
        }
        Topic::Sound => {
            let s = &st.sound;
            if s.devices.is_empty() {
                l.note(tr("No output"));
            } else {
                l.slider(if s.muted { g::MUTE } else { g::VOLUME[3] }, tr("Volume"), if s.muted { 0.0 } else { s.volume }, Slide::Volume);
                l.switch(g::MUTE, tr("Mute"), "", s.muted, Act::Mute);
                l.section(tr("Play through"));
                for d in &s.devices {
                    l.one_of(if d.headphones { g::HEADPHONES } else { g::SPEAKER }, &d.name, "", d.id == s.device, Act::Output(d.id.clone()));
                }
            }
            pages::mono(l);
            if !s.sessions.is_empty() {
                l.section(tr("Volume mixer"));
                for x in &s.sessions {
                    let (i, name) = if x.exe.is_empty() { (gl(g::SPEAKER), tr("System sounds").to_string()) } else { (IconRef::App(x.exe.clone()), st.app_name(&x.exe)) };
                    let w = l.w * 0.42;
                    if let Some(r) = l.row(i, &name, "", w + 50.0) {
                        l.ui.slider(rect(r.right() - w, r.cy() - 13.0, w, 26.0), if x.muted { 0.0 } else { x.volume }, None, &name, Slide::App(x.exe.clone()));
                        let b = rect(r.right() - w - 44.0, r.cy() - 16.0, 32.0, 32.0);
                        l.ui.icon_button(b, if x.muted { g::MUTE } else { g::VOLUME[3] }, if x.muted { tr("Unmute") } else { tr("Mute") }, Act::MuteApp(x.exe.clone(), !x.muted)).detail = name;
                    }
                }
            }
            pages::mics(l);
        }
        Topic::Apps => apps(l),
        Topic::Account => {
            if let Some(r) = l.take(84.0) {
                let c = l.ui.c;
                let p = rect(r.x, r.y + 10.0, 64.0, 64.0);
                match f.face.as_ref().and_then(|p| st.icon(&format!("{}{p}", crate::icons::FACE))) {
                    Some(b) => l.ui.p.image(&b, p, 32.0, 1.0),
                    None => {
                        l.ui.p.fill(p, 32.0, c.track);
                        l.ui.p.icon(g::PERSON, p, 28.0, c.text);
                    }
                }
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
    }
    l.links(&more(t));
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
        match &st.wallpaper {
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
    l.section(tr("Wallpaper"));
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
    let query = wanted(st);
    let hit = |name: &str| query.as_ref().is_none_or(|q| flat(name).contains(q));
    if d.starting {
        for (n, s) in d.facts.starters.iter().enumerate().filter(|s| hit(&s.1.name)) {
            let i = if s.exe.is_empty() { IconRef::Glyph(g::WINDOW) } else { IconRef::App(s.exe.clone()) };
            // Windows asks before one that starts for everybody is changed.
            l.switch_of(i, &s.name, if s.shared { tr("For everybody on this PC") } else { "" }, s.on, Act::Desk(Do::Start(n, !s.on)));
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
    for t in Topic::ALL {
        let (gl, name) = topic(t);
        for s in std::iter::once(name).chain(here(t)).filter(|s| hit(s)) {
            if !seen.insert(s) {
                continue;
            }
            if let Some(r) = l.row(IconRef::Glyph(gl), s, if s == name { "" } else { name }, 0.0) {
                l.ui.spot(r.inset(-10.0, 1.0), s, 11.0, Act::Desk(Do::Go(t)));
            }
        }
    }
    for t in Topic::ALL {
        for (gl, s, to) in more(t).into_iter().filter(|m| hit(m.1)) {
            if !seen.insert(s) {
                continue;
            }
            if let Some(r) = l.row(IconRef::Glyph(gl), s, tr("Windows settings"), 24.0) {
                let c = l.ui.c;
                l.ui.p.icon(g::WINDOW, rect(r.right() - 22.0, r.y, 20.0, r.h), 13.0, c.faint);
                l.ui.spot(r.inset(-10.0, 1.0), s, 11.0, page(to));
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
}
