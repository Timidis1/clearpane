//! A banner of Windows that was put away because we say the same. If there is nothing to say, it has to come back.
use std::time::{Duration, Instant};

/// The notification may be read a moment before its banner shows.
const BEFORE: Duration = Duration::from_secs(2);
/// How long to wait for the words of a banner. Windows mostly writes them down within half a second, but a message on my
/// PC took three. A banner stays for five, so there has to be something left of it when it is needed after all.
pub const WAIT: Duration = Duration::from_secs(4);
/// How long one that was brought back may still be there.
const LATE: Duration = Duration::from_secs(20);

#[derive(Debug, Default)]
pub struct Banner {
    shown: Option<Instant>,
    told: Option<Instant>,
    asked: Option<Instant>,
    /// When one was brought back because nobody knew what it was about.
    back: Option<Instant>,
}
impl Banner {
    /// Windows has shown a banner, and it was put away. Is it one that is needed?
    pub fn shown(&mut self, now: Instant) -> bool {
        self.shown = Some(now);
        self.asked.take().is_some_and(|a| now.saturating_duration_since(a) <= BEFORE)
    }
    /// There is a new notification, and we know what to do with it. Returns whether its banner was brought back in the
    /// meantime, because Windows took too long to write it down, and can go again.
    pub fn told(&mut self, now: Instant) -> bool {
        self.told = Some(now);
        self.back.take().is_some_and(|b| now.saturating_duration_since(b) <= LATE)
    }
    /// There is one that needs its banner, but the banner is not there yet.
    pub fn asked(&mut self, now: Instant) {
        self.asked = Some(now);
    }
    /// Asked some time after the banner: is it still not known what it was about?
    pub fn missed(&mut self, now: Instant) -> bool {
        let missed = self.shown.take().is_some_and(|s| self.told.is_none_or(|t| t + BEFORE < s));
        if missed {
            self.back = Some(now);
        }
        missed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_banner_nobody_can_explain_comes_back() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut b = Banner::default();
        assert!(!b.missed(at(99_000)), "there was none");
        b.shown(at(0));
        assert!(b.missed(at(99_000)));
        assert!(!b.missed(at(99_000)), "once is enough");
        // Whichever of the two comes first.
        for (shown, told) in [(10_000, 10_800), (20_000, 19_500)] {
            b.shown(at(shown));
            b.told(at(told));
            assert!(!b.missed(at(99_000)));
        }
        // Windows was slow to write it down.
        b.shown(at(25_000));
        b.told(at(28_200));
        assert!(Duration::from_millis(3200) < WAIT && !b.missed(at(99_000)));
        // That was about the one before.
        b.shown(at(31_000));
        assert!(b.missed(at(99_000)));
    }
    #[test]
    fn a_banner_goes_again_once_its_words_are_there() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut b = Banner::default();
        b.shown(at(0));
        assert!(!b.told(at(500)), "nothing was brought back");
        b.shown(at(10_000));
        assert!(b.missed(at(14_000)));
        assert!(b.told(at(15_000)) && !b.told(at(15_100)), "once");
        b.shown(at(30_000));
        assert!(b.missed(at(34_000)) && !b.told(at(90_000)), "that one is long gone");
    }
    #[test]
    fn a_banner_that_is_needed_may_come_later() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut b = Banner::default();
        assert!(!b.shown(at(0)));
        b.asked(at(100));
        assert!(b.shown(at(300)));
        assert!(!b.shown(at(400)), "only that one");
        b.asked(at(1000));
        assert!(!b.shown(at(9000)), "there was none for it");
    }
}
