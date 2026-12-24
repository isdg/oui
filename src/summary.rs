//! `oui stat`: the recorded tests as plain text in the shape of `plc stat`
//! -- a stats block, WPM per test or per period and the recent texts, then
//! on request heatmaps and rankings, and the fingers, rows and hand moves.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use clap::ValueEnum;

use crate::fingering::{Fingering, Mark, Marked};
use crate::geometry::{self, Finger, Geometry};
use crate::history::{Meta, Record};
use crate::keyboard::{self, Key, Layout, Measure, Theme};
use crate::plot::{self, Ink};
use crate::practice::Target;
use crate::reads::{self, ReadRecord, PASS};
use crate::stats::{self, Report, Tally, CHARS_PER_WORD};
use crate::ui::{results, show};

/// Widest the per-test plot grows before neighbouring tests are averaged.
const PLOT_COLS: usize = 70;
const PLOT_ROWS: usize = 8;
/// A ribbon's window reaches 1/N of the values either side, 2 at least.
const RIBBON_SPAN: usize = 40;
/// The dim grey a ribbon's band is drawn in.
const BAND_COLOUR: u8 = 239;
/// Widest a line of practice words grows.
const WORDS_WIDTH: usize = 80;
/// Columns each ranking takes when printed side by side.
const RANKING_WIDTH: usize = 24;
/// Cited tests listed under the plot, most recent first.
const RECENT_TEXTS: usize = 10;
/// Same-finger bigrams listed under the geometry tables.
const SAME_FINGER_TOP: usize = 8;
const FINGERS_LEGEND: &str = "1–4 L pinky to index   7–0 R index to pinky   \
                              ≈ move as one   ? unresolved";

/// Calendar periods `oui stat --by` groups tests into.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Day,
    /// ISO weeks, Monday first.
    Week,
    Month,
}

impl Period {
    fn name(self) -> &'static str {
        match self {
            Period::Day => "day",
            Period::Week => "week",
            Period::Month => "month",
        }
    }

    /// The period an RFC 3339 time falls in, in the zone it was recorded in.
    fn key(self, at: &str) -> Option<String> {
        let time = chrono::DateTime::parse_from_rfc3339(at).ok()?;
        let format = match self {
            Period::Day => "%Y-%m-%d",
            Period::Week => "%G-W%V",
            Period::Month => "%Y-%m",
        };
        Some(time.format(format).to_string())
    }
}

/// How `oui stat --plot` draws WPM over time.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Plot {
    /// A stepped line of box-drawing characters.
    #[default]
    Steps,
    /// A braille line: four times the rows and twice the columns.
    Dots,
    /// In braille, the rolling median over the middle half of the tests
    /// around it.
    Ribbon,
}

/// Tests `oui stat` leaves out unless asked, by why: flagged incognito, of
/// a text typed again, or stopped before the end, whose keys tell of a run abandoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeftOut {
    pub incognito: usize,
    pub retried: usize,
    pub stopped: usize,
}

impl LeftOut {
    /// Why `r` is left out, as a count of one, if it is.
    pub fn test(r: &Record) -> Self {
        let none = LeftOut::default();
        match (r.incognito(), r.retry(), r.completed) {
            (true, _, _) => LeftOut { incognito: 1, ..none },
            (_, true, _) => LeftOut { retried: 1, ..none },
            (_, _, false) => LeftOut { stopped: 1, ..none },
            (_, _, true) => none,
        }
    }

    /// As [`LeftOut::test`], of a reading test.
    pub fn read(r: &ReadRecord) -> Self {
        LeftOut { incognito: usize::from(r.incognito()), ..LeftOut::default() }
    }

    pub fn total(self) -> usize {
        self.incognito + self.retried + self.stopped
    }

    /// "12 incognito, 3 stopped left out", or `None` if nothing was.
    pub fn note(self) -> Option<String> {
        let counts = [
            (self.incognito, "incognito"),
            (self.retried, "retried"),
            (self.stopped, "stopped"),
        ];
        let named: Vec<String> = counts
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, why)| format!("{n} {why}"))
            .collect();
        (!named.is_empty()).then(|| format!("{} left out", named.join(", ")))
    }
}

impl std::ops::AddAssign for LeftOut {
    fn add_assign(&mut self, other: Self) {
        self.incognito += other.incognito;
        self.retried += other.retried;
        self.stopped += other.stopped;
    }
}

/// What `oui stat` shows beyond the summary, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct View {
    /// The keyboard keys are placed on.
    pub layout: Layout,
    /// Tints the heatmaps with ANSI.
    pub colour: bool,
    /// The background the tints are for.
    pub theme: Theme,
    /// Adds a table of periods and plots WPM per period, not per test.
    pub by: Option<Period>,
    /// How WPM over time is drawn.
    pub plot: Plot,
    /// Counts every test, those [`LeftOut`] names too.
    pub all: bool,
    /// The tests kept out of the records, to say so.
    pub left_out: LeftOut,
    /// Adds the heatmaps and the key and bigram rankings.
    pub detailed: bool,
    /// Adds the fingers, rows and hand moves.
    pub geometry: bool,
}

/// The summary of `records` up to the recent texts, which list `typed`,
/// left-out tests marked; then what `view` adds.
pub fn render(records: &[Record], typed: &[Record], view: &View) -> String {
    let reports: Vec<Report> = records.iter().map(Record::report).collect();
    let all = stats::combine(&reports);
    let wpms: Vec<f64> =
        records.iter().filter(|r| r.completed).map(|r| r.wpm).collect();

    let mut out = String::new();
    out.push_str("\n     ── History ─────────────────────────\n");
    let stopped = (wpms.len() < records.len())
        .then(|| format!("{} completed", wpms.len()));
    let notes: Vec<String> =
        stopped.into_iter().chain(view.left_out.note()).collect();
    let notes = match notes.is_empty() {
        true => String::new(),
        false => format!("   ({})", notes.join(", ")),
    };
    let _ = writeln!(out, "     Tests        : {}{notes}", records.len());
    if let (Some(first), Some(last)) = (records.first(), records.last()) {
        let (first, last) = (day(&first.at), day(&last.at));
        let _ = writeln!(out, "     First / last : {first} / {last}");
    }
    let _ = writeln!(out, "     Time typing  : {}", hms(all.elapsed));
    if !wpms.is_empty() {
        let recent = &wpms[wpms.len().saturating_sub(10)..];
        let (mean, recent) = (mean(&wpms), mean(recent));
        let best = wpms.iter().copied().fold(0.0, f64::max);
        let _ = writeln!(
            out,
            "     WPM          : {mean:.0} mean · {best:.0} best · \
             {recent:.0} last 10"
        );
        let cpm = [mean, best, recent].map(|wpm| wpm * CHARS_PER_WORD);
        let _ = writeln!(
            out,
            "     CPM          : {:.0} mean · {:.0} best · {:.0} last 10",
            cpm[0], cpm[1], cpm[2]
        );
    }
    let _ = writeln!(
        out,
        "     Accuracy     : {:.1}%  ({}/{} keys)",
        all.accuracy * 100.0,
        all.hits,
        all.keystrokes
    );
    if let Some(rhythm) = results::rhythm(&all.rhythm) {
        let _ = writeln!(out, "     Rhythm       : {rhythm}");
    }

    let raws: Vec<f64> =
        records.iter().filter(|r| r.completed).map(|r| r.raw_wpm).collect();
    let averages = plot::Averages { avg: mean(&wpms), raw: mean(&raws) };
    match view.by {
        None => {
            let modes: Vec<Vec<&str>> = records
                .iter()
                .filter(|r| r.completed)
                .map(|r| vec![shown(&r.meta)])
                .collect();
            let modes = view.colour.then_some(modes.as_slice());
            let title = "per completed test";
            out.push_str(&wpm_plot(title, &wpms, averages, modes, view.plot));
        }
        Some(period) => {
            let groups = group(records, period);
            out.push_str(&period_table(&groups, period));
            let (means, modes): (Vec<f64>, Vec<Vec<&str>>) = groups
                .iter()
                .filter_map(|(_, g)| Some((completed_mean(g)?, modes(g))))
                .unzip();
            let modes = view.colour.then_some(modes.as_slice());
            let title = format!("mean per {}", period.name());
            out.push_str(&wpm_plot(&title, &means, averages, modes, view.plot));
        }
    }
    out.push_str(&recent_texts(typed));
    if view.detailed {
        out.push_str(&details(&all, view));
    }
    if view.geometry {
        out.push_str(&geometry_tables(&all, view.layout));
        out.push_str(&fingering(records, view.layout));
    }
    out
}

