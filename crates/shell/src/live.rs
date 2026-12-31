//! What the shell tells the window with the settings while it is open, and what it does for it.
use crate::app::{App, Tick};
use crate::ask::Outcome;
use crate::desk::Topic;
use crate::jobs::{self, Found};
use crate::state::*;
use crate::views::topic;
use crate::win;
use smooth_core::live::{self, Live, News, Say, Voice};
use smooth_platform::wins;
use std::collections::BTreeMap;

/// The window that listens.
pub struct Listener {
    win: isize,
    page: Option<Page>,
    /// The last change that came from there.
    seq: u32,
    /// What it knows.
    told: Option<Live>,
}

const OUTCOMES: [Outcome; 7] = [Outcome::None, Outcome::Limits, Outcome::Missing, Outcome::Old, Outcome::Silent, Outcome::Nothing, Outcome::Spent];

fn line(l: &Line) -> (u8, String) {
    match l {
        Line::Off => (0, String::new()),
        Line::Away => (1, String::new()),
        Line::Asking => (2, String::new()),
        Line::On => (3, String::new()),
        Line::Unapproved => (4, String::new()),
        Line::Failed(e) => (5, e.clone()),
    }
}
fn stage(s: &Stage) -> (u8, f32, String) {
    match s {
        Stage::Rest => (0, 0.0, String::new()),
        Stage::Looking => (1, 0.0, String::new()),
        Stage::Fetching(v) => (2, *v, String::new()),
        Stage::Ready => (3, 0.0, String::new()),
        Stage::Failed(e) => (4, 0.0, e.clone()),
    }
}
/// Everything but which islands find no room, which takes the fonts to say.
fn tell(st: &State) -> Live {
    let bar = &st.cfg.bar;
    let asked = st.found.asked.map(|o| OUTCOMES.iter().position(|x| *x == o).unwrap_or(0) as u8);
    let (now, failed) = line(&st.discord.line);
    let (at, part, why) = stage(&st.update.stage);
    let mut players: Vec<String> = st.players.iter().map(|p| p.app.clone()).collect();
    players.dedup();
    // Only those that a page names.
    let named = st.left_out.iter().map(|a| &a.0).chain(&st.senders).chain(&players).chain(&bar.always_show).chain(&bar.hidden_apps);
    let named = named.chain(&st.cfg.search.hidden).chain(&st.cfg.alerts.muted).chain(&st.cfg.alerts.no_flash).chain(&st.cfg.alerts.by_windows);
    let names: BTreeMap<String, String> = named.map(|id| (id.clone(), st.app_name(id))).collect();
    Live {
        seq: 0,
        cfg: st.cfg.clone(),
        accounts: st.accounts.clone(),
        found: live::Found { t3: st.found.t3, orca: st.found.orca, claude: st.found.claude, own: st.found.own.clone(), copilot: st.found.copilot, opencode: st.found.opencode, asked },
        discord: Voice { line: now, failed, window: st.discord.window },
        update: News { release: st.update.release.clone(), looked: st.update.looked, stage: at, part, failed: why },
        left_out: st.left_out.clone(),
        senders: st.senders.clone(),
        players,
        names,
        notes_denied: st.notes_denied,
        lost: vec![],
        saver: st.saver,
        bright: st.bright,
    }
}
/// The other end of it. The settings themselves are for the window to take or leave.
pub fn hear(st: &mut State, l: Live) {
    let f = l.found;
    st.accounts = l.accounts;
    st.found = Found {
        t3: f.t3,
        orca: f.orca,
        claude: f.claude,
        own: f.own,
        copilot: f.copilot,
        opencode: f.opencode,
        asked: f.asked.map(|n| OUTCOMES.get(n as usize).copied().unwrap_or_default()),
        ..Default::default()
    };
    st.discord.line = match l.discord.line {
        1 => Line::Away,
        2 => Line::Asking,
        3 => Line::On,
        4 => Line::Unapproved,
        5 => Line::Failed(l.discord.failed),
        _ => Line::Off,
    };
    st.discord.window = l.discord.window;
    st.update.release = l.update.release;
    st.update.looked = l.update.looked;
    st.update.stage = match l.update.stage {
        1 => Stage::Looking,
        2 => Stage::Fetching(l.update.part),
        3 => Stage::Ready,
        4 => Stage::Failed(l.update.failed),
        _ => Stage::Rest,
    };
    let player = |app| smooth_platform::media::Player { key: 0, app, playing: false, can_play_pause: false, can_prev: false, can_next: false };
    st.players = l.players.into_iter().map(player).collect();
    (st.left_out, st.senders, st.notes_denied) = (l.left_out, l.senders, l.notes_denied);
    st.names.extend(l.names);
    (st.desk.lost, st.saver, st.bright) = (l.lost, l.saver, l.bright);
}

