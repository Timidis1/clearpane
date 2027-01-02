//! What the shell and the window with the settings tell each other. They are two programs, and either may be a version older.
use crate::config::{Config, Island};
use crate::release::Release;
use crate::tasks::Aside;
use crate::usage::Plan;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// From the shell to the window: the settings as they are, and what only the shell knows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    /// The last change from the window that is in here.
    pub seq: u32,
    pub cfg: Config,
    pub accounts: Vec<Plan>,
    pub found: Found,
    pub discord: Voice,
    pub update: News,
    /// Apps that ask to be left out of the bar, and those that have sent a notification or play something.
    pub left_out: Vec<(String, Aside)>,
    pub senders: Vec<String>,
    pub players: Vec<String>,
    /// What people call them.
    pub names: BTreeMap<String, String>,
    pub notes_denied: bool,
    /// The islands that find no room, by screen.
    pub lost: Vec<(isize, Vec<Island>)>,
    pub saver: u8,
    pub bright: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    pub t3: Option<usize>,
    pub orca: Option<usize>,
    pub claude: bool,
    pub own: Vec<usize>,
    pub copilot: bool,
    pub opencode: bool,
    /// What came of asking, by number.
    pub asked: [u8; 2],
}

/// How things stand with Discord.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub line: u8,
    pub failed: String,
    pub window: Option<bool>,
}

/// How things stand with new versions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct News {
    pub release: Option<Release>,
    pub looked: Option<i64>,
    pub stage: u8,
    pub part: f32,
    pub failed: String,
}

/// From the window to the shell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Say {
    pub seq: u32,
    /// The settings after a change.
    pub cfg: Option<Config>,
    /// Something only the shell can do.
    pub act: String,
    /// The page that is open.
    pub page: String,
}

/// What cannot be read is as good as nothing said.
pub fn read<T: for<'a> Deserialize<'a>>(b: &[u8]) -> Option<T> {
    serde_json::from_slice(b).ok()
}
pub fn write<T: Serialize>(v: &T) -> Vec<u8> {
    serde_json::to_vec(v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Money;

    #[test]
    fn all_of_it_arrives() {
        let mut l = Live { seq: 7, bright: Some(40), lost: vec![(3, vec![Island::Ai])], left_out: vec![("a".into(), Aside::ClickThrough)], ..Default::default() };
        l.cfg.bar.distance = 3.0;
        l.cfg.look.font = "Ä \"b\"".into();
        l.accounts = vec![Plan { id: "x".into(), balance: Money::new(12.5, "USD"), ..Default::default() }];
        assert_eq!(read::<Live>(&write(&l)), Some(l));
        let s = Say { seq: 2, cfg: Some(Config::default()), act: "look".into(), page: "discord".into() };
        assert_eq!(read::<Say>(&write(&s)), Some(s));
    }
    #[test]
    fn another_version_says_more_or_less() {
        let s = read::<Say>(br#"{"act":"look","new":[1,2]}"#).unwrap();
        assert_eq!((s.act.as_str(), s.cfg, s.seq), ("look", None, 0));
        assert!(read::<Say>(b"nonsense").is_none());
    }
}
