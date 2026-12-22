//! A recorded test typed again. Records hold the keystrokes but not the
//! edits between them: those are inferred, the fewest under which each key
//! falls where it was logged and the text ends as it was submitted.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use super::{Input, Keystroke, Session};

/// A finished test as its record holds it.
#[derive(Debug, Clone, Copy)]
pub struct Recorded<'a> {
    /// Target words up to the one the test ended on.
    pub words: &'a [String],
    pub typed: &'a [String],
    pub log: &'a [Keystroke],
    pub elapsed: Duration,
    pub completed: bool,
}

impl Session {
    /// The session `test` records; `None` if no edits explain its keys.
    pub fn replay(test: Recorded) -> Option<Session> {
        let Recorded { words, typed, log, elapsed, completed } = test;
        let ended = typed.len() == words.len();
        let edits = Texts::new(words, ended).edits(typed, log)?;
        let mut words = words.to_vec();
        if !ended {
            // Keeps the word it ended on from being taken for the last.
            words.push(String::new());
        }
        let mut session = Session::new(words, None);
        let start = Instant::now();
        let mut now = start;
        for (i, &edits) in edits.iter().enumerate() {
            for _ in 0..edits {
                session.apply(Input::Backspace, now);
            }
            if let Some(key) = log.get(i) {
                now = start + key.at;
                session.apply(Input::Char(key.typed), now);
            }
        }
        if !ended {
            session.words.pop();
        }
        session.end = Some(elapsed);
        session.limit = (completed && !ended).then_some(elapsed);
        (session.log == log && session.typed == typed).then_some(session)
    }

    /// The session `test` records without where its keys fell, which
    /// leaves its places and slips empty.
    pub fn unplaced(test: Recorded) -> Session {
        let mut session = Session::new(test.words.to_vec(), None);
        session.typed = test.typed.to_vec();
        session.log = test.log.to_vec();
        session.end = Some(test.elapsed);
        session
    }
}

/// A text typed so far: a character after another text, a space for each
/// word submitted.
#[derive(Debug, Clone, Copy)]
struct Text {
    before: usize,
    /// The text its word in progress was started on.
    base: usize,
    word: usize,
    /// Characters of the word in progress.
    len: usize,
    /// They are the target's so far; of the word submitted, after a space.
    right: bool,
}

/// Every text tried, each once, by its index; the empty one is `EMPTY`.
struct Texts {
    words: Vec<Vec<char>>,
    /// The test ran out of words, so its last needed no space.
    ended: bool,
    texts: Vec<Text>,
    after: HashMap<(usize, char), usize>,
}

const EMPTY: usize = 0;

/// The fewest edits to a text, and the one it was reached from.
type Step = (usize, usize);

impl Texts {
    fn new(words: &[String], ended: bool) -> Self {
        let empty =
            Text { before: EMPTY, base: EMPTY, word: 0, len: 0, right: true };
        Texts {
            words: words.iter().map(|w| w.chars().collect()).collect(),
            ended,
            texts: vec![empty],
            after: HashMap::new(),
        }
    }

    /// Backspaces before each key of `log`, then those after the last.
    fn edits(
        &mut self,
        typed: &[String],
        log: &[Keystroke],
    ) -> Option<Vec<usize>> {
        let mut steps: Vec<BTreeMap<usize, Step>> = Vec::new();
        let mut reached = BTreeMap::from([(EMPTY, (0, EMPTY))]);
        for (i, key) in log.iter().enumerate() {
            let before = i.checked_sub(1).map(|i| &log[i]);
            let mut next: BTreeMap<usize, Step> = BTreeMap::new();
            for (&from, &(cost, _)) in &reached {
                for (edits, at) in self.edited(from, before, key.chained) {
                    let Some(to) = self.press(at, key) else { continue };
                    let step = (cost + edits, from);
                    let best = next.entry(to).or_insert(step);
                    *best = step.min(*best);
                }
            }
            steps.push(std::mem::replace(&mut reached, next));
        }
        let end = typed.iter().try_fold(EMPTY, |text, word| {
            let text = word.chars().try_fold(text, |t, c| self.seen(t, c))?;
            self.seen(text, ' ')
        })?;
        let ends = reached.iter().filter_map(|(&text, &(cost, _))| {
            let mut texts = self.backspaced(text);
            let edits = texts.position(|t| self.texts[t].base == end)?;
            Some((cost + edits, edits, text))
        });
        let (_, last, mut text) = ends.min()?;
        let mut edits = vec![last];
        for before in steps.iter().rev() {
            let (cost, from) = reached[&text];
            edits.push(cost - before[&from].0);
            (reached, text) = (before.clone(), from);
        }
        edits.reverse();
        Some(edits)
    }

