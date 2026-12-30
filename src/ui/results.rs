//! The results screen: the numbers, then the pace along the text across
//! the screen, then two abreast the weak spots beside the typos and a
//! heatmap of speed beside one of errors. A narrow terminal stacks them.

use std::ops::Range;

use chrono::{DateTime, FixedOffset};

use ratatui::layout::{Constraint, Layout as Split, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::{clock, lines, show, MAX_WIDTH};
use crate::keyboard::{self, Layout, Measure, Theme};
use crate::misses::Misses;
use crate::pace::{self, Letter};
use crate::plot::{self, Around, Averages};
use crate::practice::Target;
use crate::stats::{Report, Rhythm, CHARS_PER_WORD};
use crate::typos::{Typo, Typos};
use crate::versus::{Day, Past, Usual, Versus};

/// Rows of the scale of each band of the pace plot.
const PACE_ROWS: usize = 4;
/// Rows of a band: the scale's, and the average's.
const BAND_ROWS: usize = PACE_ROWS + 1;
/// Letters the pace is taken over.
const WINDOW: usize = 6;
/// Entries per ranking.
const TOP: usize = 5;
/// Columns between two sections abreast.
const GAP: u16 = 2;
/// The narrowest screen that fits two heatmaps abreast.
const ABREAST: u16 = 90;
/// Widest a section rule runs.
const RULE: u16 = 47;
/// Cells of the longest weak spot's bar.
const BAR: u128 = 8;

/// The keys a results screen offers when the test allows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keys {
    /// The test is a recorded one, opened from a list of them: `n` and
    /// `p` turn to its neighbours, and nothing starts a new one.
    pub past: bool,
    /// `c` continues the text.
    pub resume: bool,
    /// `i` flags the recorded test incognito, or (`true`, it is) counts it
    /// again; a mark says which, so the key moves nothing.
    pub incognito: Option<bool>,
    /// `O` opens the work to read.
    pub read: bool,
}

/// A finished test as the results screen shows it.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    pub report: &'a Report,
    /// The text as typed, for the pace along it.
    pub letters: &'a [Letter],
    /// The test's costliest bigrams, costliest first.
    pub spots: &'a [Target],
    pub typos: &'a Typos,
    /// What its misses cost, if known.
    pub misses: Option<Misses>,
    /// The test against the recorded ones like it, if any.
    pub versus: Option<&'a Versus>,
    /// The time now, to tell how long ago those were.
    pub now: DateTime<FixedOffset>,
    pub layout: Layout,
    pub theme: Theme,
    pub title: &'a str,
    /// The test is kept out of the stats: said on a line of its own under
    /// the title, empty otherwise, so `i` moves nothing.
    pub incognito: bool,
    /// It typed a text again: said on the same line.
    pub retry: bool,
    /// It ran to its end rather than being cut short.
    pub completed: bool,
    pub notice: Option<&'a str>,
    pub offered: Keys,
}

impl Page<'_> {
    /// Whether the stats count the test, and so its day does.
    fn counted(&self) -> bool {
        self.completed && !self.incognito && !self.retry
    }
}

type Section = Vec<Line<'static>>;

pub fn draw(frame: &mut Frame, page: &Page) {
    use Constraint::{Fill, Length};

    let area = frame.area().centered_horizontally(Constraint::Max(MAX_WIDTH));
    let abreast = area.width >= ABREAST;
    let column = if abreast { (area.width - GAP) / 2 } else { area.width };
    let per = if abreast { 2 } else { 1 };
    let bands = |sections: Vec<Section>| -> Vec<Vec<Section>> {
        let bands = sections.chunks(per).map(<[Section]>::to_vec);
        bands.filter(|band| band.iter().any(|s| !s.is_empty())).collect()
    };
    let against = page.versus.map(|v| versus(page, v, column));
    let head = bands(vec![
        lines(summary(page.report, page.misses, column)),
        lines(against.unwrap_or_default()),
    ]);
    let tail = bands(vec![
        lines(weak_spots(page.spots)),
        typos(page.typos, column),
        keyboard_lines(page, Measure::Speed),
        keyboard_lines(page, Measure::Errors),
    ]);
    let height = |band: &Vec<Section>| {
        band.iter().map(Vec::len).max().unwrap_or(0) as u16 + 1
    };
    let [header, flag, body, footer] =
        Split::vertical([Length(1), Length(1), Fill(1), Length(1)]).areas(area);
    let used: u16 = head.iter().chain(&tail).map(height).sum();
    let room = usize::from(body.height.saturating_sub(used + 2));
    let averages = Averages { avg: page.report.wpm, raw: page.report.raw_wpm };
    let pace = pace_plot(page.letters, averages, area.width, room);
    let mut all = head;
    all.push(vec![pace]);
    all.extend(tail);
    let rows = Split::vertical(all.iter().map(|b| Length(height(b))));
    for (band, &row) in all.iter().zip(rows.split(body).iter()) {
        let cells = Split::horizontal(band.iter().map(|_| Fill(1)))
            .spacing(GAP)
            .split(row);
        for (section, &cell) in band.iter().zip(cells.iter()) {
            frame.render_widget(Paragraph::new(section.clone()), cell);
        }
    }

    let title = page.title;
    let heading = Line::from(vec![" oui".bold(), format!(" · {title}").into()]);
    frame.render_widget(heading, header);
    let flags = [(page.retry, "retry"), (page.incognito, "incognito")];
    let flags = flags.iter().filter(|(on, _)| *on).map(|(_, name)| *name);
    let flags = flags.collect::<Vec<_>>().join(" · ");
    frame.render_widget(Line::from(format!(" {flags}")), flag);
    draw_footer(frame, footer, page);
}

