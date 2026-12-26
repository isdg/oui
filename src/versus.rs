//! A test against the recorded tests like it: their recent average, the
//! one before it and the best.

use chrono::{DateTime, FixedOffset};

use crate::history::{Meta, Record};

/// What comparing a test needs of a record.
#[derive(Debug, Clone, PartialEq)]
pub struct Past {
    meta: Meta,
    pub at: Option<DateTime<FixedOffset>>,
    pub wpm: f64,
    pub accuracy: f64,
    completed: bool,
    pub incognito: bool,
    retry: bool,
}

impl From<&Record> for Past {
    fn from(r: &Record) -> Self {
        Past {
            meta: r.typed_as(),
            at: DateTime::parse_from_rfc3339(&r.at).ok(),
            wpm: r.wpm,
            accuracy: r.accuracy,
            completed: r.completed,
            incognito: r.incognito(),
            retry: r.retry(),
        }
    }
}

impl Past {
    /// Typed the same way: source, mode, extras, plainness, accents and
    /// layout.
    fn like(&self, meta: &Meta) -> bool {
        fn how(m: &Meta) -> impl PartialEq + '_ {
            let spelled = (m.plain, m.accents);
            (&m.source, &m.mode, &m.with, spelled, &m.layout)
        }
        how(&self.meta) == how(meta)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Versus {
    /// Tests the averages are over, at most the `n` asked for.
    pub tests: usize,
    pub wpm: f64,
    pub accuracy: f64,
    pub previous: Past,
    /// The fastest of all, the latest of a tie.
    pub best: Past,
}

/// The finished, counted tests of `past` typed as `meta` says, the last
/// `n` of them averaged; `None` without one.
pub fn versus(past: &[Past], meta: &Meta, n: usize) -> Option<Versus> {
    let like: Vec<&Past> = past
        .iter()
        .filter(|p| p.completed && !p.incognito && !p.retry && p.like(meta))
        .collect();
    let previous = (*like.last()?).clone();
    let best = like.iter().copied().max_by(|a, b| a.wpm.total_cmp(&b.wpm));
    let recent = &like[like.len().saturating_sub(n.max(1))..];
    let mean = |f: fn(&Past) -> f64| {
        recent.iter().map(|&p| f(p)).sum::<f64>() / recent.len() as f64
    };
    Some(Versus {
        tests: recent.len(),
        wpm: mean(|p| p.wpm),
        accuracy: mean(|p| p.accuracy),
        previous,
        best: best?.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(source: &str) -> Meta {
        Meta {
            source: source.into(),
            mode: "words".into(),
            layout: "qwerty".into(),
            ..Meta::default()
        }
    }

    fn past(source: &str, wpm: f64, at: &str) -> Past {
        Past {
            meta: meta(source),
            at: DateTime::parse_from_rfc3339(at).ok(),
            wpm,
            accuracy: wpm / 100.0,
            completed: true,
            incognito: false,
            retry: false,
        }
    }

    const T: &str = "2026-12-14T13:00:00+01:00";

    #[test]
    fn averages_the_last_n_alike_and_keeps_previous_and_best() {
        let all = [
            past("english", 90.0, "2026-12-01T10:00:00+01:00"),
            past("english", 60.0, T),
            past("french", 99.0, T),
            past("english", 70.0, T),
            past("english", 80.0, T),
        ];
        let v = versus(&all, &meta("english"), 3).unwrap();
        assert_eq!(v.tests, 3);
        assert!((v.wpm - 70.0).abs() < 1e-9);
        assert!((v.accuracy - 0.70).abs() < 1e-9);
        assert_eq!(v.previous.wpm, 80.0);
        assert_eq!(v.best.wpm, 90.0);
        assert_eq!(versus(&all, &meta("english"), 10).unwrap().tests, 4);
    }

    #[test]
    fn cut_short_incognito_retried_and_unlike_tests_do_not_count() {
        let mut short = past("english", 99.0, T);
        short.completed = false;
        let mut hidden = past("english", 98.0, T);
        hidden.incognito = true;
        let mut other = past("english", 97.0, T);
        other.meta.layout = "colemak".into();
        let mut again = past("english", 96.0, T);
        again.retry = true;
        let all = [past("english", 50.0, T), short, hidden, other, again];
        let v = versus(&all, &meta("english"), 10).unwrap();
        assert_eq!((v.tests, v.best.wpm, v.previous.wpm), (1, 50.0, 50.0));
        assert_eq!(versus(&all, &meta("russian"), 10), None);
        assert_eq!(versus(&[], &meta("english"), 10), None);
    }

    #[test]
    fn accents_are_compared_with_accents() {
        let french = |accents| Meta { accents, ..meta("french") };
        let mut kept = past("french", 40.0, T);
        kept.meta.accents = true;
        let all = [kept, past("french", 60.0, T)];
        let best = |accents| {
            versus(&all, &french(accents), 10).map(|v| (v.tests, v.best.wpm))
        };
        assert_eq!(best(true), Some((1, 40.0)));
        assert_eq!(best(false), Some((1, 60.0)));
    }

    #[test]
    fn a_tie_for_best_goes_to_the_latest() {
        let all = [
            past("english", 80.0, "2026-12-01T10:00:00+01:00"),
            past("english", 80.0, T),
        ];
        let v = versus(&all, &meta("english"), 10).unwrap();
        assert_eq!(v.best.at, DateTime::parse_from_rfc3339(T).ok());
    }
}
