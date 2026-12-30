//! What a test's misses cost it, over the same words typed right at once.

use std::time::Duration;

use crate::fingering::median;
use crate::session::{self, Session};
use crate::stats::{self, wpm};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Misses {
    /// Time spent on keys that would not have been needed.
    pub lost: Duration,
    /// WPM without it, every word submitted being right.
    pub without: f64,
}

impl Misses {
    /// `None` when it is not known where the keys of `session` fell.
    pub fn new(session: &Session, elapsed: Duration) -> Option<Self> {
        if session.places().is_empty() {
            return None;
        }
        let lost = lost(session);
        let words = session.words();
        let right = &words[..session.typed().len()];
        let chars = session::correct_chars(words, right);
        let without = wpm(chars, elapsed.saturating_sub(lost));
        Some(Misses { lost, without })
    }
}

/// The gaps before keys typed where the cursor had been already, and what
/// the first key after a miss or a fix took over a clean one. Pauses are no
/// key's cost, as in [`stats::latency`].
fn lost(session: &Session) -> Duration {
    let log = session.log();
    let clean = (0..log.len()).filter_map(|i| stats::latency(log, i));
    let clean = median(clean.collect());
    let mut reached = session.places()[0];
    let mut lost = Duration::ZERO;
    for (pair, &place) in log.windows(2).zip(&session.places()[1..]) {
        let gap = pair[1].at.saturating_sub(pair[0].at);
        if gap <= stats::PAUSE {
            if place <= reached {
                lost += gap;
            } else if !pair[1].chained {
                lost += gap.saturating_sub(clean);
            }
        }
        reached = reached.max(place);
    }
    lost
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::session::Input;

    const MS: Duration = Duration::from_millis(1);

    /// `words` typed as `keys`, each its gap in ms; `<` is a backspace.
    fn misses(words: &[&str], keys: &[(char, u32)]) -> Option<Misses> {
        let words = words.iter().map(|w| w.to_string()).collect();
        let mut s = Session::new(words, None);
        let mut now = Instant::now();
        for &(c, gap) in keys {
            now += MS * gap;
            let input = match c {
                '<' => Input::Backspace,
                c => Input::Char(c),
            };
            s.apply(input, now);
        }
        s.finish(now);
        Misses::new(&s, s.elapsed(now))
    }

    fn steady(keys: &str) -> Vec<(char, u32)> {
        keys.chars().map(|c| (c, 100)).collect()
    }

    #[test]
    fn a_clean_test_loses_nothing() {
        let clean = misses(&["abc", "de"], &steady("abc de")).unwrap();
        assert_eq!(clean.lost, Duration::ZERO);
        assert!((clean.without - wpm(6, MS * 500)).abs() < 1e-9);
    }

    #[test]
    fn a_fix_costs_all_it_took_to_get_back() {
        let fixed = misses(&["abcd"], &steady("ax<bcd")).unwrap();
        assert_eq!(fixed.lost, MS * 200, "the backspace and the b");
        assert!((fixed.without - wpm(4, MS * 300)).abs() < 1e-9);
        let late = misses(&["abcd"], &steady("axc<<bcd")).unwrap();
        assert_eq!(late.lost, MS * 400, "and the c typed twice");
    }

    #[test]
    fn a_miss_left_costs_its_hesitation_and_its_word() {
        let keys = [('a', 0), ('x', 100), ('c', 250), ('d', 100), ('e', 100)];
        let left =
            misses(&["abcde", "f"], &[&keys[..], &[(' ', 100)]].concat());
        let left = left.unwrap();
        assert_eq!(left.lost, MS * 150);
        assert!((left.without - wpm(6, MS * 500)).abs() < 1e-9);
    }

    #[test]
    fn a_pause_is_no_miss() {
        let keys = [('a', 0), ('x', 100), ('<', 100), ('b', 5000), ('c', 100)];
        assert_eq!(misses(&["abc"], &keys).unwrap().lost, Duration::ZERO);
    }

    #[test]
    fn keys_without_places_cost_nothing_known() {
        assert_eq!(misses(&["abc"], &[]), None);
    }
}