/// Both heatmaps, then the key and bigram rankings side by side.
fn details(all: &Report, view: &View) -> String {
    let mut out = String::new();
    let theme = view.colour.then_some(view.theme);
    for measure in [Measure::Errors, Measure::Speed] {
        out.push('\n');
        for line in heatmap(all, view.layout, measure, theme) {
            let _ = writeln!(out, "{}", line.trim_end());
        }
    }
    out.push('\n');
    let rankings = [
        results::worst_keys(all),
        results::error_bigrams(all),
        results::slow_bigrams(all),
        results::top_typos(all),
    ];
    for line in side_by_side(&rankings, RANKING_WIDTH) {
        let _ = writeln!(out, "{}", format!("     {line}").trim_end());
    }
    out
}

/// What the latest text-mode tests typed, by their citations; empty when
/// no test was cited.
fn recent_texts(records: &[Record]) -> String {
    let cited = records.iter().rev().filter_map(|r| {
        let cite = r.meta.cite.as_deref()?;
        let marks = [
            (r.incognito(), "incognito"),
            (r.retry(), "retry"),
            (!r.completed, "stopped"),
        ];
        let marks: Vec<&str> =
            marks.iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
        let marks = match marks.is_empty() {
            true => String::new(),
            false => format!("  ({})", marks.join(", ")),
        };
        Some(format!(
            "     {}  {:>4.0} wpm  {:>5.1}%  {cite}{marks}",
            day(&r.at),
            r.wpm,
            r.accuracy * 100.0
        ))
    });
    let lines: Vec<String> = cited.take(RECENT_TEXTS).collect();
    if lines.is_empty() {
        return String::new();
    }
    let mut out = format!("\n     {}\n", results::rule("Recent texts", 41));
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    out
}

/// Mean latency, its spread, and the spread as a share of the mean.
fn geometry_tables(r: &Report, layout: Layout) -> String {
    let g = Geometry::new(layout, r);
    let named = |name: &str, t: &Tally| (name.to_string(), *t);
    let fingers: Vec<_> =
        g.fingers.iter().map(|(f, t)| named(f.name(), t)).collect();
    let rows: Vec<_> =
        g.rows.iter().map(|(row, t)| named(row.name(), t)).collect();
    let moves: Vec<_> =
        g.transitions.iter().map(|(m, t)| named(m.name(), t)).collect();
    let pairs = attempts(&moves);
    let same_finger: Vec<_> = g
        .costly_same_finger(SAME_FINGER_TOP)
        .into_iter()
        .map(|((a, b), t)| (format!("{}{}", show(a), show(b)), t))
        .collect();
    let mut out =
        tally_table("Fingers", "Finger", "Keys", &fingers, attempts(&fingers));
    out.push_str(&tally_table("Rows", "Row", "Keys", &rows, attempts(&rows)));
    out.push_str(&tally_table("Hand moves", "Move", "Pairs", &moves, pairs));
    let title = "Same-finger bigrams";
    out.push_str(&tally_table(title, "Bigram", "Pairs", &same_finger, pairs));
    out
}

/// The fingering each layout's tests show, for those with enough of them.
fn fingering(records: &[Record], layout: Layout) -> String {
    let infer = |&l: &Layout| {
        let tests = records.iter().filter(|r| r.meta.layout == l.name());
        let logs: Vec<_> = tests.map(Record::log).collect();
        Some((l, Fingering::infer(l, logs.iter().map(Vec::as_slice))?))
    };
    let yours: Vec<_> =
        Layout::value_variants().iter().filter_map(infer).collect();
    fingering_boards(layout, &yours)
}

/// The standard fingering on `layout`, then each inferred one with the
/// pairs behind its marks; the number row only where one is marked.
fn fingering_boards(layout: Layout, yours: &[(Layout, Fingering)]) -> String {
    let marked = yours.iter().flat_map(|(_, f)| f.marks.keys());
    let number =
        marked.into_iter().any(|k| matches!(k, Key::At { row: 0, .. }));
    let board = |title: &str, layout, marks: &BTreeMap<Key, Marked>| {
        let mut out = format!("\n          fingers — {title}\n\n");
        let rows = keyboard::board(layout, |k| symbol(k, marks));
        for row in &rows[usize::from(!number)..] {
            let _ = writeln!(out, "     {row}");
        }
        out
    };
    let mut out = board("standard", layout, &BTreeMap::new());
    let _ = writeln!(out, "\n     {FINGERS_LEGEND}");
    for (layout, fingering) in yours {
        let median = millis(fingering.baseline);
        let title = format!("yours ({}), median {median} ms", layout.name());
        out.push_str(&board(&title, *layout, &fingering.marks));
        out.push('\n');
        let label = |k| layout.char_at(k).unwrap_or(' ');
        for (&key, marked) in &fingering.marks {
            let pairs: Vec<String> = marked
                .evidence
                .iter()
                .map(|p| {
                    let (a, b) = (label(p.keys.0), label(p.keys.1));
                    format!("{a}{b} {} ms ×{}", millis(p.median), p.count)
                })
                .collect();
            let name = label(key).to_uppercase();
            let mark = symbol(key, &fingering.marks);
            let line = format!("     {name}{mark}  {}", pairs.join(" · "));
            let _ = writeln!(out, "{}", line.trim_end());
        }
    }
    out
}

/// A key's finger as typing courses number them, or its mark.
fn symbol(key: Key, marks: &BTreeMap<Key, Marked>) -> char {
    let digit = |finger| match finger {
        Finger::LeftPinky => '1',
        Finger::LeftRing => '2',
        Finger::LeftMiddle => '3',
        Finger::LeftIndex => '4',
        Finger::RightIndex => '7',
        Finger::RightMiddle => '8',
        Finger::RightRing => '9',
        Finger::RightPinky => '0',
        Finger::Thumb => ' ',
    };
    match marks.get(&key).map(|m| m.mark) {
        Some(Mark::Moved(finger)) => digit(finger),
        Some(Mark::AsOne) => '≈',
        Some(Mark::Unsure) => '?',
        None => geometry::finger(key).map_or(' ', digit),
    }
}

/// The bigrams `--practice` targets in `language`, then the words it draws.
pub fn practice(
    language: &str,
    targets: &[Target],
    words: &[String],
) -> String {
    let title = format!("Practice · {language}");
    let mut out = format!("\n     {}\n", results::rule(&title, 41));
    let _ = writeln!(
        out,
        "     {:<12}{:>6}{:>7}{:>8}{:>8}",
        "Bigram", "Pairs", "Miss", "Mean", "Cost"
    );
    for t in targets {
        let (a, b) = t.bigram;
        let miss = 100.0 * t.tally.miss_rate();
        let mean = t.tally.mean_latency().map_or_else(
            || "—".to_string(),
            |d| format!("{} ms", d.as_millis()),
        );
        let cost = format!("{:.1} s", t.cost.as_secs_f64());
        let _ = writeln!(
            out,
            "     {:<12}{:>6}{miss:>6.1}%{mean:>8}{cost:>8}",
            format!("{}{}", show(a), show(b)),
            t.tally.attempts()
        );
    }
    out.push('\n');
    let mut line = String::from("    ");
    for word in words {
        if line.chars().count() + 1 + word.chars().count() > WORDS_WIDTH {
            let _ = writeln!(out, "{line}");
            line = String::from("    ");
        }
        line.push(' ');
        line.push_str(word);
    }
    if !words.is_empty() {
        let _ = writeln!(out, "{line}");
    }
    out
}