impl App {
    /// The window with the settings has something to say.
    pub fn told(&mut self, win: isize, b: &[u8]) {
        let Some(s) = live::read::<Say>(b) else { return };
        let page = Topic::from_word(&s.page).and_then(Topic::ours);
        let fresh = self.listener.as_ref().is_none_or(|l| l.win != win || l.page != page);
        let told = self.listener.take().filter(|l| l.win == win).and_then(|l| l.told);
        // Whoever only says hello wants to know everything.
        let told = told.filter(|_| s.cfg.is_some() || !s.act.is_empty());
        self.listener = Some(Listener { win, page, seq: s.seq, told });
        if let Some(c) = s.cfg {
            let was = self.st.cfg.bar.distance;
            self.set(|now| *now = c);
            // The windows that end above the bar follow once the slider rests.
            if self.st.cfg.bar.distance != was {
                self.later(Tick::Settled, 300);
            }
        }
        if fresh && page == Some(Page::Ai) {
            self.after(Tick::Limits, 0);
        }
        self.do_for(&s.act);
        self.after(Tick::Live, 0);
    }
    fn do_for(&mut self, act: &str) {
        match act {
            "discord" => {
                self.set(|c| c.show_discord());
                self.voice(true);
            }
            "no-discord" => {
                // First of all it has to stop, or it could write down again what is forgotten here.
                self.discord = None;
                crate::discord::forget(smooth_core::discord::app(&self.st.cfg.discord.app));
                self.voice(false);
            }
            "limits" => {
                self.after(Tick::Limits, 0);
                self.dirty |= topic::LIMITS;
            }
            "look" => self.look_for_update(),
            "update" => self.take_update(),
            "notes" => self.open(What::Update, None, None),
            "tray" => self.open(What::Quick(Quick::Tray), None, None),
            "pins" => jobs::start_pins(&self.link),
            "quit" => self.quit(),
            _ => {}
        }
    }
    /// Whether one of these pages of the settings is open.
    pub fn listens(&self, pages: &[Page]) -> bool {
        self.listener.as_ref().is_some_and(|l| l.page.is_some_and(|p| pages.contains(&p)) && wins::exists(l.win))
    }
    /// Tell it what has changed since the last time.
    pub fn tell_listener(&mut self) {
        let Some(l) = &self.listener else { return };
        if !wins::exists(l.win) {
            self.listener = None;
            return;
        }
        let mut now = tell(&self.st);
        now.seq = l.seq;
        now.lost = self.screens.iter().map(|s| (s.m.id, crate::layout::no_room(&self.st, &self.gfx.shared, s.ctx))).filter(|x| !x.1.is_empty()).collect();
        if l.told.as_ref() == Some(&now) {
            return;
        }
        let heard = win::send(l.win, 0, &live::write(&now));
        if let Some(l) = self.listener.as_mut().filter(|_| heard) {
            l.told = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_window_knows_what_the_shell_knows() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        for (l, s, o) in [
            (Line::Off, Stage::Rest, Outcome::None),
            (Line::Away, Stage::Looking, Outcome::Limits),
            (Line::Asking, Stage::Fetching(0.5), Outcome::Missing),
            (Line::On, Stage::Ready, Outcome::Old),
            (Line::Unapproved, Stage::Failed("b".into()), Outcome::Silent),
            (Line::Failed("a".into()), Stage::Rest, Outcome::Spent),
        ] {
            let mut st = State::new(Default::default(), look);
            (st.discord.line, st.update.stage, st.found.asked[0]) = (l, s, o);
            (st.senders, st.bright) = (vec!["Mail".into()], Some(3));
            let first = tell(&st);
            let mut other = State::new(Default::default(), look);
            hear(&mut other, live::read(&live::write(&first)).unwrap());
            assert_eq!((&other.discord.line, &other.update.stage, other.found.asked), (&st.discord.line, &st.update.stage, st.found.asked));
            assert_eq!(tell(&other), first);
        }
    }
}
