//! Word sources: the bundled lists, passages of real prose, and texts typed
//! in order.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::Path;

use anyhow::{Context, Result};
use clap::builder::{EnumValueParser, PossibleValue, TypedValueParser};
use clap::error::{ContextKind, ContextValue};
use clap::{Arg, Command, ValueEnum};
use fastrand::Rng;
use unicode_normalization::UnicodeNormalization;

use crate::accents;
use crate::chain::Chain;
use crate::ngrams::Ngrams;

/// What a test types, as `--mode` takes it; see [`Mode::to_possible_value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Words,
    /// Passages of prose, of all the texts or the ones named.
    Text(Texts),
    Funny,
    Practice,
    /// Runs of N letters, one a word.
    Ngrams(NonZeroUsize),
}

impl Mode {
    /// Whether the mode types whole passages, which take no extras.
    pub fn passages(self) -> bool {
        matches!(self, Mode::Text(_))
    }
}

/// The texts `--mode text` draws passages from, as `text:WHICH` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Texts {
    /// The classics, the user's texts and the external ones.
    #[default]
    All,
    /// The bundled public-domain classics.
    Classics,
    /// What `oui external` extracted into ~/.oui/external/.
    External,
}

impl Texts {
    /// Each named choice, its name first, then what else it answers to.
    const NAMED: [(Texts, &'static [&'static str]); 2] = [
        (Texts::Classics, &["classics", "c"]),
        (Texts::External, &["external", "ext", "e"]),
    ];

    fn name(self) -> Option<&'static str> {
        let named = Self::NAMED.iter().find(|(texts, _)| *texts == self);
        named.map(|(_, names)| names[0])
    }
}

// By hand rather than derived, since `ngrams:N` carries its N.
impl ValueEnum for Mode {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Mode::Words,
            Mode::Text(Texts::All),
            Mode::Funny,
            Mode::Practice,
            Mode::Ngrams(NonZeroUsize::MIN),
        ]
    }

    fn from_str(input: &str, ignore_case: bool) -> Result<Self, String> {
        if let Some(mode) = parametrised(input, ignore_case) {
            return Ok(mode);
        }
        let named = |mode: &&Mode| {
            let value = mode.to_possible_value();
            value.is_some_and(|v| v.matches(input, ignore_case))
        };
        let mode = Self::value_variants().iter().find(named).copied();
        mode.ok_or_else(|| format!("invalid variant: {input}"))
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        let (name, aliases, help): (_, &[_], _) = match self {
            Mode::Words => {
                ("words", &["w"], "Random words from the language's list")
            }
            Mode::Text(_) => (
                "text",
                &["t"],
                "Passages of real prose: the classics, your texts and \
                 external ones; text:classics (or t:c) types the bundled \
                 classics only, text:external (or t:e) what `oui \
                 external` extracted",
            ),
            Mode::Funny => (
                "funny",
                &["funnywords", "f"],
                "Words that follow each other as in that prose, \
                 punctuation and all: sentences that almost mean \
                 something",
            ),
            Mode::Practice => (
                "practice",
                &["p"],
                "Random words richest in the bigrams that cost your tests \
                 of the language the most time, misses included",
            ),
            Mode::Ngrams(_) => (
                "ngrams",
                &["n"],
                "Single letters of that prose, each as often as it holds \
                 it; ngrams:N (or n:N, nN) types its runs of N letters \
                 instead, so n2 types bigrams",
            ),
        };
        Some(PossibleValue::new(name).aliases(aliases).help(help))
    }
}

/// The mode `input` spells with what it carries: `ngrams:N`, `n:N` or
/// `nN`, and `text:WHICH` or `t:WHICH`.
fn parametrised(input: &str, ignore_case: bool) -> Option<Mode> {
    let input = match ignore_case {
        true => input.to_lowercase(),
        false => input.to_string(),
    };
    let after = |prefixes: &[&str]| {
        prefixes.iter().find_map(|p| input.strip_prefix(p).map(str::to_owned))
    };
    if let Some(which) = after(&["text:", "t:"]) {
        let named = |(_, names): &&(Texts, &[&str])| names.contains(&&*which);
        let (texts, _) = Texts::NAMED.iter().find(named)?;
        return Some(Mode::Text(*texts));
    }
    after(&["ngrams:", "n:", "n"])?.parse().ok().map(Mode::Ngrams)
}

