//! The typos of one test: each confusion with its likely cause and the
//! words it happened in.

use std::collections::BTreeMap;

use crate::geometry;
use crate::keyboard::Layout;
use crate::session::{Session, Slip};

/// Why a wrong key was likely pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A key touching the right one.
    Adjacent,
    /// The key due after the right one, pressed early.
    Next,
    /// The right finger and row, on the wrong hand.
    Mirror,
    Other,
}

impl Cause {
    pub const ALL: [Cause; 4] =
        [Cause::Adjacent, Cause::Next, Cause::Mirror, Cause::Other];

    pub fn name(self) -> &'static str {
        match self {
            Cause::Adjacent => "adjacent",
            Cause::Next => "next",
            Cause::Mirror => "mirror",
            Cause::Other => "other",
        }
    }

    pub fn code(self) -> char {
        match self {
            Cause::Adjacent => 'A',
            Cause::Next => 'N',
            Cause::Mirror => 'M',
            Cause::Other => 'O',
        }
    }
}

/// One confusion: the key wanted and the key pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typo {
    pub pair: (char, char),
    pub count: u32,
    pub cause: Cause,
    /// Each word it happened in and the input with the wrong key in,
    /// first first.
    pub words: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Typos {
    /// Most frequent first.
    pub list: Vec<Typo>,
    pub slips: usize,
    /// Slips whose place holds the right character in the end.
    pub corrected: usize,
}

impl Typos {
    pub fn new(session: &Session, layout: Layout) -> Self {
        let mut found: BTreeMap<(char, char), (Typo, u32)> = BTreeMap::new();
        let mut corrected = 0;
        for slip in session.slips() {
            let pair = (slip.expected, slip.typed);
            let (typo, early) = found.entry(pair).or_insert_with(|| {
                let typo = Typo {
                    pair,
                    count: 0,
                    cause: place(layout, pair),
                    words: Vec::new(),
                };
                (typo, 0)
            });
            typo.count += 1;
            *early += u32::from(next(session, slip) == Some(slip.typed));
            let word = session.words()[slip.word].clone();
            let seen = (word, slip.input.clone());
            if !typo.words.contains(&seen) {
                typo.words.push(seen);
            }
            corrected += usize::from(fixed(session, slip));
        }
        let mut list: Vec<Typo> = found
            .into_values()
            .map(|(typo, early)| match early * 2 > typo.count {
                true => Typo { cause: Cause::Next, ..typo },
                false => typo,
            })
            .collect();
        list.sort_by_key(|t| std::cmp::Reverse(t.count));
        Typos { list, slips: session.slips().len(), corrected }
    }
}

/// What the keys' places on the board say of a confusion.
fn place(layout: Layout, (expected, typed): (char, char)) -> Cause {
    let (Some(a), Some(b)) = (layout.locate(expected), layout.locate(typed))
    else {
        return Cause::Other;
    };
    if geometry::adjacent(a, b) {
        Cause::Adjacent
    } else if geometry::mirrored(a, b) {
        Cause::Mirror
    } else {
        Cause::Other
    }
}

/// The key due after the one a slip missed: the space after a word's last
/// character, the next word's first after that space.
fn next(session: &Session, slip: &Slip) -> Option<char> {
    let words = session.words();
    let word = words.get(slip.word)?;
    match word.chars().count().checked_sub(slip.pos + 1) {
        Some(0) => Some(' '),
        Some(_) => word.chars().nth(slip.pos + 1),
        None => words.get(slip.word + 1)?.chars().next(),
    }
}

fn fixed(session: &Session, slip: &Slip) -> bool {
    let typed = match session.typed().get(slip.word) {
        Some(typed) => typed.as_str(),
        None if slip.word == session.current() => session.input(),
        None => return false,
    };
    let word = &session.words()[slip.word];
    typed.chars().nth(slip.pos) == word.chars().nth(slip.pos)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::session::Input;

    /// A session over `words` with `keys` typed; `<` is backspace.
    fn typed(words: &[&str], keys: &str) -> Session {
        let words = words.iter().map(|w| w.to_string()).collect();
        let mut session = Session::new(words, None);
        for c in keys.chars() {
            let input = match c {
                '<' => Input::Backspace,
                c => Input::Char(c),
            };
            session.apply(input, Instant::now());
        }
        session
    }

    fn causes(typos: &Typos) -> Vec<((char, char), u32, char)> {
        let row = |t: &Typo| (t.pair, t.count, t.cause.code());
        typos.list.iter().map(row).collect()
    }

    #[test]
    fn typos_rank_by_count_with_cause_and_words() {
        let words = ["pour", "vous", "dad", "zap"];
        let session = typed(&words, "piur vius kad qap");
        let typos = Typos::new(&session, Layout::Qwerty);
        assert_eq!(
            causes(&typos),
            [(('o', 'i'), 2, 'A'), (('d', 'k'), 1, 'M'), (('z', 'q'), 1, 'O'),]
        );
        let seen = |w: &str, i: &str| (w.to_string(), i.to_string());
        assert_eq!(
            typos.list[0].words,
            [seen("pour", "pi"), seen("vous", "vi")]
        );
        assert_eq!((typos.slips, typos.corrected), (4, 0));
    }

    #[test]
    fn a_key_pressed_a_place_early_is_next_whatever_its_place() {
        let session = typed(&["the", "as", "ox"], "hhe aso");
        let typos = Typos::new(&session, Layout::Qwerty);
        assert_eq!(
            causes(&typos),
            [((' ', 'o'), 1, 'N'), (('t', 'h'), 1, 'N')],
            "the next word begun without its space too"
        );
        let session = typed(&["as", "ox"], "a ");
        let typos = Typos::new(&session, Layout::Qwerty);
        assert_eq!(causes(&typos), [(('s', ' '), 1, 'N')]);
    }

    #[test]
    fn corrected_slips_hold_the_right_character_in_the_end() {
        let session = typed(&["ab", "cd", "ef"], "ax<b cdx< ex");
        let typos = Typos::new(&session, Layout::Qwerty);
        assert_eq!(typos.slips, 3);
        assert_eq!(typos.corrected, 2, "not the one in the word left open");
        assert_eq!(Typos::new(&typed(&["a"], ""), Layout::Qwerty).slips, 0);
    }
}
