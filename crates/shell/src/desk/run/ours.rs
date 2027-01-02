//! Our own settings in this window. The shell takes them over at once and does what only it can; without it they are written down.
use super::*;
use crate::install;
use smooth_core::config::*;
use smooth_core::live::{Live, Say};
use smooth_core::sports::Team;

/// Fields that hold a setting, which takes effect when they are left.
const KEPT: [Field; 4] = [Field::Name, Field::Words, Field::Engine, Field::Github];

pub(super) fn kept(f: Field) -> bool {
    KEPT.contains(&f)
}

impl App {
    /// Whether the shell has heard it.
    fn tell(&mut self, act: &str, cfg: bool) -> bool {
        let Room::Prefs(t) = self.room else { return false };
        if cfg {
            self.seq += 1;
        }
        let s = Say { seq: self.seq, cfg: cfg.then(|| self.st.cfg.clone()), act: act.into(), page: t.word().into() };
        win::tell(self.win, &smooth_core::live::write(&s))
    }
    /// Say which page is open now, so that what is on it is kept fresh.
    pub(super) fn call(&mut self) -> bool {
        self.tell("", false)
    }
    pub(super) fn hear(&mut self, b: &[u8]) {
        let Some(l) = smooth_core::live::read::<Live>(b) else { return };
        // While something newer is on its way from here, it does not know better.
        if l.seq == self.seq {
            let was = std::mem::replace(&mut self.st.cfg, l.cfg.clone());
            self.follow_cfg(&was);
        }
        crate::live::hear(&mut self.st, l);
        self.dirty = true;
    }
    pub(super) fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        if self.st.cfg == was {
            return;
        }
        if !self.tell("", true) {
            if self.st.cfg.save(&config_file()).is_err() {
                self.say(tr("That did not work"));
            }
            self.cfg_at = changed_at();
        }
        self.follow_cfg(&was);
    }
    /// The settings are others now, and this window looks like the rest.
    pub(super) fn follow_cfg(&mut self, was: &Config) {
        let now = &self.st.cfg;
        self.dirty = true;
        // Somebody may have gone back to the settings of Windows while one of their pages is open.
        if let Room::Prefs(t) = self.room {
            let fit = t.fit(!now.general.replace_settings);
            if fit != t {
                self.act(Act::Desk(Do::Go(fit)));
            }
        }
        let now = &self.st.cfg;
        if was.general.language != now.general.language {
            smooth_core::i18n::set_language(smooth_core::i18n::resolve(&now.general.language, self.st.look.language));
            self.gfx.shared.set_locale(smooth_core::i18n::tag(), smooth_core::i18n::zero());
            self.st.rtl = smooth_core::i18n::rtl();
        }
        if (&was.look, was.general.size, &was.general.language) != (&now.look, now.general.size, &now.general.language) {
            self.restyle();
        }
        self.fill_in();
    }
    /// The fields show what is set, except for the one somebody is writing in.
    fn fill_in(&mut self) {
        let c = &self.st.cfg;
        for (f, t) in [(Field::Name, &c.general.name), (Field::Words, &c.pill.words), (Field::Engine, &c.search.own), (Field::Github, &c.feeds.github)] {
            if self.st.field != Some(f) && self.st.draft(f) != t {
                self.st.drafts.insert(f, TextBox::new(t));
            }
        }
    }
    /// What this window can see for itself.
    pub(super) fn look_at_us(&mut self) {
        let st = &mut self.st;
        st.contrast = util::contrast();
        st.autostart = install::autostart();
        st.claude_ready = install::claude_ready();
        st.installed = install::installed();
        st.monitor = wins::monitor_of(self.win);
        self.fill_in();
    }

    pub(super) fn slide_ours(&mut self, s: &Slide, v: f32) -> bool {
        match s {
            Slide::Distance => self.set(|c| c.bar.distance = (Bar::DISTANCE_MAX * v).round()),
            // The slider itself would be another one in the middle of being dragged.
            Slide::Size => {
                self.st.size = Some(General::size_at(v));
                self.after(Tick::Size, 300);
            }
            Slide::Tint => self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::Growth => self.set(|c| c.bar.growth = ((Bar::GROWTH_MIN + (Bar::GROWTH_MAX - Bar::GROWTH_MIN) * v) * 20.0).round() / 20.0),
            Slide::Recent => self.set(|c| c.bar.recent = (Bar::RECENT_MAX as f32 * v).round() as u8),
            Slide::Shadows => self.set(|c| c.look.shadows = (v * 20.0).round() * 5.0),
            Slide::Corners => self.set(|c| c.look.corners = (v * 20.0).round() * 5.0),
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
            _ => return false,
        }
        true
    }
    pub(super) fn settle_size(&mut self) {
        if matches!(self.grab, Grab::Slide(..)) {
            self.after(Tick::Size, 300);
        } else if let Some(size) = self.st.size.take() {
            self.set(|c| c.general.size = size);
        }
    }

    /// Does what our own pages ask for. Gives back what is not theirs.
    pub(super) fn ours(&mut self, act: Act) -> Option<Act> {
        match act {
            Act::Set(f) => self.set(|c| f(c)),
            Act::Open(What::Settings(p)) => self.act(Act::Desk(Do::Go(Topic::of(p)))),
            Act::Only(key) => self.st.only = key,
            Act::Copy(t) => {
                let done = clipboard::write(self.win, &clipboard::Clip::Text(t));
                self.say(tr(if done { "Copied" } else { "That did not work" }));
            }
            Act::Autostart(on) => {
                if let Err(e) = install::set_autostart(on) {
                    self.say(&e.message());
                }
                self.st.autostart = install::autostart();
            }
            Act::Install => match install::begin() {
                Ok(()) => {}
                Err(e) => self.say(&e.message()),
            },
            Act::ChooseIcon(id) => jobs::choose_icon(&self.link, id),
            Act::ChooseTool(t) => jobs::choose_tool(&self.link, t),
            Act::KeepSettings => jobs::keep_settings(&self.link, self.st.cfg.clone()),
            Act::LoadSettings => jobs::load_settings(&self.link),
            Act::Here => jobs::here(&self.link),
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.st.towns.clear();
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Follow(t) => self.take_team(t),
            Act::Claude(to) => self.claude(to),
            Act::Discord(on) => self.ask_shell(if on { "discord" } else { "no-discord" }),
            Act::LookForUpdate => self.ask_shell("look"),
            Act::Update => self.ask_shell("update"),
            Act::TakePins => self.ask_shell("pins"),
            Act::Quit => self.ask_shell("quit"),
            Act::Open(What::Update) => self.ask_shell("notes"),
            Act::Open(What::Quick(Quick::Tray)) => self.ask_shell("tray"),
            act => return Some(act),
        }
        None
    }
    fn ask_shell(&mut self, act: &str) {
        // What it opens may come to the front.
        win::let_shell_forward();
        if !self.tell(act, false) {
            self.say(tr("That did not work"));
        }
    }
    fn take_team(&mut self, t: Team) {
        self.st.drafts.insert(Field::Team, TextBox::default());
        self.st.teams.clear();
        self.set_field(None);
        self.set(|c| c.follow(t));
    }
    fn claude(&mut self, to: Claude) {
        let done = if to == Claude::Code { install::claude_setup() } else { install::claude_undo() };
        match &done {
            Ok(()) if to == Claude::Code => self.say(tr("Connected. The limits appear after its next answer.")),
            Ok(()) => {}
            Err(e) => self.say(e),
        }
        if done.is_ok() || to == Claude::Off {
            self.set(|c| {
                c.ai.claude = to != Claude::Off;
                // Off is off: nothing is started either.
                c.ai.ask_claude &= c.ai.claude;
            });
        }
        self.st.claude_ready = install::claude_ready();
        self.tell("limits", false);
    }

    /// Enter in one of our own fields. False if it is another one.
    pub(super) fn enter(&mut self, f: Field) -> bool {
        let text = self.st.draft(f).trim().to_string();
        match f {
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    self.ours(Act::Town(t));
                }
            }
            Field::Team => {
                if let Some(t) = self.st.teams.iter().find(|t| !self.st.cfg.sports.teams.iter().any(|x| x.same(t))).cloned() {
                    self.take_team(t);
                }
            }
            Field::Calendar => {
                let from = text.trim_matches('"').to_string();
                if let Some(url) = smooth_core::feeds::calendar(&from).or_else(|| smooth_core::feeds::calendar_file(&from)) {
                    self.empty(f);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                } else if !from.is_empty() {
                    let path = from.contains('\\') || from.starts_with("file://") || (!from.contains("://") && from.contains('/'));
                    self.say(tr(if path { "There is no such file" } else { "Only addresses that start with https:// work" }));
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"));
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    self.empty(f);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"));
                }
            }
            f if KEPT.contains(&f) => self.set_field(None),
            _ => return false,
        }
        true
    }
    fn empty(&mut self, f: Field) {
        self.st.drafts.insert(f, TextBox::default());
        self.set_field(None);
    }
    /// A field is left.
    pub(super) fn commit(&mut self, f: Field) {
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Words => self.set(|c| c.pill.words = t),
            Field::Engine => {
                let own = if t.is_empty() || t.contains("://") { t } else { format!("https://{t}") };
                self.set(|c| c.search.own = own)
            }
            Field::Github => {
                let name = smooth_core::feeds::github_user(&t).to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }
    /// Something was typed or deleted.
    pub(super) fn wrote(&mut self) {
        match self.st.field {
            Some(Field::Town) => self.after(Tick::Towns, 350),
            Some(Field::Team) => self.after(Tick::Teams, 350),
            _ => {}
        }
    }
    pub(super) fn seek_towns(&mut self) {
        let q = self.st.draft(Field::Town).trim().to_string();
        if q.chars().count() >= 2 {
            jobs::towns(&self.link, &q);
        } else {
            self.st.towns.clear();
        }
    }
    pub(super) fn seek_teams(&mut self) {
        let q = self.st.draft(Field::Team).trim().to_string();
        if q.chars().count() >= 2 {
            jobs::teams(&self.link, q);
        } else {
            self.st.teams.clear();
        }
    }

    /// What was looked up or chosen for our own pages.
    pub(super) fn found(&mut self, m: Msg) {
        match m {
            Msg::Towns(turn, _) | Msg::Here(turn, _) if !jobs::TOWNS.counts(turn) => {}
            Msg::Towns(_, v) => self.st.towns = v,
            Msg::Here(_, Some((lat, lon))) => {
                let town = smooth_core::feeds::Town { name: tr("Where I am").into(), region: String::new(), lat, lon };
                self.set(|c| c.weather.town = Some(town));
            }
            Msg::Here(..) => self.say(&format!("{}. {}", tr("Windows does not tell where you are"), tr("Allow location access for desktop apps"))),
            Msg::Teams(q, v) if self.st.draft(Field::Team).trim() == q => self.st.teams = v,
            Msg::ChosenIcon(id, path) => self.set(|c| {
                if id == crate::views::bar::START {
                    c.bar.start_button = StartButton::Picture;
                }
                c.bar.icons.insert(id, path);
            }),
            Msg::ChosenTool(t, path) => self.set(|c| *c.tools.slot(t) = path),
            Msg::Kept(Ok(())) => self.say(tr("The settings are saved")),
            Msg::Kept(Err(e)) => self.say(&e),
            Msg::Loaded(None) => self.say(tr("This file does not hold settings of Smooth")),
            Msg::Loaded(Some(new)) => {
                // Which programs start is not for a file to say that may come from somebody else.
                self.set(|c| {
                    let general = General { welcomed: c.general.welcomed, ..new.general.clone() };
                    *c = Config { general, tools: std::mem::take(&mut c.tools), ..*new };
                });
                self.say(tr("The settings are loaded"));
            }
            _ => {}
        }
    }
}