fn draw_footer(frame: &mut Frame, footer: Rect, page: &Page) {
    let offered = page.offered;
    let go_on = if offered.resume { "c continue · " } else { "" };
    let incognito = match offered.incognito {
        Some(false) => "i incognito ○ · ",
        Some(true) => "i incognito ● · ",
        None => "",
    };
    let read = if offered.read { "O read · " } else { "" };
    let keys = match offered.past {
        true => {
            format!(
                " n older · p newer · r retry · o text · {incognito}esc list · q quit"
            )
        }
        false => format!(
            " r retry · n/tab new test · {go_on}p practice · o text · {read}{incognito}q quit"
        ),
    };
    let keys = match keys.chars().count() > usize::from(footer.width) {
        true => keys
            .replace("new test", "new")
            .replace("incognito", "incog")
            .replace(" · ", "  "),
        false => keys,
    };
    frame.render_widget(Line::from(keys).dim(), footer);
    if let Some(notice) = page.notice {
        let notice = Line::from(format!("{notice} ")).red().right_aligned();
        frame.render_widget(notice, footer);
    }
}

fn section(title: &str) -> String {
    rule(title, usize::from(RULE))
}

/// `line`, with the words of `spare` left out in turn while it is wider
/// than `width`.
fn fitted(mut line: String, width: u16, spare: &[&str]) -> String {
    for words in spare {
        if line.chars().count() > usize::from(width) {
            line = line.replace(words, "");
        }
    }
    line
}

fn summary(r: &Report, misses: Option<Misses>, width: u16) -> Vec<String> {
    let missed = match (r.keystrokes - r.hits, misses) {
        (0, _) => "none".to_string(),
        (n, None) => n.to_string(),
        (n, Some(Misses { lost, without })) => {
            let lost = lost.as_secs_f64();
            format!("{n} · {lost:.1} s lost · {without:.0} WPM without")
        }
    };
    let missed = format!("  Misses       : {missed}");
    let mut out = vec![
        section("Results"),
        format!("  WPM          : {:.0} · raw {:.0}", r.wpm, r.raw_wpm),
        format!("  CPM          : {:.0}", r.wpm * CHARS_PER_WORD),
        format!(
            "  Accuracy     : {:.1}%  ({}/{} keys)",
            r.accuracy * 100.0,
            r.hits,
            r.keystrokes
        ),
        fitted(missed, width, &[" WPM", " lost"]),
        format!("  Time         : {}", clock(r.elapsed)),
        format!("  Words        : {} / {} correct", r.correct_words, r.words),
    ];
    if let Some(rhythm) = rhythm(&r.rhythm) {
        out.push(format!("  Rhythm       : {rhythm}"));
    }
    out
}

/// This test's speed and accuracy against what is usual of those like it,
/// and the day so far against the week before; then the one before it and
/// the best, with how long ago.
fn versus(page: &Page, v: &Versus, width: u16) -> Vec<String> {
    let r = page.report;
    let ago = |p: &Past| p.at.map_or(String::new(), |at| ago(page.now - at));
    let wpm = against(r.wpm, v.wpm, 0, f64::INFINITY);
    let accuracy = r.accuracy * 100.0;
    let accuracy = against(accuracy, v.accuracy.percent(), 1, 100.0);
    let mut out = vec![
        section(&format!("vs. last {}", v.tests)),
        fitted(format!("  WPM       {wpm}"), width, &["usually "]),
        fitted(format!("  Accuracy  {accuracy}"), width, &["usually "]),
    ];
    let day = match page.counted() {
        true => Some(Day::and(v.today, r.wpm)),
        false => v.today,
    };
    if let Some(Day { tests, wpm }) = day {
        let s = if tests == 1 { "" } else { "s" };
        let week = v
            .week
            .map_or(String::new(), |week| format!("  (week before {week:.0})"));
        let day = format!("  Today     {wpm:>5.0}  · {tests} test{s}{week}");
        out.push(fitted(day, width, &[" before"]));
    }
    out.extend([
        format!("  Previous  {:>5.0}  · {}", v.previous.wpm, ago(&v.previous)),
        format!("  Best      {:>5.0}  · {}", v.best.wpm, ago(&v.best)),
    ]);
    out
}

/// `value`, and how far it is from `usual`: within its spread that is
/// noise and said to be as usual. `most` is the most it can be.
fn against(value: f64, usual: Usual, digits: usize, most: f64) -> String {
    let Usual { mean, spread } = usual;
    let off = match value < mean {
        true => format!("▼ −{:.digits$}", mean - value),
        false => format!("▲ +{:.digits$}", value - mean),
    };
    let Some(spread) = spread else {
        return format!("{value:>5.digits$}  {off}  (avg {mean:.digits$})");
    };
    let within = (value - mean).abs() <= spread;
    let off = if within { "as usual".to_string() } else { off };
    let (low, high) = (mean - spread, (mean + spread).min(most));
    let range = format!("{low:.digits$}–{high:.digits$}");
    format!("{value:>5.digits$}  {off:<8}  (usually {range})")
}

/// `since` in its largest whole unit: minutes, hours or days.
fn ago(since: chrono::TimeDelta) -> String {
    match (since.num_days(), since.num_hours(), since.num_minutes()) {
        (d, _, _) if d > 0 => format!("{d} d ago"),
        (_, h, _) if h > 0 => format!("{h} h ago"),
        (_, _, m) if m > 0 => format!("{m} min ago"),
        _ => "just now".to_string(),
    }
}

/// The mean clean gap between keys, its deviation and their ratio.
pub fn rhythm(rhythm: &Rhythm) -> Option<String> {
    let (mean, deviation) = (rhythm.mean()?, rhythm.deviation()?);
    let variation = rhythm.variation().unwrap_or(0.0) * 100.0;
    Some(format!(
        "{} ms ± {} ms  ({variation:.0}% variation)",
        mean.as_millis(),
        deviation.as_millis()
    ))
}