fn attempts(rows: &[(String, Tally)]) -> u32 {
    rows.iter().map(|(_, t)| t.attempts()).sum()
}

/// Tallies as rows of attempts, their share of `total`, miss rate and mean
/// latency.
fn tally_table(
    title: &str,
    label: &str,
    unit: &str,
    rows: &[(String, Tally)],
    total: u32,
) -> String {
    let mut out = format!("\n     {}\n", results::rule(title, 41));
    let _ = writeln!(
        out,
        "     {label:<12}{unit:>6}{:>8}{:>7}{:>8}",
        "Share", "Miss", "Mean"
    );
    if rows.is_empty() {
        out.push_str("     (none)\n");
    }
    for (name, t) in rows {
        let share = 100.0 * f64::from(t.attempts()) / f64::from(total.max(1));
        let miss = 100.0 * t.miss_rate();
        let mean = t.mean_latency().map_or_else(
            || "—".to_string(),
            |d| format!("{} ms", d.as_millis()),
        );
        let _ = writeln!(
            out,
            "     {name:<12}{:>6}{share:>7.1}%{miss:>6.1}%{mean:>8}",
            t.attempts()
        );
    }
    out
}

/// Tests by period, oldest first; records with an unreadable time are left
/// out, since they belong to no period.
fn group(records: &[Record], period: Period) -> Vec<(String, Vec<&Record>)> {
    let mut groups: BTreeMap<String, Vec<&Record>> = BTreeMap::new();
    for record in records {
        if let Some(key) = period.key(&record.at) {
            groups.entry(key).or_default().push(record);
        }
    }
    groups.into_iter().collect()
}

fn period_table(groups: &[(String, Vec<&Record>)], period: Period) -> String {
    let mut out = format!("\n     ── By {} ", period.name());
    out.push_str(&"─".repeat(40 - out.chars().count().min(40) + 5));
    out.push('\n');
    let name = capitalise(period.name());
    let _ =
        writeln!(out, "     {name:<10}  Tests      Time   WPM  Best  Accuracy");
    for (key, records) in groups {
        let ms: u64 = records.iter().map(|r| r.elapsed_ms).sum();
        let time = hms(Duration::from_millis(ms));
        let wpms: Vec<f64> = completed(records).collect();
        let (wpm, best) = match wpms.is_empty() {
            true => ("—".to_string(), "—".to_string()),
            false => {
                let best = wpms.iter().copied().fold(0.0, f64::max);
                (format!("{:.0}", mean(&wpms)), format!("{best:.0}"))
            }
        };
        let keys = records.iter().flat_map(|r| &r.keys);
        let (hits, total) =
            keys.fold((0, 0), |(h, t), k| (h + usize::from(k.1 == k.2), t + 1));
        let accuracy = 100.0 * hits as f64 / total.max(1) as f64;
        let _ = writeln!(
            out,
            "     {key:<10}  {:>5}  {time:>8}  {wpm:>4}  {best:>4}  {accuracy:>7.1}%",
            records.len()
        );
    }
    out
}

/// The reading tests: how well they were taken in, then the speed of
/// those that count, per text and kind of text; nothing without tests,
/// unless some were `left_out`.
pub fn reading(records: &[ReadRecord], left_out: LeftOut) -> String {
    const HEADER: &str = "\n     ── Reading ─────────────────────────\n";
    let note = left_out.note();
    if records.is_empty() {
        return match note {
            None => String::new(),
            Some(n) => format!("{HEADER}     Tests        : 0   ({n})\n"),
        };
    }
    let add = |(a, b): (usize, usize), (c, d)| (a + c, b + d);
    let sum = |of: fn(&ReadRecord) -> (usize, usize)| {
        records.iter().map(of).fold((0, 0), add)
    };
    let (right, asked) = sum(ReadRecord::right);
    let (hits, old) = sum(ReadRecord::hits);
    let (alarms, new) = sum(ReadRecord::false_alarms);
    let counting = records.iter().filter(|r| r.counts()).count();
    let ms: u64 = records.iter().map(|r| r.elapsed_ms).sum();

    let mut out = HEADER.to_string();
    let _ = writeln!(
        out,
        "     Tests        : {}   ({counting} count, at {:.0}% right{})",
        records.len(),
        PASS * 100.0,
        note.map_or_else(String::new, |n| format!(", {n}"))
    );
    let time = hms(Duration::from_millis(ms));
    let _ = writeln!(out, "     Time reading : {time}");
    let _ = writeln!(
        out,
        "     Recognised   : {}  ({right}/{asked}) · hits {hits}/{old} · \
         false alarms {alarms}/{new}",
        percent(right, asked)
    );
    out.push_str(
        "\n     Text                      Tests  Count   WPM  Words/min  \
         Recognised\n",
    );
    let mut texts: Vec<(String, Vec<&ReadRecord>)> = Vec::new();
    for record in records {
        let kind = match (record.pace, record.continuous) {
            (Some(_), _) => match record.view.unwrap_or_default() {
                reads::View::Slide => "slide",
                reads::View::Blink => "blink",
            },
            (None, true) => "running",
            (None, false) => "excerpts",
        };
        let text = format!("{} · {kind}", record.source);
        match texts.iter_mut().find(|(name, _)| *name == text) {
            Some((_, of)) => of.push(record),
            None => texts.push((text, vec![record])),
        }
    }
    for (text, of) in texts {
        let counting = || of.iter().filter(|r| r.counts());
        let rate = |rate: fn(&ReadRecord) -> f64| {
            let rates: Vec<f64> = counting().map(|r| rate(r)).collect();
            median(rates).map_or("—".to_string(), |r| format!("{r:.0}"))
        };
        let (wpm, words) = (rate(|r| r.wpm), rate(ReadRecord::words_a_minute));
        let (right, asked) = of.iter().map(|r| r.right()).fold((0, 0), add);
        let _ = writeln!(
            out,
            "     {text:<24}  {:>5}  {:>5}  {wpm:>4}  {words:>9}  {:>10}",
            of.len(),
            counting().count(),
            percent(right, asked)
        );
    }
    out
}

fn percent(part: usize, whole: usize) -> String {
    match whole {
        0 => "—".to_string(),
        whole => format!("{:.0}%", 100.0 * part as f64 / whole as f64),
    }
}

/// The middle value, or the mean of the middle two.
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    match values.len() % 2 {
        _ if values.is_empty() => None,
        0 => Some((values[mid - 1] + values[mid]) / 2.0),
        _ => Some(values[mid]),
    }
}

fn completed<'a>(records: &'a [&Record]) -> impl Iterator<Item = f64> + 'a {
    records.iter().filter(|r| r.completed).map(|r| r.wpm)
}

fn modes<'a>(records: &[&'a Record]) -> Vec<&'a str> {
    let completed = records.iter().filter(|r| r.completed);
    completed.map(|r| shown(&r.meta)).collect()
}

