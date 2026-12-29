//! What pops up for a few seconds, one on top of the other: the newest is in front, and only its time runs. When it
//! has gone, the one behind it comes forward.
use std::time::{Duration, Instant};

/// More than this many are never kept.
pub const MOST: usize = 4;
/// One that comes forward stays at least this long.
const LEAST: Duration = Duration::from_secs(2);
/// Keys start over after this many.
const KEYS: u16 = 1000;

pub struct Card<T> {
    pub key: u16,
    pub of: T,
    left: Duration,
}

pub struct Stack<T> {
    /// The first one is in front.
    cards: Vec<Card<T>>,
    /// Since when the time of the front one runs.
    since: Option<Instant>,
    held: bool,
    last: u16,
}
impl<T> Default for Stack<T> {
    fn default() -> Self {
        Stack { cards: vec![], since: None, held: false, last: 0 }
    }
}

impl<T> Stack<T> {
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
    pub fn len(&self) -> usize {
        self.cards.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = &Card<T>> {
        self.cards.iter()
    }
    pub fn front(&self) -> Option<&Card<T>> {
        self.cards.first()
    }
    /// One of them, and how many are in front of it.
    pub fn get(&self, key: u16) -> Option<(usize, &T)> {
        self.cards.iter().enumerate().find(|c| c.1.key == key).map(|(i, c)| (i, &c.of))
    }
    /// Time stands still, because somebody is reading or moving them.
    pub fn held(&self) -> bool {
        self.held
    }
    /// When the front one goes.
    pub fn due(&self) -> Option<Instant> {
        Some(self.since? + self.cards.first()?.left)
    }

    fn stop(&mut self, now: Instant) {
        if let (Some(since), Some(c)) = (self.since.take(), self.cards.first_mut()) {
            c.left = c.left.saturating_sub(now.saturating_duration_since(since));
        }
    }
    fn run(&mut self, now: Instant) {
        self.held &= !self.cards.is_empty();
        if let Some(c) = self.cards.first_mut().filter(|_| !self.held) {
            c.left = c.left.max(LEAST);
            self.since = Some(now);
        }
    }
    /// A new one in front. It takes the place of the one that is the `same`.
    pub fn push(&mut self, of: T, time: Duration, now: Instant, same: impl Fn(&T) -> bool) -> u16 {
        self.stop(now);
        let key = match self.cards.iter().position(|c| same(&c.of)) {
            Some(i) => self.cards.remove(i).key,
            None => {
                self.last = self.last % KEYS + 1;
                self.last
            }
        };
        self.cards.insert(0, Card { key, of, left: time });
        self.cards.truncate(MOST);
        self.run(now);
        key
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.cards.iter_mut().map(|c| &mut c.of)
    }
    pub fn get_mut(&mut self, key: u16) -> Option<&mut T> {
        self.cards.iter_mut().find(|c| c.key == key).map(|c| &mut c.of)
    }
    pub fn take(&mut self, key: u16, now: Instant) -> Option<T> {
        let i = self.cards.iter().position(|c| c.key == key)?;
        self.stop(now);
        let c = self.cards.remove(i);
        self.run(now);
        Some(c.of)
    }
    /// Says whether any had to go.
    pub fn retain(&mut self, keep: impl Fn(&T) -> bool, now: Instant) -> bool {
        if self.cards.iter().all(|c| keep(&c.of)) {
            return false;
        }
        self.stop(now);
        self.cards.retain(|c| keep(&c.of));
        self.run(now);
        true
    }
    pub fn hold(&mut self, on: bool, now: Instant) {
        if self.held != on {
            self.stop(now);
            self.held = on;
            self.run(now);
        }
    }
    /// Lets the front one go if its time is up.
    pub fn tick(&mut self, now: Instant) -> bool {
        let over = self.due().is_some_and(|t| t <= now);
        if over {
            self.since = None;
            self.cards.remove(0);
            self.run(now);
        }
        over
    }
}

/// The song that was heard last.
#[derive(Default)]
pub struct Heard(Option<(String, String)>);
impl Heard {
    /// Is this one new? Players often tell the title first and the artist a moment later.
    pub fn is_new(&mut self, title: &str, artist: &str) -> bool {
        let same = self.0.as_ref().is_some_and(|(t, a)| t == title && (a == artist || a.is_empty() || artist.is_empty()));
        self.0 = Some((title.into(), artist.into()));
        !same
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Duration = Duration::from_secs(1);
    fn names(s: &Stack<&'static str>) -> Vec<&'static str> {
        s.iter().map(|c| c.of).collect()
    }
    #[test]
    fn the_next_one_comes_forward_with_the_time_it_had_left() {
        let t = Instant::now();
        let mut s = Stack::default();
        s.push("a", 6 * S, t, |_| false);
        s.push("b", 6 * S, t + S, |_| false);
        assert_eq!((names(&s), s.due()), (vec!["b", "a"], Some(t + 7 * S)));
        assert!(!s.tick(t + 6 * S));
        assert!(s.tick(t + 7 * S));
        // It was in front for a second already.
        assert_eq!((names(&s), s.due()), (vec!["a"], Some(t + 12 * S)));
        assert!(s.tick(t + 12 * S));
        assert!(s.is_empty() && s.due().is_none());
    }
    #[test]
    fn nobody_only_flashes_by() {
        let t = Instant::now();
        let mut s = Stack::default();
        s.push("a", 6 * S, t, |_| false);
        s.push("b", 6 * S, t + 6 * S - S / 10, |_| false);
        s.tick(t + 12 * S);
        assert_eq!(s.due(), Some(t + 14 * S));
    }
    #[test]
    fn time_stands_still_while_held() {
        let t = Instant::now();
        let mut s = Stack::default();
        let a = s.push("a", 6 * S, t, |_| false);
        s.hold(true, t + S);
        assert!(s.due().is_none() && !s.tick(t + 60 * S));
        s.push("b", 6 * S, t + 10 * S, |_| false);
        assert!(s.due().is_none());
        s.hold(false, t + 60 * S);
        assert_eq!(s.due(), Some(t + 66 * S));
        // Whoever takes the last one away lets go of it too.
        s.hold(true, t + 61 * S);
        assert_eq!(s.take(a, t + 61 * S), Some("a"));
        assert!(s.held());
        s.retain(|_| false, t + 61 * S);
        assert!(!s.held());
    }
    #[test]
    fn the_same_one_moves_to_the_front_and_keeps_its_key() {
        let t = Instant::now();
        let mut s = Stack::default();
        let song = s.push("song", 6 * S, t, |_| false);
        s.push("mail", 6 * S, t, |_| false);
        assert_eq!(s.push("song", 6 * S, t, |x| *x == "song"), song);
        assert_eq!(names(&s), ["song", "mail"]);
        assert_eq!(s.get(song).map(|c| c.0), Some(0));
    }
    #[test]
    fn there_are_never_too_many() {
        let t = Instant::now();
        let mut s = Stack::default();
        let keys: Vec<_> = (0..2500).map(|_| s.push("x", S, t, |_| false)).collect();
        assert_eq!(s.len(), MOST);
        assert!(keys.iter().all(|k| (1..=KEYS).contains(k)));
        assert!(keys.windows(MOST).all(|w| (1..MOST).all(|i| !w[..i].contains(&w[i]))));
    }
    #[test]
    fn a_song_is_new_once() {
        let mut h = Heard::default();
        assert!(h.is_new("One", ""));
        assert!(!h.is_new("One", "Ada"));
        assert!(!h.is_new("One", "Ada"));
        assert!(h.is_new("One", "Bob"));
        assert!(h.is_new("Two", "Bob"));
    }
}