    fn seen(&self, text: usize, c: char) -> Option<usize> {
        self.after.get(&(text, c)).copied()
    }

    /// `text`, then what each further backspace leaves of it, up to one
    /// that would reopen a word typed right.
    fn backspaced(&self, text: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(text), |&t| {
            let text = self.texts[t];
            (t != EMPTY && !(text.len == 0 && text.right))
                .then_some(text.before)
        })
    }

    /// The texts a key may have been typed at after `text`, with the
    /// edits to each: a hit it is not chained to was followed by one.
    fn edited(
        &self,
        text: usize,
        before: Option<&Keystroke>,
        chained: bool,
    ) -> Vec<Step> {
        let edited = before.is_some_and(Keystroke::hit) && !chained;
        if before.is_none() || chained {
            return vec![(0, text)];
        }
        let mut texts: Vec<Step> = self.backspaced(text).enumerate().collect();
        if edited && texts.len() == 1 {
            // A backspace that could not reopen the word changed nothing.
            return vec![(1, text)];
        }
        texts.drain(..usize::from(edited));
        texts
    }

    /// The text `key` makes of `text`, if it would be logged as it was.
    fn press(&mut self, text: usize, key: &Keystroke) -> Option<usize> {
        let Text { word, len, right, .. } = self.texts[text];
        let target = self.words.get(word)?;
        let pos = len.min(target.len());
        let expected = target.get(pos).copied().unwrap_or(' ');
        let prev = match pos {
            0 if word == 0 => None,
            0 => Some(' '),
            p => Some(target[p - 1]),
        };
        let c = key.typed;
        let blank = c == ' ' && len == 0;
        if (expected, prev) != (key.expected, key.prev) || blank {
            return None;
        }
        let whole = target.len();
        let last = self.ended && word + 1 == self.words.len();
        let right = (len == 0 || right) && expected == c;
        if c == ' ' {
            return Some(self.submit(text));
        }
        let base = self.texts[text].base;
        let base = if len == 0 { text } else { base };
        let typed = Text { before: text, base, word, len: len + 1, right };
        let typed = self.add(c, typed);
        match last && right && len + 1 == whole {
            true => Some(self.submit(typed)),
            false => Some(typed),
        }
    }

    fn submit(&mut self, text: usize) -> usize {
        let Text { word, len, right, .. } = self.texts[text];
        let right = right && len == self.words[word].len();
        let base = self.texts.len();
        let submitted =
            Text { before: text, base, word: word + 1, len: 0, right };
        self.add(' ', submitted)
    }

    fn add(&mut self, c: char, text: Text) -> usize {
        *self.after.entry((text.before, c)).or_insert_with(|| {
            self.texts.push(text);
            self.texts.len() - 1
        })
    }
}

#[cfg(test)]
mod tests {
    use fastrand::Rng;

    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    /// Plays `keys` 100 ms apart, `<` a backspace and `^` a deleted word,
    /// then stops.
    fn play(words: &[&str], keys: &str, limit: Option<Duration>) -> Session {
        let mut session = Session::new(owned(words), limit);
        let start = Instant::now();
        for (i, c) in keys.chars().enumerate() {
            let input = match c {
                '<' => Input::Backspace,
                '^' => Input::DeleteWord,
                c => Input::Char(c),
            };
            session.apply(input, start + MS * 100 * i as u32);
        }
        session.finish(start + MS * 100 * keys.chars().count() as u32);
        session
    }