/// The costliest bigrams: misses, mean clean gap, and the time lost as a
/// number and as a bar against the costliest.
fn weak_spots(spots: &[Target]) -> Vec<String> {
    let mut out = vec![section("Weak spots — time lost")];
    let Some(worst) = spots.first().map(|t| t.cost.as_millis().max(1)) else {
        out.push(" (none)".to_string());
        return out;
    };
    out.push("  #  pair  missed  mean     lost".to_string());
    for (i, spot) in spots.iter().take(TOP).enumerate() {
        let (a, b) = spot.bigram;
        let tally = spot.tally;
        let missed = format!("{}/{}", tally.misses, tally.attempts());
        let mean = match tally.mean_latency() {
            Some(mean) => format!("{} ms", mean.as_millis()),
            None => "—".to_string(),
        };
        let cells = (spot.cost.as_millis() * BAR).div_ceil(worst) as usize;
        out.push(format!(
            "  {}  {}{}    {missed:<6}  {mean:<7}  {:.1} s  {}",
            i + 1,
            show(a),
            show(b),
            spot.cost.as_secs_f64(),
            "█".repeat(cells)
        ));
    }
    out
}

/// The pace over each letter as a braille line, the text under it in
/// bands broken between words and a blank row apart, as many as `room`
/// rows hold. In each band the test's average is a line that gives way to
/// the pace, and the raw one a tick on the axis under its own number; the
/// title names both.
fn pace_plot(
    letters: &[Letter],
    averages: Averages,
    width: u16,
    room: usize,
) -> Section {
    let title = format!("Pace — wpm over {WINDOW} letters");
    if letters.len() < 2 {
        return lines(vec![
            rule(&title, usize::from(width)),
            " (no data)".to_string(),
        ]);
    }
    let pace = pace::pace(letters, WINDOW);
    let (least, most) = clipped(&pace);
    let avg = averages.avg.round() as u64;
    let raw = averages.raw.round() as u64;
    let most = if raw > avg { most.max((avg + 1) as f64) } else { most };
    let scale = Around::new(avg, least, most, PACE_ROWS);
    let mut labels = scale.labels();
    let mut raw_row = scale.row();
    if raw > avg {
        let over = &labels[..scale.row()];
        raw_row = over.iter().rposition(|&l| l >= raw).unwrap_or(0);
        labels[raw_row] = raw;
    }
    let label = labels.iter().max().map_or(0, |l| l.to_string().len());
    let cols = usize::from(width).saturating_sub(label + 2);
    let fit = ((room + 1) / (BAND_ROWS + 2)).max(1);
    let bands = bands(letters, cols);
    let level = plot::level(scale.level());
    let mut out = vec![legend(&title, level, avg, raw, usize::from(width))];
    for (n, range) in bands.iter().take(fit).enumerate() {
        if n > 0 {
            out.push(Line::default());
        }
        let mut ys = Vec::with_capacity(range.len() * 2);
        for i in range.clone() {
            let next = pace.get(i + 1).copied().unwrap_or(pace[i]);
            let half = (pace[i] + next) / 2.0;
            ys.extend([scale.dot(pace[i]), scale.dot(half)]);
        }
        let mut canvas = plot::Canvas::new(ys.len(), BAND_ROWS);
        canvas.trace(&ys);
        for (r, (row, line)) in canvas.render(false).into_iter().enumerate() {
            let axis = if r == raw_row { '┿' } else { '┤' };
            let mut spans =
                vec![Span::raw(format!("{:>label$} {axis}", labels[r]))];
            if r == scale.row() {
                spans.extend(levelled(&row, &line, level));
            } else {
                spans.push(Span::raw(row));
            }
            out.push(Line::from(spans));
        }
        let mut text = vec![Span::raw(format!("{:>label$} └", ""))];
        text.extend(letters[range.clone()].iter().map(letter));
        if n + 1 == fit && bands.len() > fit {
            // On a full row it takes the last letter's place.
            text.truncate(cols);
            text.push(Span::raw("…").dim());
        }
        out.push(Line::from(text));
    }
    out
}

/// The rule of `title`, then the averages after what each is drawn with;
/// `title` alone where they don't fit in `width`.
fn legend(
    title: &str,
    level: char,
    avg: u64,
    raw: u64,
    width: usize,
) -> Line<'static> {
    let stroke = level.to_string().repeat(2);
    let named = format!("{title} · {stroke} avg {avg} · ┿ raw {raw}");
    let head = rule(&named, width);
    match head.split_once(&stroke) {
        Some((before, after)) if head.chars().count() <= width => {
            Line::from(vec![
                Span::raw(before.to_string()),
                Span::raw(stroke).dim(),
                Span::raw(after.to_string()),
            ])
        }
        _ => Line::from(rule(title, width)),
    }
}

/// `row` with `cell` dim in its blanks, where no `line` runs.
fn levelled(row: &str, line: &[bool], cell: char) -> Vec<Span<'static>> {
    let cells: Vec<(char, bool)> =
        row.chars().zip(line.iter().copied()).collect();
    let span = |run: &[(char, bool)]| match run[0].1 {
        true => Span::raw(run.iter().map(|c| c.0).collect::<String>()),
        false => Span::raw(cell.to_string().repeat(run.len())).dim(),
    };
    cells.chunk_by(|a, b| a.1 == b.1).map(span).collect()
}

/// The 2nd and 98th percentiles of `values`, so one pause or burst does
/// not flatten the rest.
fn clipped(values: &[f64]) -> (f64, f64) {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |q: usize| sorted[(sorted.len() - 1) * q / 100];
    (at(2), at(98))
}

