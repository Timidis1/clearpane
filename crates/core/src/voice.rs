//! The voice channel somebody is in, from what the window of Discord shows. It has names for its parts, meant for screen readers,
//! and only those are looked at that are the same in every language.
use crate::discord::{News, Person, Room};

/// The channel one is connected to, at the bottom left, whatever else is on show: "Raid night / Lanterns".
pub const TITLE: &str = "rtc-channel";
/// Each channel in the list of the server on show.
pub const ROW: &str = "sidebar-channel";

/// Something in the list of channels.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// A channel, or a group of them.
    Channel,
    Button(String),
    Text(String),
    Other,
}

/// The channel and its server. A call has no server.
pub fn split(title: &str) -> (&str, &str) {
    title.rsplit_once(" / ").map_or((title.trim(), ""), |(c, s)| (c.trim(), s.trim()))
}
/// Whether a row belongs to that channel: "Raid night (voice channel), Mara, Olek". What is in brackets depends on the language.
pub fn is_row(row: &str, channel: &str) -> bool {
    let Some(rest) = row.strip_prefix(channel).and_then(|r| r.strip_prefix(" (")) else { return false };
    // "Raid (2) (voice channel)" is another one than "Raid".
    rest.split_once(')').is_some_and(|(_, after)| after.is_empty() || after.starts_with(','))
}
/// Whoever is listed below a channel: a button that begins with the name and may go on with "Muted", then the name alone.
pub fn people(below: &[Part]) -> Vec<String> {
    let own = below.iter().position(|p| *p == Part::Channel).unwrap_or(below.len());
    let names = below[..own].windows(2).filter_map(|w| match w {
        [Part::Button(b), Part::Text(n)] if !n.is_empty() && b.strip_prefix(n.as_str()).is_some_and(|r| r.is_empty() || r.starts_with(',')) => Some(n.clone()),
        _ => None,
    });
    names.collect()
}

/// What one look at the window has shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub title: String,
    /// Nobody if another server is on show: then there is no telling who is in the channel.
    pub people: Vec<String>,
    pub window: isize,
}

/// The list fills up bit by bit, and we ourselves are in it too. Whoever turns up in the first looks was there before.
const SETTLE: u8 = 2;
/// The window may be busy with something else for a moment.
const MISSES: u8 = 2;