/// As history records it and `--mode` takes it back.
impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let which = match self {
            Mode::Text(texts) => texts.name(),
            _ => None,
        };
        match (self, which, self.to_possible_value()) {
            (Mode::Ngrams(n), ..) => write!(f, "ngrams:{n}"),
            (_, Some(which), _) => write!(f, "text:{which}"),
            (_, None, Some(value)) => f.write_str(value.get_name()),
            (_, None, None) => unreachable!("every mode has a value"),
        }
    }
}

/// `--mode` as clap's enum parser takes it, plus `ngrams:N` and
/// `text:WHICH`. Name it in `value_parser = ModeParser`: `value_parser!`
/// would pick the enum parser.
#[derive(Debug, Clone, Copy)]
pub struct ModeParser;

impl TypedValueParser for ModeParser {
    type Value = Mode;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Mode, clap::Error> {
        let ignore_case = arg.is_some_and(Arg::is_ignore_case_set);
        let spelled = value.to_str();
        if let Some(mode) = spelled.and_then(|v| parametrised(v, ignore_case)) {
            return Ok(mode);
        }
        EnumValueParser::<Mode>::new().parse_ref(cmd, arg, value)
    }

    fn possible_values(
        &self,
    ) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        let values = Mode::value_variants().iter();
        Some(Box::new(values.filter_map(ValueEnum::to_possible_value)))
    }
}

/// `err` with each mode it lists spelled with its letter, `words|w`, if it
/// lists the modes: clap's own list holds names alone.
pub fn with_letters(mut err: clap::Error) -> clap::Error {
    let values = |spell: fn(&PossibleValue) -> Option<String>| {
        let values = Mode::value_variants().iter();
        let values = values.filter_map(ValueEnum::to_possible_value);
        values.filter_map(|v| spell(&v)).collect::<Vec<_>>()
    };
    let names = values(|v| Some(v.get_name().to_string()));
    let lists_modes = matches!(
        err.get(ContextKind::ValidValue),
        Some(ContextValue::Strings(listed)) if *listed == names
    );
    if lists_modes {
        let spelled = values(|v| {
            let letter = v.get_name_and_aliases().find(|a| a.len() == 1)?;
            Some(match v.get_name() {
                "ngrams" => format!("ngrams[:N]|{letter}[N]"),
                "text" => format!("text[:classics|:external]|{letter}[:c|:e]"),
                name => format!("{name}|{letter}"),
            })
        });
        err.insert(ContextKind::ValidValue, ContextValue::Strings(spelled));
    }
    err
}

/// Bundled word lists, keyed by the name `--language` takes.
pub const LANGUAGES: [(&str, &str); 3] = [
    ("english", include_str!("../resources/english.txt")),
    ("french", include_str!("../resources/french.txt")),
    ("russian", include_str!("../resources/russian.txt")),
];

pub fn language(name: &str) -> Option<Vec<String>> {
    LANGUAGES.iter().find(|(n, _)| *n == name).map(|(_, text)| split(text))
}

/// Bundled passages for `--mode text` and `text:classics`, separated by blank
/// lines: excerpts of public-domain classics, each cited.
pub const CLASSICS: [(&str, &str); 3] = [
    ("english", include_str!("../resources/classics/english.txt")),
    ("french", include_str!("../resources/classics/french.txt")),
    ("russian", include_str!("../resources/classics/russian.txt")),
];

pub fn split(text: &str) -> Vec<String> {
    normalise(text).split_whitespace().map(str::to_owned).collect()
}

/// Typographic characters folded into what a keyboard types directly, and
/// letters spelled with combining accents into the one it sends.
pub fn normalise(text: &str) -> String {
    let composed: String;
    let text = match text.contains(accents::mark) {
        true => {
            composed = text.nfc().collect();
            &composed
        }
        false => text,
    };
    let fold = |c| match c {
        '‘' | '’' | '‚' | '′' => '\'',
        '“' | '”' | '„' | '«' | '»' | '″' => '"',
        '–' | '—' | '―' | '−' => '-',
        '\u{a0}' | '\u{202f}' | '\u{2009}' => ' ',
        c => c,
    };
    text.chars().map(fold).collect::<String>().replace('…', "...")
}

