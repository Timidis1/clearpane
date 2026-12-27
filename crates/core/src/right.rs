//! The right button over the desktop. A click opens our menu. Anything else stays with Windows: a drag gets the press
//! it was started with handed on, so that a frame or a file dragged with the right button works as before.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// `ours`: over the desktop, and nobody asks for the menu of Windows.
    Down {
        ours: bool,
    },
    Move,
    Up,
    /// Another button.
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Pass,
    Keep,
    /// It has become a drag: press the button for Windows after all.
    HandOn,
    /// A click, where it was pressed.
    Click(i32, i32),
}

#[derive(Default)]
pub struct Right(Option<(i32, i32)>);
impl Right {
    /// `far`: how many pixels make a drag.
    pub fn step(&mut self, s: Step, x: i32, y: i32, far: i32) -> Answer {
        match (s, self.0) {
            (Step::Down { ours }, _) => {
                self.0 = ours.then_some((x, y));
                if ours {
                    Answer::Keep
                } else {
                    Answer::Pass
                }
            }
            (Step::Move, Some((a, b))) if (x - a).abs() > far || (y - b).abs() > far => {
                self.0 = None;
                Answer::HandOn
            }
            (Step::Other, Some(_)) => {
                self.0 = None;
                Answer::HandOn
            }
            (Step::Up, Some((a, b))) => {
                self.0 = None;
                Answer::Click(a, b)
            }
            _ => Answer::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(v: &[(Step, i32, i32)]) -> Vec<Answer> {
        let mut r = Right::default();
        v.iter().map(|(s, x, y)| r.step(*s, *x, *y, 4)).collect()
    }
    const DOWN: Step = Step::Down { ours: true };

    #[test]
    fn a_click_is_ours_even_with_an_unsteady_hand() {
        assert_eq!(run(&[(DOWN, 10, 10), (Step::Move, 13, 8), (Step::Up, 13, 8)]), [Answer::Keep, Answer::Pass, Answer::Click(10, 10)]);
    }
    #[test]
    fn a_drag_goes_to_windows_with_its_release() {
        assert_eq!(run(&[(DOWN, 10, 10), (Step::Move, 30, 10), (Step::Move, 60, 10), (Step::Up, 60, 10)]), [Answer::Keep, Answer::HandOn, Answer::Pass, Answer::Pass]);
    }
    #[test]
    fn nothing_else_is_touched() {
        let other = Step::Down { ours: false };
        assert!(run(&[(other, 1, 1), (Step::Move, 90, 1), (Step::Up, 90, 1), (Step::Other, 5, 5), (Step::Move, 6, 6), (Step::Up, 6, 6)]).iter().all(|a| *a == Answer::Pass));
        // A release that was never seen does not hold up the next press.
        assert_eq!(run(&[(DOWN, 1, 1), (other, 50, 50), (Step::Up, 50, 50)]), [Answer::Keep, Answer::Pass, Answer::Pass]);
        assert_eq!(run(&[(DOWN, 1, 1), (Step::Other, 1, 1), (Step::Up, 1, 1)]), [Answer::Keep, Answer::HandOn, Answer::Pass]);
    }
}