/// `letters` in runs of at most `cols`, each broken after a space when
/// it holds one.
fn bands(letters: &[Letter], cols: usize) -> Vec<Range<usize>> {
    let (mut out, mut start) = (Vec::new(), 0);
    while start < letters.len() {
        let mut end = (start + cols.max(1)).min(letters.len());
        let space = letters[start..end].iter().rposition(|l| l.ch == ' ');
        if let Some(i) = space.filter(|&i| i > 0 && end < letters.len()) {
            end = start + i + 1;
        }
        out.push(start..end);
        start = end;
    }
    out
}

fn letter(letter: &Letter) -> Span<'static> {
    match letter.missed {
        true => Span::raw(show(letter.ch).to_string()).red().underlined(),
        false => Span::raw(letter.ch.to_string()),
    }
}

/// The most frequent typos, one a row under a header: the pair, its
/// count, the cause's letter, then as many of its words as `width` holds.
fn typos(typos: &Typos, width: u16) -> Section {
    let width = usize::from(width.min(RULE));
    if typos.slips == 0 {
        return lines(vec![rule("Typos", width), " (none)".to_string()]);
    }
    let fixed = format!(" {} of {} corrected", typos.corrected, typos.slips);
    let head = rule("Typos", width.saturating_sub(fixed.chars().count()));
    let mut out = vec![Line::from(format!("{head}{fixed}"))];
    out.push(Line::from("  pair ×    why  words"));
    out.extend(typos.list.iter().take(TOP).map(|t| typo(t, width)));
    out
}

fn typo(typo: &Typo, width: usize) -> Line<'static> {
    let (want, got) = typo.pair;
    let count = format!("×{}", typo.count);
    let code = typo.cause.code();
    let head = format!("  {}→{}  {count:<3}  {code}   ", show(want), show(got));
    let mut used = head.chars().count();
    let mut spans = vec![Span::raw(head)];
    for (i, (word, input)) in typo.words.iter().enumerate() {
        let between = if i == 0 { " " } else { " · " };
        let cells = [between, word, " ", input];
        let cost: usize = cells.iter().map(|s| s.chars().count()).sum();
        if i > 0 && used + cost > width {
            break;
        }
        used += cost;
        let slip = if got == ' ' { None } else { input.chars().last() };
        let kept = input.len() - slip.map_or(0, char::len_utf8);
        spans.push(Span::raw(between));
        spans.push(Span::raw(word.clone()).dim());
        spans.push(Span::raw(format!(" {}", &input[..kept])));
        spans
            .extend(slip.map(|c| Span::raw(c.to_string()).bold().underlined()));
    }
    Line::from(spans)
}

/// The heatmap as tinted key tiles under its rule, with its legend.
fn keyboard_lines(page: &Page, measure: Measure) -> Section {
    let heat = keyboard::heat(page.layout, &page.report.keys);
    let title = format!("Keyboard — {}", measure.name());
    let mut out = vec![Line::from(section(&title))];
    for (indent, tiles) in keyboard::tiles(page.layout, &heat, measure) {
        out.push(tile_line(2 + indent, &tiles, page.theme));
    }
    out.push(Line::default());
    out.push(tile_line(2, &keyboard::legend(measure), page.theme));
    out
}

fn tile_line(
    indent: usize,
    tiles: &[keyboard::Tile],
    theme: Theme,
) -> Line<'static> {
    let tints = theme.tints();
    let mut spans = vec![Span::raw(" ".repeat(indent))];
    for tile in tiles {
        let style = match tile.level {
            Some(l) => {
                let (bg, fg) = tints[l];
                Style::new().bg(Color::Indexed(bg)).fg(Color::Indexed(fg))
            }
            None => Style::new().dim(),
        };
        spans.push(Span::styled(tile.text.clone(), style));
    }
    Line::from(spans)
}

pub fn worst_keys(r: &Report) -> Vec<String> {
    let keys = r.worst_keys(TOP).into_iter().map(|(c, t)| {
        let rate = t.miss_rate() * 100.0;
        format!(" {}   {rate:>3.0}%  {}/{}", show(c), t.misses, t.attempts())
    });
    ranking("Worst keys", keys)
}

pub fn top_typos(r: &Report) -> Vec<String> {
    let typos = r
        .top_typos(TOP)
        .into_iter()
        .map(|((want, got), n)| format!(" {}→{}  ×{n}", show(want), show(got)));
    ranking("Typos", typos)
}

pub fn error_bigrams(r: &Report) -> Vec<String> {
    let bigrams = r.error_bigrams(TOP).into_iter().map(|((a, b), t)| {
        format!(" {}{}   {}/{}", show(a), show(b), t.misses, t.attempts())
    });
    ranking("Error bigrams", bigrams)
}

pub fn slow_bigrams(r: &Report) -> Vec<String> {
    let bigrams = r.slow_bigrams(TOP).into_iter().map(|((a, b), d)| {
        format!(" {}{}   {} ms", show(a), show(b), d.as_millis())
    });
    ranking("Slow bigrams", bigrams)
}

fn ranking(title: &str, entries: impl Iterator<Item = String>) -> Vec<String> {
    let mut out = vec![rule(title, 22)];
    out.extend(entries);
    if out.len() == 1 {
        out.push(" (none)".to_string());
    }
    out
}