    /// `session` as its record gives it back.
    fn replayed(session: &Session) -> Option<Session> {
        let reached = (session.current() + 1).min(session.words().len());
        Session::replay(Recorded {
            words: &session.words()[..reached],
            typed: session.typed(),
            log: session.log(),
            elapsed: session.elapsed(Instant::now()),
            completed: session.completed(),
        })
    }

    #[track_caller]
    fn same(words: &[&str], keys: &str) {
        let live = play(words, keys, None);
        let back = replayed(&live).expect("replays");
        assert_eq!(back.places(), live.places(), "{keys}");
        assert_eq!(back.slips(), live.slips(), "{keys}");
        assert_eq!(back.input(), live.input(), "{keys}");
        assert_eq!(back.completed(), live.completed(), "{keys}");
        let now = Instant::now();
        assert_eq!(back.elapsed(now), live.elapsed(now), "{keys}");
    }

    #[test]
    fn a_replay_puts_each_key_and_slip_in_its_place() {
        same(&["ab", "cd"], "ab cd");
        same(&["ab", "cd"], "ax<b cd");
        same(&["ab", "cd"], "axx<<b cx<d");
        same(&["ab", "cd"], "abxy cd");
        same(&["ab", "cd"], "a cd");
        same(&["ab", "cd", "ef"], "ax <<b cd ef");
        same(&["the", "cat"], "teh^the cat");
        same(&["été", "où"], "ete<é où");
    }

    #[test]
    fn a_backspace_that_reopens_nothing_is_an_edit() {
        same(&["ab", "cd"], "ab <cd");
        same(&["ab", "cd"], "ab <<cd");
    }

    #[test]
    fn a_test_cut_short_keeps_its_word_in_progress() {
        same(&["ab", "cd", "ef"], "ab c");
        same(&["ab", "cd", "ef"], "ab cd");
        same(&["ab", "cd", "ef"], "ab ");
        same(&["ab", "cd"], "");
    }

    #[test]
    fn a_timed_test_is_completed_by_its_limit() {
        let live = play(&["ab", "cd", "ef"], "ab cd e", Some(MS * 450));
        assert!(live.completed());
        let back = replayed(&live).unwrap();
        assert!(back.completed());
        assert_eq!((back.typed(), back.input()), (live.typed(), "cd"));
    }

    #[test]
    fn any_test_replays_to_the_same_keys_and_text() {
        const KEYS: [char; 11] =
            ['a', 'a', 'a', 'b', 'b', 'b', ' ', ' ', '<', '<', '^'];
        let mut rng = Rng::with_seed(7);
        let words = ["aa", "ab", "a", "bab", "ba", "aab"];
        for _ in 0..3000 {
            let n = rng.usize(1..40);
            let keys: String =
                (0..n).filter_map(|_| rng.choice(KEYS)).collect();
            let live = play(&words, &keys, None);
            // A record ends on the last word, not on one gone back from.
            let last = live.places().iter().map(|&(word, _)| word).max();
            let Some(back) = replayed(&live) else {
                let gone = last.is_some_and(|word| word > live.current());
                assert!(gone, "no replay of {keys:?}");
                continue;
            };
            assert_eq!(back.log(), live.log(), "{keys:?}");
            assert_eq!(back.typed(), live.typed(), "{keys:?}");
            assert_eq!(back.slips().len(), live.slips().len(), "{keys:?}");
        }
    }

    #[test]
    fn keys_of_another_text_do_not_replay_but_are_kept() {
        let live = play(&["ab", "cd"], "ab cd", None);
        let (words, typed) = (owned(&["xy", "cd"]), owned(&["ab", "cd"]));
        let test = Recorded {
            words: &words,
            typed: &typed,
            log: live.log(),
            elapsed: MS * 500,
            completed: true,
        };
        assert!(Session::replay(test).is_none());
        let kept = Session::unplaced(test);
        assert_eq!((kept.log(), kept.typed()), (live.log(), &typed[..]));
        assert!(kept.finished() && kept.places().is_empty());
    }
}