/// A word as `--plain` types it: lowercase but for `I`, without the
/// punctuation around it; `None` for numbers and lone punctuation.
pub fn bare(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_alphabetic());
    if word.is_empty() || word.chars().any(|c| c.is_numeric()) {
        return None;
    }
    if word == "I" || word.starts_with("I'") {
        return Some(word.to_string());
    }
    Some(word.to_lowercase())
}

/// `passages` as `--plain` types them: of [`bare`] words, those left with
/// none dropped.
pub fn plain(passages: Vec<Passage>) -> Vec<Passage> {
    let strip = |p: Passage| {
        let words: Vec<String> =
            p.words.iter().filter_map(|w| bare(w)).collect();
        (!words.is_empty()).then_some(Passage { words, cite: p.cite })
    };
    passages.into_iter().filter_map(strip).collect()
}

/// `passages` without their accents, each word in its place.
pub fn unaccented(passages: Vec<Passage>) -> Vec<Passage> {
    let strip = |p: Passage| Passage { words: stripped(p.words), ..p };
    passages.into_iter().map(strip).collect()
}

/// The words of `list` without their accents, those that then read the
/// same, as `ou` and `où` do, once.
pub fn unaccented_list(list: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut words = stripped(list);
    words.retain(|w| seen.insert(w.clone()));
    words
}

/// `words` without their accents, one for one.
pub fn stripped(words: Vec<String>) -> Vec<String> {
    let strip = |w: String| match w.is_ascii() {
        true => w,
        false => accents::strip(&w).into_owned(),
    };
    words.into_iter().map(strip).collect()
}

/// A passage of prose, and where it is from when its text says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub words: Vec<String>,
    pub cite: Option<String>,
}

/// The passages of `text`: its blocks between blank lines, as words. A
/// `[[Author, Work (year)]]` line cites the passages after it, up to the
/// next such line; `[[]]` stops citing.
pub fn passages(text: &str) -> Vec<Passage> {
    let mut out = Vec::new();
    let mut block = String::new();
    let mut cite = None;
    for line in text.lines().chain([""]) {
        let citation = citation(line);
        if !line.trim().is_empty() && citation.is_none() {
            block.push_str(line);
            block.push('\n');
            continue;
        }
        let words = split(&block);
        if !words.is_empty() {
            out.push(Passage { words, cite: cite.clone() });
        }
        block.clear();
        if let Some(name) = citation {
            cite = (!name.is_empty()).then(|| name.to_string());
        }
    }
    out
}

/// The source a line naming one as `[[...]]` cites.
fn citation(line: &str) -> Option<&str> {
    let inner = line.trim().strip_prefix("[[")?.strip_suffix("]]")?;
    Some(inner.trim())
}

/// The bundled classics in `language`, if any.
pub fn classics(language: &str) -> Vec<Passage> {
    let bundled = CLASSICS.iter().find(|(n, _)| *n == language);
    bundled.map_or_else(Vec::new, |(_, text)| passages(text))
}

/// Passages for `language`: the bundled ones, then those of every `.txt`
/// file in `dir/<language>/`, in name order.
pub fn load_passages(language: &str, dir: &Path) -> Result<Vec<Passage>> {
    let mut out = classics(language);
    let dir = dir.join(language);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => {
            return Err(e).with_context(|| format!("reading {}", dir.display()))
        }
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    for file in files {
        let text = fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        out.extend(passages(&text));
    }
    Ok(out)
}

