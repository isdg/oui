//! A test against the recorded tests like it: what is usual of late, the
//! day so far, the one before it and the best.

use std::ops::RangeInclusive;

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

/// Tests it takes to tell how far they stray.
const FEW: usize = 5;
/// Days before a test's own that its day is set against.
const WEEK: i64 = 7;

/// The mean of some tests and their standard deviation, told of [`FEW`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usual {
    pub mean: f64,
    pub spread: Option<f64>,
}

impl Usual {
    fn of(values: &[f64]) -> Self {
        let n = values.len() as f64;
        let mean = mean(values);
        let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
        let spread =
            (values.len() >= FEW).then(|| (squares / (n - 1.0)).sqrt());
        Usual { mean, spread }
    }

    /// As percentages, of fractions.
    pub fn percent(self) -> Self {
        let Usual { mean, spread } = self;
        Usual { mean: mean * 100.0, spread: spread.map(|s| s * 100.0) }
    }
}

/// The tests of a day so far.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub tests: usize,
    pub wpm: f64,
}

impl Day {
    /// The day with one more test, of `wpm`.
    pub fn and(day: Option<Day>, wpm: f64) -> Day {
        let Day { tests, wpm: mean } = day.unwrap_or(Day { tests: 0, wpm });
        let total = mean * tests as f64 + wpm;
        Day { tests: tests + 1, wpm: total / (tests + 1) as f64 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Versus {
    /// Tests what is usual is told from, at most the `n` asked for.
    pub tests: usize,
    pub wpm: Usual,
    pub accuracy: Usual,
    /// The day's tests before this one, if any.
    pub today: Option<Day>,
    /// The mean WPM of the [`WEEK`] days before.
    pub week: Option<f64>,
    pub previous: Past,
    /// The fastest of all, the latest of a tie.
    pub best: Past,
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// A test ended at `at` against the finished, counted tests of `past` typed
/// as `meta` says, the last `n` of them telling what is usual; `None`
/// without one.
pub fn versus(
    past: &[Past],
    meta: &Meta,
    n: usize,
    at: DateTime<FixedOffset>,
) -> Option<Versus> {
    let like: Vec<&Past> = past
        .iter()
        .filter(|p| p.completed && !p.incognito && !p.retry && p.like(meta))
        .collect();
    let previous = (*like.last()?).clone();
    let best = like.iter().copied().max_by(|a, b| a.wpm.total_cmp(&b.wpm));
    let recent = &like[like.len().saturating_sub(n.max(1))..];
    let usual = |f: fn(&Past) -> f64| {
        Usual::of(&recent.iter().map(|&p| f(p)).collect::<Vec<_>>())
    };
    let before = |days: RangeInclusive<i64>| -> Vec<f64> {
        let on = |p: &&&Past| {
            let day = p.at.map(|t| at.date_naive() - t.date_naive());
            day.is_some_and(|d| days.contains(&d.num_days()))
        };
        like.iter().filter(on).map(|p| p.wpm).collect()
    };
    let (today, week) = (before(0..=0), before(1..=WEEK));
    Some(Versus {
        tests: recent.len(),
        wpm: usual(|p| p.wpm),
        accuracy: usual(|p| p.accuracy),
        today: (!today.is_empty())
            .then(|| Day { tests: today.len(), wpm: mean(&today) }),
        week: (!week.is_empty()).then(|| mean(&week)),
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

    fn at(time: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(time).unwrap()
    }

    #[test]
    fn what_is_usual_takes_a_few_tests_to_tell() {
        let all = [60.0, 70.0, 80.0, 70.0, 70.0].map(|w| past("en", w, T));
        let usual = |n| versus(&all, &meta("en"), n, at(T)).unwrap().wpm;
        assert_eq!(usual(4).spread, None);
        assert_eq!(usual(5).mean, 70.0);
        assert!((usual(5).spread.unwrap() - 50.0_f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn a_day_is_set_against_the_week_before_it() {
        let all = [
            past("en", 10.0, "2026-12-06T23:59:00+01:00"),
            past("en", 50.0, "2026-12-07T00:01:00+01:00"),
            past("en", 60.0, "2026-12-13T23:59:00+01:00"),
            past("en", 70.0, "2026-12-14T00:01:00+01:00"),
            past("en", 80.0, T),
        ];
        let v = versus(&all, &meta("en"), 30, at(T)).unwrap();
        assert_eq!(v.today, Some(Day { tests: 2, wpm: 75.0 }));
        assert_eq!(v.week, Some(55.0));
        assert_eq!(Day::and(v.today, 90.0), Day { tests: 3, wpm: 80.0 });
        assert_eq!(Day::and(None, 90.0), Day { tests: 1, wpm: 90.0 });
        let later = at("2027-02-01T09:00:00+01:00");
        let v = versus(&all, &meta("en"), 30, later).unwrap();
        assert_eq!((v.today, v.week), (None, None));
    }

    #[test]
    fn averages_the_last_n_alike_and_keeps_previous_and_best() {
        let all = [
            past("english", 90.0, "2026-12-01T10:00:00+01:00"),
            past("english", 60.0, T),
            past("french", 99.0, T),
            past("english", 70.0, T),
            past("english", 80.0, T),
        ];
        let v = versus(&all, &meta("english"), 3, at(T)).unwrap();
        assert_eq!(v.tests, 3);
        assert!((v.wpm.mean - 70.0).abs() < 1e-9);
        assert!((v.accuracy.mean - 0.70).abs() < 1e-9);
        assert_eq!(v.previous.wpm, 80.0);
        assert_eq!(v.best.wpm, 90.0);
        assert_eq!(versus(&all, &meta("english"), 10, at(T)).unwrap().tests, 4);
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
        let v = versus(&all, &meta("english"), 10, at(T)).unwrap();
        assert_eq!((v.tests, v.best.wpm, v.previous.wpm), (1, 50.0, 50.0));
        assert_eq!(versus(&all, &meta("russian"), 10, at(T)), None);
        assert_eq!(versus(&[], &meta("english"), 10, at(T)), None);
    }

    #[test]
    fn accents_are_compared_with_accents() {
        let french = |accents| Meta { accents, ..meta("french") };
        let mut kept = past("french", 40.0, T);
        kept.meta.accents = true;
        let all = [kept, past("french", 60.0, T)];
        let best = |accents| {
            versus(&all, &french(accents), 10, at(T))
                .map(|v| (v.tests, v.best.wpm))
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
        let v = versus(&all, &meta("english"), 10, at(T)).unwrap();
        assert_eq!(v.best.at, DateTime::parse_from_rfc3339(T).ok());
    }
}