fn completed_mean(records: &[&Record]) -> Option<f64> {
    let wpms: Vec<f64> = completed(records).collect();
    (!wpms.is_empty()).then(|| mean(&wpms))
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The WPM trend, with the same scale in CPM down its right side and the
/// `averages` of the tests behind it marked and named in a key; with
/// `modes`, the tests behind each value, every column is drawn in the
/// colour of the mode most of its tests were in.
fn wpm_plot(
    title: &str,
    wpms: &[f64],
    averages: plot::Averages,
    modes: Option<&[Vec<&str>]>,
    style: Plot,
) -> String {
    let half = (wpms.len() / RIBBON_SPAN).max(2);
    let title = match style {
        Plot::Ribbon => {
            format!("{title} · median and middle half of {}", 2 * half + 1)
        }
        _ => title.to_string(),
    };
    let mut out = format!("\n          wpm · cpm at right — {title}\n\n");
    if wpms.is_empty() {
        out.push_str("          (no data)\n");
        return out;
    }
    let chart = match style {
        Plot::Steps => steps(wpms, averages, modes),
        Plot::Dots => dots(wpms, averages, modes),
        Plot::Ribbon => ribbon(wpms, averages, modes, half),
    };
    let rows = chart.lines.iter().zip(chart.ticks);
    for (row, (line, wpm)) in rows.enumerate() {
        let ticked = row == chart.marks.tick;
        let line = match ticked {
            true => &line.replacen(['┼', '┤'], "┿", 1),
            false => line,
        };
        let sep = match row {
            _ if ticked => '┿',
            0 => '┼',
            PLOT_ROWS => '┘',
            _ => '├',
        };
        let cpm = wpm * CHARS_PER_WORD as u64;
        let _ = writeln!(out, "     {line}{sep} {cpm}");
    }
    let axis = plot::axis(chart.label + 2, chart.cols, chart.per_col);
    let _ = writeln!(out, "{}", format!("     {axis}").trim_end());
    let mut seen: Vec<&str> = Vec::new();
    for mode in chart.shown {
        if !seen.contains(&mode) {
            seen.push(mode);
        }
    }
    let key = |m: &&str| {
        plot::tint(&format!("● {m}"), 0, &[Some(Ink::Colour(mode_colour(m)))])
    };
    let mut keys: Vec<String> = seen.iter().map(key).collect();
    for (glyph, name) in [chart.stroke, '┿'].iter().zip(chart.marks.names()) {
        let key = format!("{glyph} {name}");
        keys.push(match modes {
            Some(_) => plot::tint(&key, 0, &vec![Some(Ink::Dim); key.len()]),
            None => key,
        });
    }
    let indent = " ".repeat(chart.label + 7);
    let _ = writeln!(out, "\n{indent}{}", keys.join("   "));
    out
}

/// A plot's framed rows and what goes around them.
struct Chart<'a> {
    /// The plotted rows, then the bottom rule.
    lines: Vec<String>,
    /// The WPM each of `lines` is labelled with.
    ticks: Vec<u64>,
    /// Where the averages go on `lines`.
    marks: plot::Marks,
    /// What the average's line is drawn with.
    stroke: char,
    /// Width of the labels left of the plot.
    label: usize,
    cols: usize,
    /// Values each column stands for.
    per_col: f64,
    /// The mode each column is drawn in, when coloured.
    shown: Vec<&'a str>,
}

/// The mode most tests were in behind each column, when `modes` are
/// split into `points` as `plot::resample` splits values, `per` a column.
fn dominant_per<'a>(
    modes: Option<&[Vec<&'a str>]>,
    points: usize,
    per: usize,
) -> Vec<&'a str> {
    let Some(modes) = modes else { return Vec::new() };
    let points: Vec<_> = plot::buckets(modes.len(), points).collect();
    let column = |c: &[std::ops::Range<usize>]| {
        dominant(&modes[c[0].start..c[c.len() - 1].end].concat())
    };
    points.chunks(per).map(column).collect()
}

fn steps<'a>(
    wpms: &[f64],
    averages: plot::Averages,
    modes: Option<&[Vec<&'a str>]>,
) -> Chart<'a> {
    let samples = plot::resample(wpms, PLOT_COLS);
    let values: Vec<u64> = samples.iter().map(|v| v.round() as u64).collect();
    let max = values.iter().copied().max().unwrap_or(0);
    // From the slowest value's ten, not zero: a trend spans a few WPM.
    let lo = values.iter().copied().min().unwrap_or(0) / 10 * 10;
    let fmt = |v: u64| v.to_string();
    let label = max.max(lo + 1).to_string().len().max(lo.to_string().len());
    let shown = dominant_per(modes, PLOT_COLS, 1);
    let ticks = plot::ticks(lo, max, PLOT_ROWS);
    let avg = averages.avg.round() as u64;
    let marks = averages.place(plot::line_row(avg, lo, max, PLOT_ROWS), &ticks);
    let stroke = if modes.is_some() { '─' } else { plot::DASH };
    let draw = |line: &str, average: bool| {
        let (axis, cells) = line.split_at(label + 1 + '┤'.len_utf8());
        if modes.is_none() {
            let dashed = average.then(|| plot::dashed(cells));
            return format!("{axis}{}", dashed.as_deref().unwrap_or(cells));
        }
        let ink = |(c, mode): (char, &&str)| match c {
            ' ' if average => (stroke, Some(Ink::Dim)),
            _ => (c, Some(Ink::Colour(mode_colour(mode)))),
        };
        let (cells, inks): (String, Vec<_>) =
            cells.chars().zip(&shown).map(ink).unzip();
        format!("{axis}{}", plot::tint(&cells, 0, &inks))
    };
    let lines = plot::line_chart_from(lo, max, PLOT_ROWS, &values, &fmt);
    let lines = lines.iter().enumerate().map(|(row, line)| match row {
        PLOT_ROWS => line.clone(),
        _ => draw(line, row == marks.line),
    });
    Chart {
        lines: lines.collect(),
        ticks,
        marks,
        stroke,
        label,
        cols: values.len(),
        per_col: wpms.len() as f64 / values.len() as f64,
        shown,
    }
}

/// The trend as a braille line, two values to a column.
fn dots<'a>(
    wpms: &[f64],
    averages: plot::Averages,
    modes: Option<&[Vec<&'a str>]>,
) -> Chart<'a> {
    let points = plot::resample(wpms, PLOT_COLS * 2);
    let (lo, step) = plot::scale(least(&points), most(&points), PLOT_ROWS);
    let ys: Vec<usize> =
        points.iter().map(|&v| plot::dot(v, lo, step, PLOT_ROWS)).collect();
    let mut canvas = plot::Canvas::new(points.len(), PLOT_ROWS);
    canvas.trace(&ys);
    braille(&canvas, (lo, step), wpms.len(), averages, modes)
}

/// The rolling median of `half` values either side, in braille over a
/// band from the lower quartile to the upper.
fn ribbon<'a>(
    wpms: &[f64],
    averages: plot::Averages,
    modes: Option<&[Vec<&'a str>]>,
    half: usize,
) -> Chart<'a> {
    let spread = plot::spread(wpms, PLOT_COLS * 2, half);
    let low: Vec<f64> = spread.iter().map(|q| q[0]).collect();
    let high: Vec<f64> = spread.iter().map(|q| q[2]).collect();
    let (lo, step) = plot::scale(least(&low), most(&high), PLOT_ROWS);
    let y = |v: f64| plot::dot(v, lo, step, PLOT_ROWS);
    let mut canvas = plot::Canvas::new(spread.len(), PLOT_ROWS);
    for (x, &[low, _, high]) in spread.iter().enumerate() {
        canvas.fill(x, y(low), y(high));
    }
    let median: Vec<usize> = spread.iter().map(|q| y(q[1])).collect();
    canvas.trace(&median);
    braille(&canvas, (lo, step), wpms.len(), averages, modes)
}

