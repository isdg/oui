//! Pace along the text: when the cursor reached each letter, and the speed
//! over the letters around it.

use std::time::Duration;

use crate::session::Session;
use crate::stats::wpm;

/// A letter of the text as the test reached it; `' '` between words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Letter {
    pub ch: char,
    /// When the cursor first reached it, so a fix costs the next letter.
    pub at: Duration,
    /// Some key typed at it missed.
    pub missed: bool,
}

/// The text up to the last letter reached. A letter skipped by an early
/// space takes the time of the one before, and counts as missed.
pub fn letters(session: &Session) -> Vec<Letter> {
    let places = session.places();
    let Some(last) = places.iter().map(|&(w, _)| w).max() else {
        return Vec::new();
    };
    let words = &session.words()[..=last];
    let mut text: Vec<char> = Vec::new();
    let mut starts = Vec::with_capacity(words.len());
    for word in words {
        starts.push(text.len());
        text.extend(word.chars());
        text.push(' ');
    }
    let mut first: Vec<Option<Duration>> = vec![None; text.len()];
    let mut missed = vec![false; text.len()];
    for (k, &(w, pos)) in session.log().iter().zip(places) {
        let i = starts[w] + pos;
        first[i].get_or_insert(k.at);
        missed[i] |= !k.hit();
    }
    let reached = first.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
    let mut at = Duration::ZERO;
    let letters = text.into_iter().zip(first).zip(missed).take(reached);
    let letter = |((ch, first), missed): ((char, Option<Duration>), bool)| {
        at = first.map_or(at, |t| t.max(at));
        Letter { ch, at, missed: missed || first.is_none() }
    };
    letters.map(letter).collect()
}

/// Words per minute over the `window` letters centred on each letter.
pub fn pace(letters: &[Letter], window: usize) -> Vec<f64> {
    let last = letters.len().saturating_sub(1);
    let speed = |i: usize| {
        let hi = (i.saturating_sub(window / 2) + window).min(last);
        let lo = hi.saturating_sub(window);
        wpm(hi - lo, letters[hi].at - letters[lo].at)
    };
    (0..letters.len()).map(speed).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::session::Input;

    const MS: Duration = Duration::from_millis(1);

    /// Plays `keys` 100 ms apart; `<` is backspace.
    fn play(words: &[&str], keys: &str) -> Session {
        let words = words.iter().map(|w| w.to_string()).collect();
        let mut session = Session::new(words, None);
        let t0 = Instant::now();
        for (i, c) in keys.chars().enumerate() {
            let input = match c {
                '<' => Input::Backspace,
                c => Input::Char(c),
            };
            session.apply(input, t0 + MS * 100 * i as u32);
        }
        session
    }

    fn text(letters: &[Letter]) -> String {
        letters.iter().map(|l| l.ch).collect()
    }

    fn marks(letters: &[Letter]) -> String {
        letters.iter().map(|l| if l.missed { '^' } else { '.' }).collect()
    }

    #[test]
    fn letters_follow_the_text_with_their_first_arrival() {
        let letters = letters(&play(&["ab", "cd"], "ab cd"));
        assert_eq!(text(&letters), "ab cd");
        let at: Vec<u128> = letters.iter().map(|l| l.at.as_millis()).collect();
        assert_eq!(at, [0, 100, 200, 300, 400]);
        assert_eq!(marks(&letters), ".....");
    }

    #[test]
    fn a_fixed_miss_keeps_its_place_and_charges_the_next_letter() {
        let letters = letters(&play(&["abc"], "ax<bc"));
        assert_eq!(text(&letters), "abc");
        assert_eq!(marks(&letters), ".^.");
        assert_eq!(letters[1].at, MS * 100);
        assert_eq!(letters[2].at, MS * 400);
    }

    #[test]
    fn skipped_and_overtyped_letters_count_as_missed() {
        let early = letters(&play(&["abc", "de"], "a d"));
        assert_eq!(text(&early), "abc d");
        assert_eq!(marks(&early), ".^^^.");
        assert_eq!(early[2].at, MS * 100, "a skipped letter holds the time");
        let over = letters(&play(&["ab", "cd"], "abx c"));
        assert_eq!(text(&over), "ab c");
        assert_eq!(marks(&over), "..^.");
    }

    #[test]
    fn going_back_into_a_word_moves_no_letter_back() {
        let letters = letters(&play(&["ab", "cd"], "ax <<b c"));
        assert_eq!(text(&letters), "ab c");
        assert!(letters.windows(2).all(|w| w[0].at <= w[1].at));
    }

    #[test]
    fn nothing_typed_is_no_letters() {
        assert!(letters(&play(&["ab"], "")).is_empty());
    }

    #[test]
    fn pace_is_wpm_over_a_centred_window() {
        let letters = letters(&play(&["abcdefghij"], "abcdefghij"));
        let pace = pace(&letters, 4);
        assert_eq!(pace.len(), 10);
        assert!(pace.iter().all(|&v| (v - 120.0).abs() < 1e-9), "{pace:?}");
        assert_eq!(super::pace(&letters[..1], 4), [0.0]);
    }
}