/// The passages `oui external` wrote for `language` into `dir`, if any.
pub fn external(language: &str, dir: &Path) -> Result<Vec<Passage>> {
    let path = dir.join(format!("{language}.txt"));
    match fs::read_to_string(&path) {
        Ok(text) => Ok(passages(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// The works among passages cited so, each as its range of them: a work
/// is a run of passages under one citation, and uncited ones stand alone.
pub fn works<'a>(
    cites: impl Iterator<Item = Option<&'a str>>,
) -> Vec<Range<usize>> {
    let cites: Vec<Option<&str>> = cites.collect();
    let opens =
        |&i: &usize| i == 0 || cites[i].is_none() || cites[i] != cites[i - 1];
    let starts: Vec<usize> = (0..cites.len()).filter(opens).collect();
    let end = |i: usize| *starts.get(i + 1).unwrap_or(&cites.len());
    (0..starts.len()).map(|i| starts[i]..end(i)).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Words drawn at random from a list.
    Random(Vec<String>),
    /// A text typed in order, starting over once exhausted.
    Text(Vec<String>),
    /// Passages of prose, flattened; `starts` indexes each one's first word
    /// and `cites` holds each one's source.
    Passages {
        words: Vec<String>,
        starts: Vec<usize>,
        cites: Vec<Option<String>>,
    },
    /// Walks over which word follows which in prose.
    Funny(Chain),
    /// The letter n-grams of prose, one a word.
    Ngrams(Ngrams),
}

impl Source {
    pub fn passages(passages: Vec<Passage>) -> Self {
        let mut starts = Vec::with_capacity(passages.len());
        let mut cites = Vec::with_capacity(passages.len());
        let mut words = Vec::new();
        for passage in passages {
            starts.push(words.len());
            cites.push(passage.cite);
            words.extend(passage.words);
        }
        Source::Passages { words, starts, cites }
    }

    pub fn words(&self) -> &[String] {
        match self {
            Source::Random(words)
            | Source::Text(words)
            | Source::Passages { words, .. } => words,
            Source::Funny(chain) => chain.words(),
            Source::Ngrams(ngrams) => ngrams.words(),
        }
    }

    /// The word a new test starts on: the first of a random passage of a
    /// random work, so a work comes up again in another of its passages;
    /// else 0.
    pub fn start(&self, rng: &mut Rng) -> usize {
        let Source::Passages { starts, cites, .. } = self else { return 0 };
        let works = works(cites.iter().map(Option::as_deref));
        if works.is_empty() {
            return 0;
        }
        let work = works[rng.usize(..works.len())].clone();
        starts[rng.usize(work)]
    }

    /// Whether the words come in an order a later test can go on from.
    pub fn ordered(&self) -> bool {
        matches!(self, Source::Text(_) | Source::Passages { .. })
    }

    /// The passage holding word `at`, by its place among the passages.
    fn passage(&self, at: usize) -> Option<usize> {
        let Source::Passages { words, starts, .. } = self else {
            return None;
        };
        let holds = at < words.len();
        holds.then(|| starts.partition_point(|&s| s <= at) - 1)
    }

    /// The passages of the work holding word `at`, in order, each as its
    /// range of words: those around it under its citation. A text is one.
    pub fn work(&self, at: usize) -> Vec<Range<usize>> {
        let (words, starts, cites) = match self {
            Source::Text(words) if !words.is_empty() => {
                return std::iter::once(0..words.len()).collect()
            }
            Source::Passages { words, starts, cites } => (words, starts, cites),
            _ => return Vec::new(),
        };
        let Some(held) = self.passage(at) else { return Vec::new() };
        let same = |i: usize| cites[i].is_some() && cites[i] == cites[held];
        let first = (0..held).rev().take_while(|&i| same(i)).last();
        let last = (held + 1..starts.len()).take_while(|&i| same(i)).last();
        let passages = first.unwrap_or(held)..=last.unwrap_or(held);
        let end = |i: usize| *starts.get(i + 1).unwrap_or(&words.len());
        passages.map(|i| starts[i]..end(i)).collect()
    }

    /// Words from word `at` to the end of its passage.
    pub fn passage_len(&self, at: usize) -> Option<usize> {
        let Source::Passages { words, starts, .. } = self else {
            return None;
        };
        let i = self.passage(at)?;
        Some(starts.get(i + 1).unwrap_or(&words.len()) - at)
    }

    /// Where the passage holding word `at` is from, if cited.
    pub fn cite(&self, at: usize) -> Option<&str> {
        let Source::Passages { cites, .. } = self else { return None };
        cites[self.passage(at)?].as_deref()
    }

    /// The first word of an ordered source that a test of `words` could
    /// have started on, its passage cited `cite`; wraps as `take` does.
    /// Accents may differ, as either may be typed without, unless the very
    /// words are found.
    pub fn locate(
        &self,
        cite: Option<&str>,
        words: &[String],
    ) -> Option<usize> {
        let text = match self {
            Source::Text(text) | Source::Passages { words: text, .. } => text,
            _ => return None,
        };
        if words.is_empty() {
            return None;
        }
        let word = |at: usize, i: usize| &text[(at + i) % text.len()];
        let find = |same: fn(&str, &str) -> bool| {
            (0..text.len()).find(|&at| {
                (0..words.len()).all(|i| same(word(at, i), &words[i]))
                    && self.cite(at) == cite
            })
        };
        find(|a, b| a == b).or_else(|| find(accents::same))
    }

    /// `n` words; texts and passages continue from word `from`, wrapping.
    pub fn take(&self, from: usize, n: usize, rng: &mut Rng) -> Vec<String> {
        match self {
            Source::Random(pool) => sample(pool, n, rng),
            Source::Funny(chain) => chain.walk(n, rng),
            Source::Ngrams(ngrams) => ngrams.take(n, rng),
            Source::Text(text) | Source::Passages { words: text, .. } => {
                if text.is_empty() {
                    return Vec::new();
                }
                let cycle = text.iter().cycle().skip(from % text.len());
                cycle.take(n).cloned().collect()
            }
        }
    }
}

pub fn sample(pool: &[String], n: usize, rng: &mut Rng) -> Vec<String> {
    if pool.is_empty() {
        return Vec::new();
    }
    (0..n).map(|_| pool[rng.usize(..pool.len())].clone()).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::keyboard::Layout;

    #[test]
    fn typography_folds_to_typeable_ascii() {
        let text = "«Je m’endors» — dit-il… “ok”";
        assert_eq!(normalise(text), "\"Je m'endors\" - dit-il... \"ok\"");
        assert_eq!(split("a\u{a0}b"), ["a", "b"]);
        assert_eq!(split("e\u{301}te\u{301}"), ["été"]);
    }

    fn uncited(words: &[&str]) -> Passage {
        Passage { words: owned(words), cite: None }
    }

    fn cited(words: &[&str], cite: &str) -> Passage {
        Passage { words: owned(words), cite: Some(cite.to_string()) }
    }

    #[test]
    fn modes_are_named_as_the_cli_takes_them() {
        let three = Mode::Ngrams(NonZeroUsize::new(3).unwrap());
        let classics = Mode::Text(Texts::Classics);
        let external = Mode::Text(Texts::External);
        let carrying = [three, classics, external];
        for &mode in Mode::value_variants().iter().chain(&carrying) {
            let name = mode.to_string();
            assert_eq!(Mode::from_str(&name, false), Ok(mode), "{name}");
        }
        assert_eq!(three.to_string(), "ngrams:3");
        assert_eq!(classics.to_string(), "text:classics");
        assert_eq!(external.to_string(), "text:external");
        assert_eq!(Mode::Text(Texts::All).to_string(), "text");
    }

    #[test]
    fn text_takes_which_texts_and_defaults_to_all() {
        let text = |texts| Ok(Mode::Text(texts));
        assert_eq!(Mode::from_str("text", true), text(Texts::All));
        assert_eq!(Mode::from_str("t", true), text(Texts::All));
        for classics in ["text:classics", "text:c", "t:c", "T:Classics"] {
            assert_eq!(Mode::from_str(classics, true), text(Texts::Classics));
        }
        for external in ["text:external", "text:ext", "text:e", "t:e"] {
            assert_eq!(Mode::from_str(external, true), text(Texts::External));
        }
        assert!(Mode::from_str("T:C", false).is_err());
        for bad in ["text:", "text:x", "tc", "classics", "ext", "c", "e"] {
            assert!(Mode::from_str(bad, true).is_err(), "{bad}");
        }
    }

    #[test]
    fn ngrams_take_their_order_and_default_to_letters() {
        let n = |n| Ok(Mode::Ngrams(NonZeroUsize::new(n).unwrap()));
        assert_eq!(Mode::from_str("ngrams", true), n(1));
        assert_eq!(Mode::from_str("ngrams:2", true), n(2));
        assert_eq!(Mode::from_str("N3", true), n(3));
        assert_eq!(Mode::from_str("n:2", true), n(2));
        assert!(Mode::from_str("N3", false).is_err());
        for bad in ["n0", "ngrams:", "ngrams:x", "ngrams2", "nope"] {
            assert!(Mode::from_str(bad, true).is_err(), "{bad}");
        }
    }

    #[test]
    fn modes_answer_to_their_first_letter() {
        for &mode in Mode::value_variants() {
            let letter = &mode.to_string()[..1];
            assert_eq!(Mode::from_str(letter, true), Ok(mode), "{letter}");
        }
    }

    #[test]
    fn clap_parses_ngrams_with_their_order() {
        let arg = Arg::new("mode").long("mode");
        let cmd = Command::new("t").arg(arg.value_parser(ModeParser));
        let parse = |v: &str| {
            let m = cmd.clone().try_get_matches_from(["t", "--mode", v]);
            m.map(|m| *m.get_one::<Mode>("mode").unwrap())
        };
        let two = Mode::Ngrams(NonZeroUsize::new(2).unwrap());
        assert_eq!(parse("ngrams:2").unwrap(), two);
        assert_eq!(parse("n2").unwrap(), two);
        assert_eq!(parse("f").unwrap(), Mode::Funny);
        assert_eq!(parse("t:e").unwrap(), Mode::Text(Texts::External));
        assert!(parse("text:x").is_err());
        assert!(parse("n0").is_err());
    }

    #[test]
    fn mode_errors_list_each_letter() {
        let arg = Arg::new("mode").long("mode").value_parser(ModeParser);
        let cmd = Command::new("t").arg(arg);
        let error = |args: &[&str]| {
            let err = cmd.clone().try_get_matches_from(args).unwrap_err();
            with_letters(err).to_string()
        };
        let listed = "[possible values: words|w, \
                      text[:classics|:external]|t[:c|:e], funny|f, \
                      practice|p, ngrams[:N]|n[N]]";
        for args in [&["t", "--mode"][..], &["t", "--mode", "nope"]] {
            let err = error(args);
            assert!(err.contains(listed), "{err}");
        }
        let other = Arg::new("k").long("k").value_parser(["a", "b"]);
        let cmd = Command::new("t").arg(other);
        let err = cmd.try_get_matches_from(["t", "--k", "c"]).unwrap_err();
        let err = with_letters(err).to_string();
        assert!(err.contains("[possible values: a, b]"), "{err}");
    }

    #[test]
    fn bare_words_lose_case_and_surrounding_punctuation() {
        assert_eq!(bare("«Hello,»").as_deref(), Some("hello"));
        assert_eq!(bare("peut-être.").as_deref(), Some("peut-être"));
        assert_eq!(bare("don't").as_deref(), Some("don't"));
        assert_eq!(bare("I'm").as_deref(), Some("I'm"));
        assert_eq!(bare("Ёлка!").as_deref(), Some("ёлка"));
        assert_eq!((bare("—"), bare("1815,")), (None, None));
    }

    #[test]
    fn unaccented_passages_keep_their_words_in_place() {
        let text = "[[Zoé, Été]]\nOù est l'œuvre?\n\nÀ côté.";
        assert_eq!(
            unaccented(passages(text)),
            [
                cited(&["Ou", "est", "l'oeuvre?"], "Zoé, Été"),
                cited(&["A", "cote."], "Zoé, Été"),
            ]
        );
    }

    #[test]
    fn an_unaccented_list_holds_each_word_once() {
        let list = owned(&["ou", "la", "où", "là", "été"]);
        assert_eq!(unaccented_list(list), ["ou", "la", "ete"]);
    }

    #[test]
    fn bundled_words_without_accents_need_no_fallback_key() {
        let latin = |c: &char| c.is_alphabetic() && !c.is_ascii();
        let cyrillic = |c: &char| Layout::Jcuken.locate(*c).is_some();
        for (name, text) in LANGUAGES.iter().chain(&CLASSICS) {
            let words = stripped(split(text));
            let accented: BTreeSet<char> = words
                .iter()
                .flat_map(|w| w.chars())
                .filter(|c| latin(c) && !cyrillic(c))
                .collect();
            assert!(accented.is_empty(), "{name}: {accented:?}");
        }
    }

    #[test]
    fn plain_passages_keep_their_cites_and_drop_empty_ones() {
        let text = "[[A, B]]\n«Hello,» said I - in 1815!\n\n1815. -\n\n\
                    [[C]]\nPeut-être.";
        assert_eq!(
            plain(passages(text)),
            [
                cited(&["hello", "said", "I", "in"], "A, B"),
                cited(&["peut-être"], "C"),
            ]
        );
    }

    #[test]
    fn passages_split_on_blank_lines() {
        let text = "one two\nthree\n\n\n  \nfour\r\n\r\nfive six\n";
        assert_eq!(
            passages(text),
            [
                uncited(&["one", "two", "three"]),
                uncited(&["four"]),
                uncited(&["five", "six"])
            ]
        );
    }

    #[test]
    fn citations_carry_to_the_next_one() {
        let text = "zero\n[[A, B (1900)]]\none\n\ntwo\n [[ C ]] \n\n\
                    three\n[[]]\nfour\n[[not]] a citation";
        assert_eq!(
            passages(text),
            [
                uncited(&["zero"]),
                cited(&["one"], "A, B (1900)"),
                cited(&["two"], "A, B (1900)"),
                cited(&["three"], "C"),
                uncited(&["four", "[[not]]", "a", "citation"]),
            ]
        );
    }

    #[test]
    fn every_bundled_passage_is_cited() {
        for (name, text) in CLASSICS {
            let passages = passages(text);
            assert!(passages.len() >= 100, "{name} has {}", passages.len());
            let uncited = passages.iter().find(|p| p.cite.is_none());
            assert_eq!(uncited, None, "{name}");
            assert!(LANGUAGES.iter().any(|(l, _)| *l == name));
        }
    }

    #[test]
    fn every_bundled_character_has_a_key() {
        let lists = LANGUAGES.iter().map(|&(name, text)| (name, split(text)));
        let texts = CLASSICS.iter().map(|&(name, text)| {
            (name, passages(text).into_iter().flat_map(|p| p.words).collect())
        });
        // Russian prose quotes the odd Latin name or apostrophe, typed by
        // switching layout, so any bundled layout will do.
        let typeable = |c: char| {
            [Layout::Qwerty, Layout::Jcuken]
                .iter()
                .any(|l| l.locate(c).is_some())
        };
        for (name, words) in lists.chain(texts) {
            let chars: BTreeSet<char> =
                words.iter().flat_map(|w: &String| w.chars()).collect();
            let keyless: String =
                chars.into_iter().filter(|&c| !typeable(c)).collect();
            assert!(keyless.is_empty(), "{name}: {keyless:?}");
        }
    }

    #[test]
    fn user_texts_extend_the_bundled_ones() {
        let dir = std::env::temp_dir()
            .join(format!("oui-texts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("french")).unwrap();
        let b = "[[Moi]]\ndeux\n\ntrois";
        fs::write(dir.join("french/b.txt"), b).unwrap();
        fs::write(dir.join("french/a.txt"), "un").unwrap();
        fs::write(dir.join("french/notes.md"), "ignored").unwrap();
        let bundled = classics("french").len();
        let all = load_passages("french", &dir).unwrap();
        assert_eq!(all.len(), bundled + 3);
        assert_eq!(
            all[bundled..],
            [
                uncited(&["un"]),
                cited(&["deux"], "Moi"),
                cited(&["trois"], "Moi")
            ]
        );
        assert_eq!(load_passages("german", &dir).unwrap().len(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn passages_start_on_a_passage_and_know_its_length() {
        let source = Source::passages(vec![
            uncited(&["a", "b"]),
            cited(&["c", "d", "e"], "Z"),
        ]);
        let mut rng = Rng::with_seed(5);
        for _ in 0..20 {
            let start = source.start(&mut rng);
            assert!(start == 0 || start == 2);
        }
        assert_eq!(
            (source.passage_len(0), source.passage_len(2)),
            (Some(2), Some(3))
        );
        assert_eq!(source.passage_len(1), Some(1), "the rest of its passage");
        assert_eq!(
            (source.passage_len(4), source.passage_len(5)),
            (Some(1), None)
        );
        assert_eq!((source.cite(0), source.cite(2)), (None, Some("Z")));
        assert_eq!((source.cite(1), source.cite(4)), (None, Some("Z")));
        assert_eq!(source.cite(5), None);
        assert_eq!(source.take(2, 4, &mut rng), owned(&["c", "d", "e", "a"]));
    }

    #[test]
    fn tests_start_on_any_passage_of_a_work() {
        let source = Source::passages(vec![
            cited(&["a"], "X"),
            cited(&["b"], "X"),
            uncited(&["c"]),
            uncited(&["d"]),
            cited(&["e"], "Y"),
            cited(&["f"], "Y"),
            cited(&["g"], "X"),
        ]);
        let mut rng = Rng::with_seed(2);
        let starts: BTreeSet<usize> =
            (0..200).map(|_| source.start(&mut rng)).collect();
        assert_eq!(starts, BTreeSet::from_iter(0..7));
        let work = |source: &Source, at| {
            let spans = source.work(at).into_iter().map(|p| (p.start, p.end));
            spans.collect::<Vec<_>>()
        };
        assert_eq!(work(&source, 1), [(0, 1), (1, 2)], "those cited X");
        assert_eq!(work(&source, 2), [(2, 3)], "an uncited one is its own");
        assert_eq!(work(&source, 4), [(4, 5), (5, 6)]);
        assert_eq!(work(&source, 5), [(4, 5), (5, 6)]);
        assert_eq!(work(&source, 6), [(6, 7)], "not the X before Y");
        assert!(work(&source, 7).is_empty());
        assert_eq!(work(&Source::Text(owned(&["a", "b"])), 9), [(0, 2)]);
        assert!(work(&Source::Random(owned(&["a"])), 0).is_empty());
        assert!(source.ordered() && Source::Text(owned(&["a"])).ordered());
        assert!(!Source::Random(owned(&["a"])).ordered());
        assert_eq!(Source::passages(vec![]).start(&mut rng), 0);
    }

    #[test]
    fn a_long_work_is_picked_no_more_often_than_a_short_one() {
        let mut passages = vec![cited(&["y"], "Y")];
        passages.extend((0..9).map(|_| cited(&["x"], "X")));
        let source = Source::passages(passages);
        let mut rng = Rng::with_seed(4);
        let short = (0..2000).filter(|_| source.start(&mut rng) == 0).count();
        assert!((800..1200).contains(&short), "Y started {short} times");
    }

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn every_bundled_language_loads_without_duplicates() {
        for (name, _) in LANGUAGES {
            let words = language(name).unwrap();
            let mut unique = words.clone();
            unique.sort();
            unique.dedup();
            assert!(words.len() >= 1000, "{name} has {} words", words.len());
            assert_eq!(unique.len(), words.len(), "{name} has duplicates");
        }
    }

    #[test]
    fn unknown_language_is_none() {
        assert_eq!(language("klingon"), None);
    }

    #[test]
    fn text_continues_from_offset_and_wraps() {
        let text = Source::Text(owned(&["a", "b", "c"]));
        let mut rng = Rng::with_seed(1);
        assert_eq!(text.take(2, 4, &mut rng), owned(&["c", "a", "b", "c"]));
    }

    #[test]
    fn a_test_is_found_where_it_started_under_its_citation() {
        let source = Source::passages(vec![
            cited(&["a", "b"], "X"),
            uncited(&["a", "b"]),
            cited(&["c", "a"], "Y"),
            cited(&["b", "c"], "Y"),
        ]);
        let find = |cite, words: &[&str]| source.locate(cite, &owned(words));
        assert_eq!(find(Some("X"), &["a", "b"]), Some(0));
        assert_eq!(find(None, &["a", "b"]), Some(2), "uncited, not X");
        assert_eq!(find(Some("Y"), &["a", "b", "c"]), Some(5), "across");
        assert_eq!(find(Some("Y"), &["b", "c", "a"]), Some(6), "wrapping");
        assert_eq!(find(Some("Z"), &["a"]), None, "no such work");
        assert_eq!(find(Some("X"), &["b", "a"]), Some(1), "mid-passage");
        assert_eq!(find(Some("X"), &["b", "b"]), None, "nor such words");
        assert_eq!(find(Some("X"), &[]), None);
        let accented = Source::Text(owned(&["ou", "où", "là"]));
        assert_eq!(accented.locate(None, &owned(&["ou", "la"])), Some(1));
        let twice = Source::Text(owned(&["ou", "la", "où", "là"]));
        assert_eq!(twice.locate(None, &owned(&["où", "là"])), Some(2));
        let text = Source::Text(owned(&["a", "b", "a", "c"]));
        assert_eq!(text.locate(None, &owned(&["a", "c"])), Some(2));
        assert_eq!(text.locate(Some("X"), &owned(&["a"])), None);
        assert_eq!(Source::Random(owned(&["a"])).locate(None, &[]), None);
    }

    #[test]
    fn random_draws_only_from_pool() {
        let pool = owned(&["x", "y"]);
        let mut rng = Rng::with_seed(7);
        let words = Source::Random(pool.clone()).take(0, 50, &mut rng);
        assert_eq!(words.len(), 50);
        assert!(words.iter().all(|w| pool.contains(w)));
    }

    #[test]
    fn empty_sources_yield_nothing() {
        let mut rng = Rng::with_seed(0);
        assert!(Source::Random(Vec::new()).take(0, 5, &mut rng).is_empty());
        assert!(Source::Text(Vec::new()).take(3, 5, &mut rng).is_empty());
    }
}