/// `canvas`, two of the points `n` values were resampled to a column,
/// framed on the scale `(lo, step)`. In colour its line takes the modes
/// and its band stays grey; without, the line is cut out of the band.
fn braille<'a>(
    canvas: &plot::Canvas,
    (lo, step): (u64, u64),
    n: usize,
    averages: plot::Averages,
    modes: Option<&[Vec<&'a str>]>,
) -> Chart<'a> {
    let (cols, points) = (canvas.cols(), n.min(PLOT_COLS * 2));
    let shown = dominant_per(modes, points, 2);
    let top = PLOT_ROWS as u64;
    let mut ticks: Vec<u64> = (0..top).map(|r| lo + step * (top - r)).collect();
    ticks.push(lo);
    let line = plot::dot_row(averages.avg, lo, step, PLOT_ROWS);
    let marks = averages.place(line, &ticks);
    let stroke = match modes {
        Some(_) => plot::level(plot::dot(averages.avg, lo, step, PLOT_ROWS)),
        None => plot::DASH,
    };
    let draw = |(i, (row, line)): (usize, (String, Vec<bool>))| {
        let average = i == marks.line;
        if modes.is_none() {
            return if average { plot::dashed(&row) } else { row };
        }
        let ink = |((c, &hot), mode): ((char, &bool), &&str)| match c {
            _ if hot => (c, Some(Ink::Colour(mode_colour(mode)))),
            ' ' if average => (stroke, Some(Ink::Dim)),
            _ => (c, Some(Ink::Colour(BAND_COLOUR))),
        };
        let cells = row.chars().zip(&line).zip(&shown);
        let (cells, inks): (String, Vec<_>) = cells.map(ink).unzip();
        plot::tint(&cells, 0, &inks)
    };
    let rows = canvas.render(modes.is_none());
    let rows = rows.into_iter().enumerate().map(draw);
    let label = ticks[0].to_string().len();
    let fmt = |v: u64| v.to_string();
    Chart {
        lines: plot::frame(&ticks, rows.collect(), cols, label, &fmt),
        ticks,
        marks,
        stroke,
        label,
        cols,
        per_col: 2.0 * n as f64 / points as f64,
        shown,
    }
}

fn least(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::INFINITY, f64::min)
}

fn most(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// The mode most of `modes` are in; ties go to the earliest.
fn dominant<'a>(modes: &[&'a str]) -> &'a str {
    let count = |m: &&str| modes.iter().filter(|n| *n == m).count();
    let mut best = "";
    let mut most = 0;
    for mode in modes {
        let n = count(mode);
        if n > most {
            (best, most) = (mode, n);
        }
    }
    best
}

/// The kind a recorded test is shown as: `text` for passages of any
/// texts, `practice` for the drills that came before it, else its mode.
fn shown(meta: &Meta) -> &str {
    if meta.drill {
        return "practice";
    }
    match meta.mode.as_str() {
        // What `text:classics` and `text:external` were recorded as before.
        "classics" | "ext" | "feed" => "text",
        m if m.starts_with("text:") => "text",
        m => m,
    }
}

/// A muted ANSI 256 colour per kind of test, so no mode outshouts another.
fn mode_colour(mode: &str) -> u8 {
    match mode {
        "words" => 66,
        "text" => 101,
        "funny" => 138,
        "practice" => 103,
        "file" => 65,
        m if m.starts_with("ngrams:") => 144,
        _ => 243,
    }
}

fn heatmap(
    r: &Report,
    layout: Layout,
    measure: Measure,
    colour: Option<Theme>,
) -> Vec<String> {
    let heat = keyboard::heat(layout, &r.keys);
    let tiles = keyboard::tiles(layout, &heat, measure);
    let (rows, legend) = if let Some(theme) = colour {
        let legend = keyboard::ansi(&[(0, keyboard::legend(measure))], theme);
        (keyboard::ansi(&tiles, theme), legend.concat())
    } else {
        (keyboard::plain(&tiles), keyboard::plain_legend(measure))
    };
    let mut out =
        vec![format!("          keyboard — {}", measure.name()), String::new()];
    out.extend(rows.into_iter().map(|row| format!("     {row}")));
    out.push(String::new());
    out.push(format!("     {legend}"));
    out
}

