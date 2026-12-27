//! "Show desktop" and what follows can put ordinary windows among those that stay on top. Everything opened after that ends up
//! behind them, so they get their old place back. Whoever wants a window on top does not go by the desktop for it.
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// This long after the desktop was in front the windows are still coming back.
const BACK: Duration = Duration::from_secs(4);

#[derive(Default)]
pub struct Marks {
    /// Those that were ordinary when last seen.
    plain: HashSet<isize>,
    desk: Option<Instant>,
}
impl Marks {
    /// All windows and whether each is on top of the others. The answer is those that got there by accident, in the same order.
    pub fn look(&mut self, now: Instant, desk: bool, all: &[(isize, bool)]) -> Vec<isize> {
        if desk {
            self.desk = Some(now);
        }
        let just = self.desk.is_some_and(|t| now.saturating_duration_since(t) < BACK);
        let wrong: Vec<isize> = all.iter().filter(|(h, top)| *top && just && self.plain.contains(h)).map(|w| w.0).collect();
        self.plain = all.iter().filter(|(h, top)| !top || wrong.contains(h)).map(|w| w.0).collect();
        wrong
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_desktop_did_is_undone() {
        let (mut m, t) = (Marks::default(), Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert!(m.look(at(0), false, &[(1, false), (2, false), (3, true)]).is_empty());
        // Somebody puts 1 on top, and it stays there.
        assert!(m.look(at(10), false, &[(1, true), (2, false), (3, true)]).is_empty());
        assert!(m.look(at(20), true, &[(1, true), (2, false), (3, true)]).is_empty());
        // The desktop was in front, and now all of them are on top.
        assert_eq!(m.look(at(22), false, &[(1, true), (2, true), (3, true)]), [2]);
        // Not at the first try, perhaps.
        assert_eq!(m.look(at(23), false, &[(1, true), (2, true), (3, true)]), [2]);
        assert!(m.look(at(30), false, &[(1, true), (2, false), (3, true)]).is_empty());
        // Long after the desktop it was somebody who wanted it.
        assert!(m.look(at(40), false, &[(1, true), (2, true), (3, true)]).is_empty());
        // One that has never been seen may always have been there.
        assert!(m.look(at(41), true, &[(4, true)]).is_empty());
    }
}