/// A `── Title ───` section rule, `width` columns wide.
pub fn rule(title: &str, width: usize) -> String {
    let head = format!("── {title} ");
    let fill = width.saturating_sub(head.chars().count());
    format!("{head}{}", "─".repeat(fill))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use ratatui::style::Modifier;

    use super::*;
    use crate::history::{Meta, Record};
    use crate::session::{Input, Session};
    use crate::stats::Tally;
    use crate::ui::render;

    const MS: Duration = Duration::from_millis(1);

    fn report() -> Report {
        let tally = |hits, misses| Tally { hits, misses, ..Tally::default() };
        Report {
            elapsed: Duration::from_secs(47),
            wpm: 64.2,
            raw_wpm: 71.0,
            accuracy: 0.968,
            hits: 301,
            keystrokes: 311,
            words: 50,
            correct_words: 48,
            timeline: (0..47).map(|s| 40.0 + f64::from(s)).collect(),
            keys: BTreeMap::from([('o', tally(14, 3)), ('e', tally(30, 0))]),
            bigrams: BTreeMap::from([(('q', 'u'), tally(2, 2))]),
            typos: BTreeMap::from([(('o', 'i'), 2)]),
            ..Report::default()
        }
    }

    fn spot(bigram: (char, char), misses: u32, ms: u32, cost: u32) -> Target {
        let tally = Tally { hits: 4, misses, timed: 4, latency: MS * ms * 4 };
        Target { bigram, tally, cost: MS * cost }
    }

    fn typed(words: &[&str], keys: &str) -> Typos {
        let words = words.iter().map(|w| w.to_string()).collect();
        let mut session = Session::new(words, None);
        for c in keys.chars() {
            let input = match c {
                '<' => Input::Backspace,
                c => Input::Char(c),
            };
            session.apply(input, Instant::now());
        }
        Typos::new(&session, Layout::Qwerty)
    }

    fn text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn summary_aligns_label_value_rows() {
        let misses =
            Misses { lost: Duration::from_millis(4_250), without: 70.4 };
        let missed =
            |misses, width| summary(&report(), misses, width)[4].clone();
        let line = "  Misses       : 10 · 4.2 s lost · 70 WPM without";
        assert_eq!(missed(Some(misses), 49), line);
        let short = "  Misses       : 10 · 4.2 s lost · 70 without";
        assert_eq!(missed(Some(misses), 45), short);
        let shorter = "  Misses       : 10 · 4.2 s · 70 without";
        assert_eq!(missed(Some(misses), 44), shorter);
        let most = Misses { lost: Duration::from_secs(99), without: 199.0 };
        assert!(missed(Some(most), 44).chars().count() <= 44);
        assert_eq!(missed(None, 49), "  Misses       : 10");
        let mut lines = summary(&report(), None, 49);
        lines.remove(4);
        assert_eq!(lines[1], "  WPM          : 64 · raw 71");
        assert_eq!(lines[2], "  CPM          : 321");
        assert_eq!(lines[3], "  Accuracy     : 96.8%  (301/311 keys)");
        assert_eq!(lines[4], "  Time         : 0:47");
        assert_eq!(lines[5], "  Words        : 48 / 50 correct");
        assert_eq!(lines.len(), 6, "no rhythm without timed keys");
    }

    #[test]
    fn weak_spots_list_cost_with_a_bar_against_the_worst() {
        let spots =
            [spot((' ', 't'), 0, 380, 1400), spot(('q', 'u'), 2, 290, 350)];
        let lines = weak_spots(&spots);
        assert_eq!(lines[2], "  1  ␣t    0/4     380 ms   1.4 s  ████████");
        assert_eq!(lines[3], "  2  qu    2/6     290 ms   0.3 s  ██");
        let none = Tally { misses: 1, ..Tally::default() };
        let untimed = Target { bigram: ('a', 'b'), tally: none, cost: MS };
        assert!(weak_spots(&[untimed])[2].contains("1/1     —"));
        assert_eq!(weak_spots(&[])[1], " (none)");
    }

    fn steady(text: &str, gap: u64) -> Vec<Letter> {
        let letter = |(i, ch): (usize, char)| Letter {
            ch,
            at: MS * (i as u64 * gap) as u32,
            missed: ch == 'x',
        };
        text.chars().enumerate().map(letter).collect()
    }

    const AVERAGES: Averages = Averages { avg: 118.0, raw: 124.0 };

    #[test]
    fn pace_marks_the_average_and_raw_in_every_band() {
        let words = "the quick brown fox jumps over the lazy dog ".repeat(3);
        let mut letters = steady(&words, 100);
        let mut late = Duration::ZERO;
        for (i, l) in letters.iter_mut().enumerate() {
            late += MS * 60 * (i as u32 / 20 % 2);
            l.at += late;
        }
        let averages = Averages { avg: 90.0, raw: 300.0 };
        let plot = |width| -> (Vec<String>, Section) {
            let section = pace_plot(&letters, averages, width, 100);
            (section.iter().map(text).collect(), section)
        };
        let (rows, section) = plot(70);
        let count = |rows: &[String], s: &str| {
            rows.iter().filter(|r| r.contains(s)).count()
        };
        let bands = count(&rows, "└");
        assert!(bands > 1);
        for mark in [" 90 ┤", "300 ┿"] {
            assert_eq!(count(&rows, mark), bands, "{mark}: {rows:#?}");
        }
        for name in ["avg", "raw"] {
            assert_eq!(count(&rows, name), 1, "in the title: {rows:#?}");
        }
        let fits = |rows: &[String], width| {
            rows.iter().all(|r| r.chars().count() <= width)
        };
        assert!(fits(&rows, 70), "{rows:#?}");
        let avg = section.iter().find(|l| text(l).contains(" 90 ┤")).unwrap();
        let dim = |s: &&Span| s.style.add_modifier.contains(Modifier::DIM);
        let level = avg.spans.iter().find(dim).unwrap();
        let mut dots = level.content.chars();
        let dot = dots.next().unwrap();
        assert!("⠉⠒⠤⣀".contains(dot) && dots.all(|c| c == dot), "{level:?}");
        assert!(avg.spans.iter().any(|s| !dim(&s) && s.content != " "));
        let title = format!(
            "── Pace — wpm over 6 letters · {dot}{dot} avg 90 · ┿ raw 300 ─"
        );
        assert!(rows[0].starts_with(&title), "{rows:#?}");
        assert_eq!(rows[0].chars().count(), 70);
        let stroke = section[0].spans.iter().find(dim).unwrap();
        assert_eq!(stroke.content, dot.to_string().repeat(2));
        let (narrow, _) = plot(40);
        assert_eq!(narrow[0], rule("Pace — wpm over 6 letters", 40));
        let least = title.chars().count() - 1;
        let named = |width| plot(width as u16).0[0].contains("avg 90");
        assert!(named(least) && !named(least - 1), "whole or not at all");
        assert!(fits(&narrow, 40), "{narrow:#?}");
        assert!(count(&narrow, &dot.to_string().repeat(3)) > 0);
    }

    #[test]
    fn the_average_gives_way_to_the_pace() {
        let mut letters = steady("one downside of migration mode", 80);
        for (i, l) in letters.iter_mut().enumerate() {
            l.at += MS * 100 * (i as u32).saturating_sub(15);
        }
        let row = |avg, raw| -> (Vec<String>, usize) {
            let section = pace_plot(&letters, Averages { avg, raw }, 70, 20);
            let rows = section[1..=BAND_ROWS].iter().map(text);
            let rows: Vec<String> = rows.collect();
            let at = rows
                .iter()
                .position(|r| r.starts_with(&format!("{avg:>3} ")))
                .unwrap();
            (rows, at)
        };
        let (rows, at) = row(100.0, 108.0);
        assert!(rows[at].starts_with("100 ┤⠒⠒⠒"), "{rows:#?}");
        assert!(rows[at - 1].starts_with("108 ┿"), "{rows:#?}");
        let (rows, at) = row(100.0, 100.0);
        assert!(rows[at].starts_with("100 ┿"), "{rows:#?}");
        let (rows, at) = row(20.0, 30.0);
        assert_eq!(at, BAND_ROWS - 1, "all of it faster: {rows:#?}");
    }

    #[test]
    fn a_pace_at_the_average_runs_along_its_line() {
        // 100 ms a letter is 120 wpm.
        let letters = steady("the quick brown fox", 100);
        let averages = Averages { avg: 120.0, raw: 140.0 };
        let section = pace_plot(&letters, averages, 70, 20);
        let rows = &section[1..=BAND_ROWS];
        let traced = |l: &&Line| {
            text(l).chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
        };
        let inked: Vec<&Line> = rows.iter().filter(traced).collect();
        let [line] = inked[..] else { panic!("one row: {rows:#?}") };
        assert!(text(line).starts_with("120 ┤⠒⠒⠒"), "{line:?}");
        let dim = |s: &&Span| s.style.add_modifier.contains(Modifier::DIM);
        let dimmed: Vec<&str> =
            line.spans.iter().filter(dim).map(|s| &*s.content).collect();
        assert!(dimmed.is_empty(), "the pace hides it: {dimmed:?}");
    }

    #[test]
    fn pace_labels_every_row_over_the_text() {
        let letters = steady("the quick brown fox", 100);
        let section = pace_plot(&letters, AVERAGES, 60, 20);
        let rows: Vec<String> = section.iter().map(text).collect();
        assert!(rows[0].starts_with("── Pace — wpm over 6 letters · "));
        assert_eq!(rows[0].chars().count(), 60);
        assert_eq!(rows.len(), 1 + BAND_ROWS + 1, "one band");
        let labels: Vec<&str> = rows[1..=BAND_ROWS]
            .iter()
            .map(|r| r.split(['┤', '┿', '└']).next().unwrap().trim())
            .collect();
        assert!(labels.iter().all(|l| l.parse::<u64>().is_ok()), "{labels:?}");
        assert!(rows.last().unwrap().ends_with("└the quick brown fox"));
        let fox =
            section.last().unwrap().spans.iter().find(|s| s.content == "x");
        assert!(fox.unwrap().style.add_modifier.contains(Modifier::UNDERLINED));
    }

    #[test]
    fn long_texts_wrap_between_words_as_far_as_room_allows() {
        let letters = steady("alpha beta gamma delta epsilon zeta", 120);
        let rows = |room| -> Vec<String> {
            pace_plot(&letters, AVERAGES, 20, room).iter().map(text).collect()
        };
        let all = rows(100);
        let texts: Vec<&String> =
            all.iter().filter(|r| r.contains('└')).collect();
        let words: Vec<&str> =
            texts.iter().map(|r| r.split('└').nth(1).unwrap()).collect();
        assert_eq!(words, ["alpha beta ", "gamma delta ", "epsilon zeta"]);
        let band = BAND_ROWS + 1;
        let gaps: Vec<usize> =
            (1..all.len()).filter(|&i| all[i].is_empty()).collect();
        assert_eq!(gaps, [1 + band, 2 + 2 * band], "a blank row apart");
        let two = rows(2 * band + 1);
        assert_eq!(two.len(), 1 + 2 * band + 1, "{two:#?}");
        assert!(two.last().unwrap().ends_with("gamma delta …"));
        let cut = rows(BAND_ROWS + 1);
        assert_eq!(cut.len(), 1 + BAND_ROWS + 1);
        assert!(cut.last().unwrap().ends_with("alpha beta …"), "{cut:?}");
        let full = steady(&"ab ".repeat(30), 120);
        let full = pace_plot(&full, AVERAGES, 20, 1);
        let last = text(full.last().unwrap());
        assert!(last.ends_with("ab…"), "{last:?}");
        assert_eq!(last.chars().count(), 20, "{last:?}");
    }

    fn blank<'a>(report: &'a Report, typos: &'a Typos) -> Page<'a> {
        Page {
            report,
            letters: &[],
            spots: &[],
            typos,
            misses: None,
            versus: None,
            now: DateTime::default(),
            layout: Layout::Qwerty,
            theme: Theme::default(),
            title: "english",
            incognito: false,
            retry: false,
            completed: true,
            notice: None,
            offered: Keys::default(),
        }
    }

    fn past(wpm: f64, when: &str) -> Past {
        Past::from(&Record {
            v: 1,
            at: when.into(),
            meta: Meta { layout: "qwerty".into(), ..Meta::default() },
            completed: true,
            elapsed_ms: 0,
            wpm,
            raw_wpm: wpm,
            accuracy: 0.98,
            words: Vec::new(),
            typed: Vec::new(),
            keys: Vec::new(),
            flags: Default::default(),
        })
    }

    /// The comparison of [`report`], 13:00 on 14 December, with `history`.
    fn compared(
        history: &[Past],
        width: u16,
        page: fn(Page) -> Page,
    ) -> Vec<String> {
        let now = DateTime::parse_from_rfc3339("2026-12-14T13:00:00+01:00");
        let now = now.unwrap();
        let meta = Meta { layout: "qwerty".into(), ..Meta::default() };
        let v = crate::versus::versus(history, &meta, 10, now).unwrap();
        let (report, typos) = (report(), Typos::default());
        let shown = Page { now, ..blank(&report, &typos) };
        versus(&page(shown), &v, width)
    }

    #[test]
    fn versus_sets_a_test_against_the_few_before_it() {
        let history = [
            past(80.0, "2026-11-12T13:00:00+01:00"),
            past(58.0, "2026-12-14T12:56:00+01:00"),
        ];
        let lines = compared(&history, 49, |page| page);
        assert!(lines[0].starts_with("── vs. last 2 ──"));
        assert_eq!(lines[1], "  WPM          64  ▼ −5  (avg 69)");
        assert_eq!(lines[2], "  Accuracy   96.8  ▼ −1.2  (avg 98.0)");
        assert_eq!(lines[3], "  Today        61  · 2 tests");
        assert_eq!(lines[4], "  Previous     58  · 4 min ago");
        assert_eq!(lines[5], "  Best         80  · 32 d ago");
    }

    #[test]
    fn versus_calls_what_is_within_the_spread_usual() {
        let on = |day: u32, wpm| {
            past(wpm, &format!("2026-12-{day:02}T13:00:00+01:00"))
        };
        let near = [60.0, 70.0, 60.0, 70.0, 65.0].map(|w| on(12, w));
        let lines = compared(&near, 49, |page| page);
        assert_eq!(lines[1], "  WPM          64  as usual  (usually 60–70)");
        assert_eq!(
            lines[2], "  Accuracy   96.8  ▼ −1.2    (usually 98.0–98.0)",
            "each was 98.0"
        );
        assert_eq!(lines[3], "  Today        64  · 1 test  (week before 65)");
        let short = compared(&near, 44, |page| page);
        assert_eq!(short[2], "  Accuracy   96.8  ▼ −1.2    (98.0–98.0)");
        let far = [80.0, 82.0, 78.0, 80.0, 80.0].map(|w| on(12, w));
        let lines = compared(&far, 49, |page| page);
        assert_eq!(lines[1], "  WPM          64  ▼ −16     (usually 79–81)");
        let usual = Usual { mean: 99.0, spread: Some(2.0) };
        let topped = against(98.0, usual, 1, 100.0);
        assert_eq!(topped, " 98.0  as usual  (usually 97.0–100.0)");
    }

    #[test]
    fn a_test_the_stats_leave_out_is_no_part_of_the_day() {
        let today = [past(80.0, "2026-12-14T09:00:00+01:00")];
        for left_out in [
            (|p| Page { incognito: true, ..p }) as fn(Page) -> Page,
            |p| Page { retry: true, ..p },
            |p| Page { completed: false, ..p },
        ] {
            let lines = compared(&today, 49, left_out);
            assert_eq!(lines[3], "  Today        80  · 1 test");
        }
        let before = [past(80.0, "2026-12-13T09:00:00+01:00")];
        let lines = compared(&before, 49, |p| Page { retry: true, ..p });
        assert!(!lines.iter().any(|l| l.contains("Today")), "{lines:?}");
    }

    #[test]
    fn ago_takes_the_largest_whole_unit() {
        let ago = |s| ago(chrono::TimeDelta::seconds(s));
        assert_eq!(ago(30), "just now");
        assert_eq!(ago(3599), "59 min ago");
        assert_eq!(ago(7200), "2 h ago");
        assert_eq!(ago(200_000), "2 d ago");
    }

    #[test]
    fn pace_without_letters_says_so() {
        let rows = pace_plot(&steady("a", 100), AVERAGES, 60, 20);
        assert_eq!(text(&rows[1]).trim(), "(no data)");
    }

    #[test]
    fn typos_show_count_cause_and_the_words_that_fit() {
        let found =
            typed(&["pour", "vous", "tout", "do"], "piur vius tiut k<do");
        let section = typos(&found, 49);
        let head = text(&section[0]);
        assert!(head.starts_with("── Typos ───"), "{head}");
        assert!(head.ends_with("── 1 of 4 corrected"), "{head}");
        assert_eq!(head.chars().count(), 47);
        assert_eq!(text(&section[1]), "  pair ×    why  words");
        assert_eq!(
            text(&section[2]),
            "  o→i  ×3   A    pour pi · vous vi · tout ti"
        );
        assert_eq!(text(&section[3]), "  d→k  ×1   M    do k");
        assert_eq!(section.len(), 4, "no legend under them");
        let wrong = section[2].spans.last().unwrap();
        assert_eq!(wrong.content, "i");
        assert!(wrong.style.add_modifier.contains(Modifier::UNDERLINED));
        let narrow = text(&typos(&found, 33)[2]);
        assert_eq!(narrow, "  o→i  ×3   A    pour pi");
    }

    #[test]
    fn a_space_typed_early_has_no_wrong_letter_to_mark() {
        let found = typed(&["as", "ox"], "a ");
        let section = typos(&found, 49);
        assert_eq!(text(&section[2]), "  s→␣  ×1   N    as a");
        assert_eq!(text(&typos(&Typos::default(), 49)[1]), " (none)");
    }

    #[test]
    fn rankings_list_entries_or_none() {
        let r = report();
        assert_eq!(worst_keys(&r)[1], " o    18%  3/17");
        assert_eq!(error_bigrams(&r)[1], " qu   2/4");
        assert_eq!(top_typos(&r)[1], " o→i  ×2");
        assert_eq!(slow_bigrams(&r)[1], " (none)");
        assert_eq!(rule("Typos", 12), "── Typos ───");
    }

    #[test]
    fn tiles_darken_with_trouble_unless_the_theme_is_dark() {
        let worst = &keyboard::legend(Measure::Errors)[4..];
        let bg = |theme| tile_line(0, worst, theme).spans[1].style.bg;
        assert_eq!(bg(Theme::Light), Some(Color::Indexed(236)));
        assert_eq!(bg(Theme::Dark), Some(Color::Indexed(255)));
    }

    fn screen(width: u16, height: u16, offered: Keys) -> Vec<String> {
        let report = report();
        let letters = steady("the quick brown fox jumps", 150);
        let spots = [spot(('q', 'u'), 2, 290, 350)];
        let typos = typed(&["pour"], "pi");
        let page = Page {
            letters: &letters,
            spots: &spots,
            incognito: offered.incognito == Some(true),
            offered,
            ..blank(&report, &typos)
        };
        render(width, height, |f| draw(f, &page))
    }

    #[test]
    fn footer_offers_what_the_test_allows() {
        let footer = |keys| screen(100, 30, keys).pop().unwrap();
        let all = footer(Keys {
            past: false,
            resume: true,
            incognito: Some(false),
            read: true,
        });
        assert!(all.contains(" r retry · n/tab new test · c continue · p "));
        assert!(all.contains("o text · O read · i incognito ○ · q quit"));
        let every = Keys {
            past: false,
            resume: true,
            incognito: Some(false),
            read: true,
        };
        let narrow = screen(80, 30, every).pop().unwrap();
        assert!(narrow.contains(" r retry  n/tab new  c continue"), "{narrow}");
        assert!(narrow.contains("i incog ○  q quit"), "it all fits: {narrow}");
        let flagged = Keys { incognito: Some(true), ..Keys::default() };
        let bare = Keys { incognito: Some(false), ..flagged };
        let (on, off) = (footer(flagged), footer(bare));
        assert!(on.contains("o text · i incognito ● · q quit"), "{on}");
        assert_eq!(on.replace('●', "○"), off, "only the mark differs");
        let (on, off) = (screen(100, 30, flagged), screen(100, 30, bare));
        assert_eq!((on[1].trim(), off[1].trim()), ("incognito", ""));
        assert_eq!(on[0], off[0], "the title stays as it is");
        assert_eq!(on[2..29], off[2..29], "and so does all under the line");
        let bare = footer(Keys::default());
        assert!(bare.contains("p practice · o text · q quit"), "{bare}");
    }

    #[test]
    fn sections_sit_two_abreast_under_aligned_rules() {
        let rows = screen(100, 31, Keys::default());
        let at = |needle: &str| {
            let row = rows.iter().position(|r| r.contains(needle));
            let col = row.and_then(|y| rows[y].find(needle));
            row.zip(col).unwrap_or_else(|| panic!("no {needle}: {rows:#?}"))
        };
        assert!(rows[0].contains("oui · english"));
        let pairs = [
            ("── Weak spots", "── Typos"),
            ("── Keyboard — speed", "── Keyboard — errors"),
        ];
        let (results, pace) = (at("── Results"), at("── Pace"));
        assert_eq!(results.1, 0);
        let beside: String = rows[results.0].chars().skip(50).collect();
        assert!(beside.trim().is_empty(), "nothing beside it: {beside}");
        assert_eq!(pace.1, 0);
        assert!(rows[pace.0].trim_end().chars().count() > 90, "across");
        assert!(pace.0 > results.0 && pace.0 < at("── Weak spots").0);
        let mut last = 0;
        for (left, right) in pairs {
            let ((row, col), (beside, across)) = (at(left), at(right));
            assert_eq!((row, col), (beside, 0), "{left} beside {right}");
            assert!(across > 50 && row > last, "{right} at {across}");
            last = row;
        }
        assert!(at(" clean ").0 < rows.len() - 1, "legends above the footer");
    }

    #[test]
    fn a_narrow_screen_stacks_the_sections() {
        let rows = screen(80, 70, Keys::default());
        let row = |needle: &str| {
            rows.iter().position(|r| r.starts_with(needle)).unwrap()
        };
        let order = [
            "── Results",
            "── Pace",
            "── Weak spots",
            "── Typos",
            "── Keyboard — speed",
            "── Keyboard — errors",
        ];
        let at: Vec<usize> = order.into_iter().map(row).collect();
        assert!(at.is_sorted(), "{at:?}");
        assert_eq!(screen(8, 2, Keys::default()).len(), 2, "cut, not a panic");
    }
}