/// Text blocks laid out as columns `width` wide, row by row.
fn side_by_side(blocks: &[Vec<String>], width: usize) -> Vec<String> {
    let rows = blocks.iter().map(Vec::len).max().unwrap_or(0);
    let cell = |block: &Vec<String>, row: usize| {
        let text = block.get(row).map_or("", String::as_str);
        let pad = width.saturating_sub(text.chars().count());
        format!("{text}{}", " ".repeat(pad))
    };
    let line = |row| blocks.iter().map(|b| cell(b, row)).collect::<String>();
    (0..rows).map(line).collect()
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

/// The date part of an RFC 3339 timestamp.
fn day(at: &str) -> &str {
    at.get(..10).unwrap_or(at)
}

fn millis(d: Duration) -> u128 {
    (d + Duration::from_micros(500)).as_millis()
}

fn hms(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::history::INCOGNITO;
    use crate::session::{Input, Session};

    fn summary() -> View {
        View { layout: Layout::Qwerty, ..View::default() }
    }

    #[test]
    fn practice_lists_targets_then_wraps_the_words() {
        let tally = Tally {
            hits: 9,
            misses: 1,
            timed: 9,
            latency: Duration::from_millis(1800),
        };
        let cost = Duration::from_millis(12_340);
        let targets = [Target { bigram: (' ', 'p'), tally, cost }];
        let words: Vec<String> = (0..30).map(|i| format!("pp{i}")).collect();
        let out = practice("english", &targets, &words);
        assert!(out.contains("── Practice · english"), "{out}");
        assert!(out.contains("     ␣p              10  10.0%  200 ms  12.3 s"));
        let lines: Vec<&str> =
            out.rsplit("\n\n").next().unwrap().lines().collect();
        assert!(lines.iter().all(|l| l.chars().count() <= WORDS_WIDTH));
        assert_eq!(lines.join(" ").split_whitespace().count(), 30);
    }

    #[test]
    fn reading_pools_the_answers_and_rates_the_tests_that_count() {
        use crate::reads::Asked;

        // Even probes were read; all are answered right up to `right`.
        let read = |source: &str, continuous, wpm, right: usize| {
            let asked = |i: usize| {
                let old = i.is_multiple_of(2);
                Asked(String::new(), old, old == (i < right), 0)
            };
            ReadRecord {
                source: source.to_string(),
                continuous,
                wpm,
                words: 400,
                elapsed_ms: 120_000,
                probes: (0..10).map(asked).collect(),
                ..crate::reads::tests::record("t")
            }
        };
        let records = [
            read("book.txt", true, 300.0, 10),
            read("book.txt", true, 200.0, 8),
            read("book.txt", true, 900.0, 4),
            read("english", false, 250.0, 9),
        ];
        let out = reading(&records, LeftOut::default());
        assert!(out.contains("Tests        : 4   (3 count, at 80% right)"));
        assert!(out.contains("Time reading : 0:08:00"), "{out}");
        assert!(out.contains("Recognised   : 78%  (31/40)"), "{out}");
        assert!(out.contains("hits 16/20 · false alarms 5/20"), "{out}");
        let row = |text: &str| {
            let row = out.lines().find(|l| l.contains(text)).unwrap();
            row.split_whitespace().skip(3).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(row("book.txt · running"), "3 2 250 200 73%", "{out}");
        assert_eq!(row("english · excerpts"), "1 1 250 200 90%", "{out}");
        assert_eq!(reading(&[], LeftOut::default()), "");
        let paced = |view| {
            let pace = Some(300.0);
            ReadRecord { pace, view, ..read("b", true, 300.0, 10) }
        };
        let out = reading(
            &[paced(None), paced(Some(reads::View::Blink))],
            LeftOut::default(),
        );
        assert!(out.contains("b · slide") && out.contains("b · blink"));
        let none = reading(&records[2..3], LeftOut::default());
        assert!(none.contains("1      0     —          —"), "{none}");
    }

    #[test]
    fn the_median_is_the_middle_or_the_mean_of_the_middle_two() {
        assert_eq!(median(vec![3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(vec![4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(vec![]), None);
    }

    /// [`render`] with every test both counted and typed.
    fn render_all(records: &[Record], view: &View) -> String {
        render(records, records, view)
    }

    fn detailed() -> View {
        View { detailed: true, ..summary() }
    }

    fn record(text: &str, keys: &str, at: &str) -> Record {
        let words = text.split(' ').map(str::to_owned).collect();
        let mut s = Session::new(words, None);
        let t0 = Instant::now();
        let ms = Duration::from_millis(150);
        for (i, c) in keys.chars().enumerate() {
            s.apply(Input::Char(c), t0 + ms * i as u32);
        }
        let now = t0 + ms * keys.len() as u32;
        s.finish(now);
        Record::new(&s, now, at.to_string(), Meta::default())
    }

    #[test]
    fn summary_counts_tests_and_spans_dates() {
        let records = [
            record("ab cd", "ab cd", "2026-10-23T09:00:00+02:00"),
            record("ab cd", "ax", "2026-10-24T09:00:00+02:00"),
        ];
        let out = render_all(&records, &summary());
        assert!(out.contains("Tests        : 2   (1 completed)"), "{out}");
        assert!(out.contains("First / last : 2026-10-23 / 2026-10-24"));
        assert!(out.contains("Accuracy     : 85.7%  (6/7 keys)"));
        assert!(out.contains("wpm · cpm at right — per completed test"));
        assert!(!out.contains("keyboard —") && !out.contains("Worst keys"));
        assert!(!out.contains("── Fingers"));
        let out = render_all(&records, &detailed());
        assert!(out.contains("keyboard — errors"));
        assert!(out.contains("keyboard — speed"));
        assert!(out.contains("── Worst keys"));
        assert!(out.contains(" b    50%  1/2"), "b missed once in two");
    }

    #[test]
    fn plot_without_completed_tests_says_so() {
        let records = [record("ab", "x", "2026-10-24T09:00:00+02:00")];
        assert!(render_all(&records, &summary()).contains("(no data)"));
    }

    #[test]
    fn colour_draws_each_test_in_its_mode() {
        let at = |mode: &str, at| {
            let mut r = record("ab", "ab", at);
            r.meta.mode = mode.into();
            r
        };
        let records = [
            at("words", "2026-10-24T08:00:00+02:00"),
            at("text", "2026-10-24T09:00:00+02:00"),
        ];
        assert!(!render_all(&records, &summary()).contains('\x1b'));
        let out = render_all(&records, &View { colour: true, ..summary() });
        assert!(out.contains("\x1b[38;5;66m●"), "{out}");
        assert!(out.contains("\x1b[38;5;101m"), "{out}");
        assert!(out.contains("\x1b[38;5;66m●\x1b[0m words   "));
    }

    #[test]
    fn colour_draws_each_period_in_its_commonest_mode() {
        let at = |mode: &str, at| {
            let mut r = record("ab", "ab", at);
            r.meta.mode = mode.into();
            r
        };
        let records = [
            at("text", "2026-10-23T08:00:00+02:00"),
            at("words", "2026-10-24T08:00:00+02:00"),
            at("words", "2026-10-24T09:00:00+02:00"),
            at("text", "2026-10-24T10:00:00+02:00"),
        ];
        let by = View { by: Some(Period::Day), ..summary() };
        assert!(!render_all(&records, &by).contains('\x1b'));
        let out = render_all(&records, &View { colour: true, ..by });
        let mean = out.split("mean per day").nth(1).unwrap();
        assert!(mean.contains("\x1b[38;5;101m●"), "{out}");
        assert!(mean.contains("\x1b[38;5;66m─"), "{out}");
        let key = bare(mean.lines().last().unwrap());
        let key = key.trim_start();
        assert!(key.starts_with("● text   ● words   ─ avg "), "{out}");
    }

    #[test]
    fn the_commonest_mode_names_a_column() {
        assert_eq!(dominant(&["text", "words", "words"]), "words");
        assert_eq!(dominant(&["funny", "text"]), "funny", "ties go first");
        let meta = |mode: &str| Meta { mode: mode.into(), ..Meta::default() };
        for mode in ["text:classics", "text:external", "classics", "ext"] {
            assert_eq!(shown(&meta(mode)), "text", "{mode}");
        }
        assert_eq!(shown(&meta("feed")), "text", "external's first name");
        for mode in ["words", "ngrams:2"] {
            assert_eq!(shown(&meta(mode)), mode);
            let drill = Meta { drill: true, ..meta(mode) };
            assert_eq!(shown(&drill), "practice");
        }
    }

    #[test]
    fn heatmaps_are_one_tile_row_per_key_row() {
        let records = [record("ab", "ab", "2026-10-24T09:00:00+02:00")];
        let out = render_all(&records, &detailed());
        assert!(out.contains("       A· S  D"), "{out}");
        assert!(out.contains("· clean   ░ <5%"));
        assert!(!out.contains('\x1b'), "no ANSI unless asked");
        let light = View { colour: true, ..detailed() };
        assert!(render_all(&records, &light)
            .contains("\x1b[48;5;255;38;5;16m A \x1b[0m"));
        let dark = View { theme: Theme::Dark, ..light };
        assert!(render_all(&records, &dark)
            .contains("\x1b[48;5;236;38;5;252m A \x1b[0m"));
    }

    #[test]
    fn periods_key_by_local_day_iso_week_and_month() {
        let at = "2025-12-29T23:30:00+01:00";
        assert_eq!(Period::Day.key(at).as_deref(), Some("2025-12-29"));
        assert_eq!(
            Period::Week.key(at).as_deref(),
            Some("2026-W01"),
            "ISO year"
        );
        assert_eq!(Period::Month.key(at).as_deref(), Some("2025-12"));
        assert_eq!(Period::Day.key("yesterday"), None);
    }

    #[test]
    fn grouping_orders_periods_and_drops_undated_tests() {
        let records = [
            record("ab", "ab", "2026-10-24T09:00:00+02:00"),
            record("ab", "ab", "2026-10-20T09:00:00+02:00"),
            record("ab", "ab", "2026-10-24T21:00:00+02:00"),
            record("ab", "ab", "not a time"),
        ];
        let groups = group(&records, Period::Day);
        let keys: Vec<(&str, usize)> =
            groups.iter().map(|(k, g)| (k.as_str(), g.len())).collect();
        assert_eq!(keys, [("2026-10-20", 1), ("2026-10-24", 2)]);
        assert_eq!(group(&records, Period::Week).len(), 1);
    }

    #[test]
    fn by_period_adds_a_table_and_plots_its_means() {
        let records = [
            record("ab cd", "ab cd", "2026-10-13T09:00:00+02:00"),
            record("ab cd", "ab cd", "2026-10-20T09:00:00+02:00"),
            record("ab cd", "ax", "2026-10-21T09:00:00+02:00"),
        ];
        let out =
            render_all(&records, &View { by: Some(Period::Week), ..summary() });
        assert!(out.contains("── By week"), "{out}");
        assert!(
            out.contains("Week        Tests      Time   WPM  Best  Accuracy")
        );
        assert!(out.contains("2026-W42"), "{out}");
        let row = out.lines().find(|l| l.starts_with("     2026-W43")).unwrap();
        assert!(row.contains("    2  ") && row.ends_with("85.7%"), "{row}");
        assert!(out.contains("wpm · cpm at right — mean per week"));
        assert!(!out.contains("per completed test"));
    }

    #[test]
    fn cpm_is_shown_beside_wpm_as_five_times_it() {
        let records = [record("ab cd", "ab cd", "2026-10-13T09:00:00+02:00")];
        let (wpm, cpm) = (records[0].wpm, records[0].wpm * 5.0);
        let out = render_all(&records, &summary());
        let line = |unit: &str, v: f64| {
            format!("{unit}          : {v:.0} mean · {v:.0} best · ")
        };
        assert!(out.contains(&line("WPM", wpm)), "{out}");
        assert!(out.contains(&line("CPM", cpm)), "{out}");
        for plot in [Plot::Steps, Plot::Dots, Plot::Ribbon] {
            let out = render_all(&records, &View { plot, ..summary() });
            let rows: Vec<&str> = framed(&out).collect();
            assert_eq!(rows.len(), PLOT_ROWS + 1, "{out}");
            for row in rows {
                let number = |s: &str| -> u64 {
                    s.split_whitespace().next().unwrap().parse().unwrap()
                };
                let right = row.rsplit(['├', '┼', '┿', '┘']).next();
                let (wpm, cpm) = (number(row), number(right.unwrap()));
                assert_eq!(cpm, wpm * 5, "{row}");
            }
        }
    }

    /// What the left axis of a plot's rows is drawn with.
    const AXIS: [char; 4] = ['┤', '┼', '┿', '└'];

    /// The rows of a plot, its bottom rule included, without the key.
    fn framed(out: &str) -> impl Iterator<Item = &str> {
        out.lines().filter(|l| l.contains(AXIS) && !bare(l).contains("┿ raw"))
    }

    fn plotted(out: &str) -> Vec<&str> {
        let rows = framed(out).filter(|l| !l.contains('└'));
        rows.map(|l| l.split(['┤', '┼', '┿', '├']).nth(1).unwrap()).collect()
    }

    /// `line` without its ANSI colours.
    fn bare(line: &str) -> String {
        let mut parts = line.split('\x1b');
        let first = parts.next().unwrap_or_default().to_string();
        let rest = parts.filter_map(|p| p.split_once('m')).map(|(_, t)| t);
        first + &rest.collect::<String>()
    }

    #[test]
    fn the_average_is_a_line_and_raw_a_tick() {
        let test = |(i, (wpm, raw_wpm)): (usize, (f64, f64))| Record {
            wpm,
            raw_wpm,
            ..record("ab", "ab", &format!("2026-10-{}T09:00:00Z", 13 + i))
        };
        let speeds = [(60.0, 66.0), (80.0, 84.0), (70.0, 75.0)];
        let mut records: Vec<Record> =
            speeds.into_iter().enumerate().map(test).collect();
        records.push(Record { completed: false, ..test((3, (9.0, 9.0))) });
        let by = Some(Period::Month);
        for plot in [Plot::Steps, Plot::Dots, Plot::Ribbon] {
            for (colour, by) in [(false, None), (true, None), (false, by)] {
                let view = View { plot, colour, by, ..summary() };
                let out = render_all(&records, &view);
                assert!(!colour || !out.contains(plot::DASH), "{out}");
                let keys = out.lines().map(bare);
                let keys: Vec<String> =
                    keys.filter(|l| l.contains("avg 70")).collect();
                assert_eq!(keys.len(), 1, "{out}");
                assert!(keys[0].contains(" avg 70   ┿ raw 75"), "{out}");
                assert_eq!(keys[0].contains('●'), colour, "{out}");
                let ticks = framed(&out).filter(|l| l.contains('┿'));
                assert_eq!(ticks.count(), 1, "{out}");
                let dashes = framed(&out).filter(|l| l.contains(plot::DASH));
                assert!(dashes.count() <= 1, "{out}");
                let ends_in_cpm =
                    |l: &str| bare(l).ends_with(|c: char| c.is_ascii_digit());
                assert!(framed(&out).all(ends_in_cpm), "{out}");
            }
        }
        let out = render_all(&records, &summary());
        let line = framed(&out).find(|l| l.contains('┄')).unwrap();
        assert!(!line.contains('┿'), "{out}");
        assert!(out.contains("┄ avg 70   ┿ raw 75"), "{out}");
        let out = render_all(&records, &View { colour: true, ..summary() });
        assert!(out.contains("\x1b[2m─"), "{out}");
        assert!(out.contains("\x1b[2mavg\x1b[0m"), "{out}");
        let wide: Vec<Record> = (0..20)
            .map(|i| test((i, (if i < 10 { 60.0 } else { 80.0 }, 90.0))))
            .collect();
        let view = View { colour: true, plot: Plot::Dots, ..summary() };
        let out = render_all(&wide, &view);
        let level = plot::level(plot::dot(70.0, 60, 3, PLOT_ROWS));
        assert!(out.contains(&format!("\x1b[2m{level}")), "{out}");
    }

    #[test]
    fn braille_plots_put_labels_a_whole_step_apart() {
        let records: Vec<Record> = (0..30)
            .map(|i| {
                let mut r =
                    record("ab cd", "ab cd", "2026-10-13T09:00:00+02:00");
                r.wpm = 50.0 + i as f64;
                r
            })
            .collect();
        for plot in [Plot::Dots, Plot::Ribbon] {
            let out = render_all(&records, &View { plot, ..summary() });
            let labels: Vec<u64> = framed(&out)
                .map(|l| l.split_whitespace().next().unwrap().parse().unwrap())
                .collect();
            let steps: Vec<u64> =
                labels.windows(2).map(|w| w[0] - w[1]).collect();
            assert!(steps.windows(2).all(|w| w[0] == w[1]), "{out}");
            assert!(labels[PLOT_ROWS] <= 50 && labels[0] >= 79, "{out}");
            let rows = plotted(&out);
            assert!(rows.iter().all(|r| r.chars().count() == 15), "{out}");
            assert!(rows.iter().all(|r| r.chars().all(|c| {
                c == ' '
                    || c == plot::DASH
                    || ('\u{2800}'..='\u{28ff}').contains(&c)
            })));
        }
        let dots =
            render_all(&records, &View { plot: Plot::Dots, ..summary() });
        let rows = plotted(&dots);
        assert!(rows[0].ends_with('⠔') && rows[PLOT_ROWS - 1].starts_with('⠔'));
    }

    #[test]
    fn a_ribbon_names_its_window_and_colours_its_band_grey() {
        let records: Vec<Record> = (0..200)
            .map(|i| {
                let mut r =
                    record("ab cd", "ab cd", "2026-10-13T09:00:00+02:00");
                r.wpm = 60.0 + (i % 7) as f64;
                r
            })
            .collect();
        let view = View { plot: Plot::Ribbon, ..summary() };
        let out = render_all(&records, &view);
        assert!(out.contains("median and middle half of 11"), "{out}");
        assert!(!out.contains('\x1b'));
        let out = render_all(&records, &View { colour: true, ..view });
        assert!(out.contains("\x1b[38;5;239m"), "{out}");
        assert!(out.contains("\x1b[38;5;243m"), "{out}");
    }

    #[test]
    fn tests_left_out_are_counted_in_the_headers() {
        let records = [record("ab cd", "ab cd", "2026-10-13T09:00:00+02:00")];
        let out = render_all(&records, &summary());
        assert!(out.contains("Tests        : 1\n"), "{out}");
        let left_out = LeftOut { incognito: 2, retried: 0, stopped: 1 };
        let out = render_all(&records, &View { left_out, ..summary() });
        assert!(
            out.contains(
                "Tests        : 1   (2 incognito, 1 stopped left out)"
            ),
            "{out}"
        );
        let mut stopped = records[0].clone();
        stopped.completed = false;
        let all = [records[0].clone(), stopped];
        let out = render_all(&all, &summary());
        assert!(out.contains("Tests        : 2   (1 completed)\n"), "{out}");
        let one = LeftOut { incognito: 3, ..LeftOut::default() };
        assert_eq!(
            reading(&[], one),
            "\n     ── Reading ─────────────────────────\n     \
             Tests        : 0   (3 incognito left out)\n"
        );
        let one = LeftOut { incognito: 1, ..LeftOut::default() };
        let read = reading(&[reads::tests::record("t")], one);
        assert!(read.contains("at 80% right, 1 incognito left out)"), "{read}");
        let all = LeftOut { incognito: 1, retried: 2, stopped: 3 };
        let note = "1 incognito, 2 retried, 3 stopped left out";
        assert_eq!(all.note().as_deref(), Some(note));
        assert_eq!(LeftOut::default().note(), None);
    }

    #[test]
    fn a_period_without_completed_tests_shows_dashes() {
        let records = [record("ab", "x", "2026-10-24T09:00:00+02:00")];
        let out =
            render_all(&records, &View { by: Some(Period::Day), ..summary() });
        let row =
            out.lines().find(|l| l.starts_with("     2026-10-24")).unwrap();
        assert!(row.contains("   —     —"), "{row}");
    }

    #[test]
    fn recent_texts_list_cited_tests_newest_first() {
        let cited = |text: &str, keys: &str, at: &str, cite: &str| {
            let mut r = record(text, keys, at);
            r.meta.cite = Some(cite.to_string());
            r
        };
        let mut hidden =
            cited("ab", "ab", "2026-10-25T09:00:00+02:00", "Hugo, Notre");
        hidden.flags.set(INCOGNITO, true);
        let mut both = cited("ab", "a", "2026-10-26T09:00:00+02:00", "Woolf");
        both.flags.set(INCOGNITO, true);
        let records = [
            cited("ab", "ab", "2026-10-22T09:00:00+02:00", "Austen, Emma"),
            record("ab", "ab", "2026-10-23T09:00:00+02:00"),
            cited("ab cd", "ab", "2026-10-24T09:00:00+02:00", "Gogol, Nos"),
            hidden,
            both,
        ];
        let out = render(&records[..2], &records, &summary());
        let texts = out.split("── Recent texts").nth(1).unwrap();
        let lines: Vec<&str> = texts.lines().skip(1).take(4).collect();
        assert!(lines[0].ends_with("Woolf  (incognito, stopped)"), "{out}");
        assert!(lines[1].starts_with("     2026-10-25"), "{out}");
        assert!(lines[1].ends_with("Hugo, Notre  (incognito)"), "{out}");
        assert!(lines[2].starts_with("     2026-10-24"), "{out}");
        assert!(lines[2].ends_with("Gogol, Nos  (stopped)"), "{out}");
        assert!(lines[3].starts_with("     2026-10-22"), "{out}");
        assert!(lines[3].ends_with("100.0%  Austen, Emma"), "{out}");
        assert!(out.contains("Tests        : 2\n"), "counts only the first");
        let plain = render_all(&records[1..2], &summary());
        assert!(!plain.contains("Recent texts"));
    }

    #[test]
    fn rhythm_shows_mean_spread_and_variation() {
        let records = [record("ab cd", "ab cd", "2026-10-24T09:00:00+02:00")];
        let out = render_all(&records, &summary());
        assert!(
            out.contains("Rhythm       : 150 ms ± 0 ms  (0% variation)"),
            "{out}"
        );
        let one = [record("a", "a", "2026-10-24T09:00:00+02:00")];
        assert!(!render_all(&one, &summary()).contains("Rhythm"));
    }

    #[test]
    fn geometry_replaces_heatmaps_with_finger_row_and_move_tables() {
        let records = [record("de fj", "de fj", "2026-10-24T09:00:00+02:00")];
        let out = render_all(&records, &View { geometry: true, ..summary() });
        for needle in [
            "── Fingers",
            "Finger        Keys   Share   Miss    Mean",
            "L middle         2   40.0%   0.0%  150 ms",
            "Thumb            1   20.0%   0.0%  150 ms",
            "── Rows",
            "Home             3   60.0%",
            "── Hand moves",
            "Same finger      1   25.0%   0.0%  150 ms",
            "Alternate        1   25.0%",
            "Space            2   50.0%",
            "── Same-finger bigrams",
            "de               1   25.0%   0.0%  150 ms",
        ] {
            assert!(out.contains(needle), "missing {needle:?}\n{out}");
        }
        assert!(out.contains("wpm · cpm at right — per completed test"));
        assert!(!out.contains("keyboard —") && !out.contains("Worst keys"));
        let both = View { geometry: true, ..detailed() };
        let out = render_all(&records, &both);
        let at = |needle| out.find(needle).unwrap_or_else(|| panic!("{out}"));
        assert!(at("Worst keys") < at("── Fingers"), "details, then geometry");
    }

    #[test]
    fn geometry_without_same_finger_bigrams_says_none() {
        let records = [record("fj", "fj", "2026-10-24T09:00:00+02:00")];
        let out = render_all(&records, &View { geometry: true, ..summary() });
        let tail = out.split("── Same-finger bigrams").nth(1).unwrap();
        assert!(tail.contains("(none)"), "{out}");
    }

    #[test]
    fn geometry_ends_on_the_standard_fingering_alone_when_data_is_thin() {
        let records = [record("fj", "fj", "2026-10-24T09:00:00+02:00")];
        let out = render_all(&records, &View { geometry: true, ..summary() });
        let tail = out.split("fingers — standard").nth(1).unwrap();
        assert!(tail.contains("\n          Z1 X2 C3 V4 B4 N7"), "{out}");
        assert!(tail.contains("≈ move as one   ? unresolved"), "{out}");
        assert!(!out.contains("yours") && !out.contains("`1"), "{out}");
    }

    #[test]
    fn inferred_boards_mark_keys_and_list_their_evidence() {
        use crate::fingering::Pair;
        let (q, j) = (Layout::Qwerty, Layout::Jcuken);
        let ms = Duration::from_millis;
        let key = |l: Layout, c| l.locate(c).unwrap();
        let pair = |l, a, b, median, count| Pair {
            keys: (key(l, a), key(l, b)),
            median: ms(median),
            count,
        };
        let marked = |mark, evidence| Marked { mark, evidence };
        let qwerty = Fingering {
            baseline: ms(134),
            marks: BTreeMap::from([
                (
                    key(q, 'b'),
                    marked(
                        Mark::Moved(Finger::RightIndex),
                        vec![
                            pair(q, 'm', 'b', 234, 17),
                            pair(q, 'u', 'b', 209, 9),
                        ],
                    ),
                ),
                (key(q, 'i'), marked(Mark::AsOne, vec![])),
            ]),
        };
        let jcuken = Fingering {
            baseline: ms(126),
            marks: BTreeMap::from([(
                key(j, 'т'),
                marked(Mark::Unsure, vec![pair(j, 'т', 'о', 79, 123)]),
            )]),
        };
        let out = fingering_boards(q, &[(q, qwerty), (j, jcuken)]);
        for needle in [
            "fingers — standard\n\n        Q1 W2 E3 R4 T4 Y7 U7 I8 O9 P0",
            "fingers — yours (qwerty), median 134 ms\n\n        Q1",
            "        Q1 W2 E3 R4 T4 Y7 U7 I≈ O9 P0",
            "          Z1 X2 C3 V4 B7 N7 M7 ,8",
            "\n     I≈\n     B7  mb 234 ms ×17 · ub 209 ms ×9\n",
            "fingers — yours (jcuken), median 126 ms",
            "          Я1 Ч2 С3 М4 И4 Т? Ь7",
            "\n     Т?  то 79 ms ×123\n",
        ] {
            assert!(out.contains(needle), "missing {needle:?}\n{out}");
        }
        assert!(!out.contains("`1"), "no number row without marks on it");
        let five = Fingering {
            marks: BTreeMap::from([(
                key(q, '5'),
                marked(Mark::Unsure, vec![]),
            )]),
            ..Fingering::default()
        };
        let out = fingering_boards(q, &[(q, five)]);
        assert_eq!(
            out.matches("\n      `1 11 22 33 44 54 67").count(),
            1,
            "{out}"
        );
        assert!(out.contains("\n      `1 11 22 33 44 5? 67"), "{out}");
    }

    #[test]
    fn columns_pad_to_width_and_fill_short_blocks() {
        let blocks =
            [vec!["ab".to_string(), "c".to_string()], vec!["de".into()]];
        assert_eq!(side_by_side(&blocks, 4), ["ab  de  ", "c       "]);
    }

    #[test]
    fn time_is_hours_minutes_seconds() {
        assert_eq!(hms(Duration::from_secs(3725)), "1:02:05");
        assert_eq!(day("2026-10-24T09:00:00+02:00"), "2026-10-24");
    }
}