/// Makes news of one look after the other.
#[derive(Default)]
pub struct Watch {
    title: String,
    here: Vec<String>,
    looks: u8,
    misses: u8,
}
impl Watch {
    /// The channel was gone at the last look, and the next one decides.
    pub fn in_doubt(&self) -> bool {
        self.misses > 0 && !self.title.is_empty()
    }
    pub fn see(&mut self, seen: Option<Seen>) -> Vec<News> {
        let Some(s) = seen.filter(|s| !s.title.is_empty()) else {
            self.misses = self.misses.saturating_add(1);
            if self.title.is_empty() || self.misses < MISSES {
                return vec![];
            }
            *self = Watch::default();
            return vec![News::Room(None)];
        };
        self.misses = 0;
        let mut news = vec![];
        if s.title != self.title {
            let (name, server) = split(&s.title);
            news.push(News::Room(Some(Room { id: s.title.clone(), name: name.into(), server: server.into(), window: s.window, ..Default::default() })));
            *self = Watch { title: s.title, ..Default::default() };
        }
        if s.people.is_empty() {
            self.looks = 0;
        } else if self.looks < SETTLE {
            self.looks += 1;
        } else {
            // Two people may have the same name.
            let mut before = self.here.clone();
            for name in &s.people {
                match before.iter().position(|b| b == name) {
                    Some(i) => drop(before.swap_remove(i)),
                    None => news.push(News::Joined(Person { id: name.clone(), name: name.clone(), face: String::new() })),
                }
            }
        }
        self.here = s.people;
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seen(title: &str, people: &[&str]) -> Option<Seen> {
        Some(Seen { title: title.into(), people: people.iter().map(|p| p.to_string()).collect(), window: 1 })
    }
    fn joined(news: Vec<News>) -> Vec<String> {
        news.into_iter().map(|n| if let News::Joined(p) = n { p.name } else { panic!("{n:?}") }).collect()
    }
    const AT: &str = "Raid night / Lanterns";

    #[test]
    fn a_title_has_a_channel_and_a_server() {
        assert_eq!(split("Lobby 🔊 / ✨ Lanterns ✨"), ("Lobby 🔊", "✨ Lanterns ✨"));
        assert_eq!(split("Raid / late / Lanterns"), ("Raid / late", "Lanterns"));
        assert_eq!(split("Mara"), ("Mara", ""));
    }
    #[test]
    fn a_row_is_found_by_its_channel() {
        assert!(is_row("Raid (voice channel), Mara, Olek", "Raid") && is_row("Raid (Sprachkanal)", "Raid"));
        assert!(!is_row("Raid (2) (voice channel)", "Raid") && is_row("Raid (2) (voice channel)", "Raid (2)"));
        assert!(!is_row("Raid night (voice channel)", "Raid") && !is_row("Raid", "Raid"));
    }
    #[test]
    fn people_are_told_from_everything_else_in_the_list() {
        let (b, t) = (|s: &str| Part::Button(s.into()), |s: &str| Part::Text(s.into()));
        let below = [b("Set a status"), b("Olek"), t("Olek"), t("Server Tag: OWLS"), t("Live"), b("Mara, the 2nd, Muted"), t("Mara, the 2nd"), Part::Channel, b("Ola"), t("Ola")];
        assert_eq!(people(&below), ["Olek", "Mara, the 2nd"]);
        assert!(people(&[b("Olek")]).is_empty() && people(&[b("Oleks"), t("Olek")]).is_empty() && people(&[]).is_empty());
    }
    #[test]
    fn only_who_comes_later_is_announced() {
        let mut w = Watch::default();
        assert!(matches!(&w.see(seen(AT, &[]))[..], [News::Room(Some(r))] if r.name == "Raid night" && r.server == "Lanterns"));
        for people in [&["Olek"][..], &["Olek", "Me"]] {
            assert!(w.see(seen(AT, people)).is_empty());
        }
        assert_eq!(joined(w.see(seen(AT, &["Olek", "Mara", "Me"]))), ["Mara"]);
        assert!(w.see(seen(AT, &["Me", "Mara"])).is_empty());
        assert_eq!(joined(w.see(seen(AT, &["Me", "Mara", "Mara", "Olek"]))), ["Mara", "Olek"]);
    }
    #[test]
    fn coming_back_from_another_server_announces_nobody_again() {
        let mut w = Watch::default();
        (0..3).for_each(|_| drop(w.see(seen(AT, &["Me"]))));
        for people in [&[][..], &["Me"], &["Me", "Olek"], &["Me", "Olek"]] {
            assert!(w.see(seen(AT, people)).is_empty());
        }
        assert_eq!(joined(w.see(seen(AT, &["Me", "Olek", "Mara"]))), ["Mara"]);
    }
    #[test]
    fn the_channel_goes_only_when_it_is_really_gone() {
        let mut w = Watch::default();
        assert!(w.see(None).is_empty());
        w.see(seen(AT, &["Me"]));
        assert!(w.see(None).is_empty() && w.in_doubt());
        assert!(w.see(seen(AT, &["Me"])).is_empty() && !w.in_doubt() && w.see(None).is_empty());
        assert_eq!(w.see(None), [News::Room(None)]);
        assert!(!w.in_doubt());
        assert!(w.see(None).is_empty());
        assert_eq!(w.see(seen(AT, &[])).len(), 1);
        assert!(matches!(&w.see(seen("Lobby / Lanterns", &["Me", "Ola"]))[..], [News::Room(Some(r))] if r.name == "Lobby"));
    }
}
