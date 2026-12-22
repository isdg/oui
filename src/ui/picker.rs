//! The recorded tests to pick one from: a line to filter them by, then a
//! row a test, newest first.

use chrono::{DateTime, FixedOffset};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{clock, MAX_WIDTH};
use crate::history::Record;

/// Columns of what kind of test a row was: "english text plain" fits.
const NAME: usize = 18;

/// The tests listed and where the list is.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    pub filter: &'a str,
    /// Those the filter keeps, in the order listed.
    pub tests: &'a [&'a Record],
    /// How many there are without it.
    pub of: usize,
    /// The one picked, as an index into `tests`.
    pub picked: usize,
    /// The first row shown when last drawn.
    pub first: usize,
    pub notice: Option<&'a str>,
}

/// The screen, scrolled no further than keeps the picked test in sight;
/// returns the first row shown and how many fit.
pub fn draw(frame: &mut Frame, page: &Page) -> (usize, usize) {
    use Constraint::{Fill, Length};

    let area = frame.area().centered_horizontally(Constraint::Max(MAX_WIDTH));
    let [header, filter, _, columns, list, footer] = Layout::vertical([
        Length(1),
        Length(1),
        Length(1),
        Length(1),
        Fill(1),
        Length(1),
    ])
    .areas(area);
    frame.render_widget(
        Line::from(vec![" oui".bold(), " · results".into()]),
        header,
    );
    let typed = vec![" / ".dim(), page.filter.into(), "▏".dim()];
    frame.render_widget(Line::from(typed), filter);
    let count = format!("{} of {} ", page.tests.len(), page.of);
    frame.render_widget(Line::from(count).dim().right_aligned(), filter);
    let titles = "   when           wpm   acc  time  test";
    frame.render_widget(Line::from(titles).dim(), columns);

    let height = usize::from(list.height);
    let last = page.tests.len().saturating_sub(height);
    let least = (page.picked + 1).saturating_sub(height);
    let first = page.first.clamp(least, page.picked.max(least)).min(last);
    let shown = page.tests.iter().enumerate().skip(first).take(height);
    let mut day = None;
    for ((i, test), area) in shown.zip(list.rows()) {
        let at = at(test);
        let date = at.map(|at| at.date_naive());
        let row = Row { test, at, dated: i == first || date != day };
        day = date;
        let line = row.line(i == page.picked, usize::from(list.width));
        frame.render_widget(line, area);
    }
    if page.tests.is_empty() {
        frame.render_widget(Line::from("   (none)").dim(), list);
    }

    let keys = " ↵ open · ↑↓ ^n ^p move · type to filter · esc quit";
    frame.render_widget(Line::from(keys).dim(), footer);
    if let Some(notice) = page.notice {
        let notice = Line::from(format!("{notice} ")).red().right_aligned();
        frame.render_widget(notice, footer);
    }
    (first, height)
}

fn at(test: &Record) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(&test.at).ok()
}

struct Row<'a> {
    test: &'a Record,
    at: Option<DateTime<FixedOffset>>,
    /// Its day is shown: the first of the day, or of the screen.
    dated: bool,
}

impl Row<'_> {
    fn line(&self, picked: bool, width: usize) -> Line<'static> {
        let test = self.test;
        let format = |f: &str| {
            self.at.map_or(String::new(), |at| at.format(f).to_string())
        };
        let day = if self.dated { format("%y-%m-%d") } else { String::new() };
        let head = format!(
            " {} {day:<8} {:<5} {:>4.0}  {:>3.0}%  {:>4}  {} ",
            if picked { '▸' } else { ' ' },
            format("%H:%M"),
            test.wpm,
            test.accuracy * 100.0,
            clock(std::time::Duration::from_millis(test.elapsed_ms)),
            fitted(&test.meta.name(), NAME),
        );
        let marks = marks(test);
        let used = Span::raw(&head).width() + Span::raw(&marks).width();
        let text = fitted(&text(test), width.saturating_sub(used));
        let line = Line::from(vec![head.into(), text.into(), marks.dim()]);
        if picked {
            line.bold()
        } else {
            line
        }
    }
}

/// Why `oui stat` leaves the test out, if it does.
fn marks(test: &Record) -> String {
    let marks = [
        (test.incognito(), " ○"),
        (test.retry(), " retry"),
        (!test.completed, " stopped"),
    ];
    marks.iter().filter(|(on, _)| *on).map(|(_, mark)| *mark).collect()
}

/// Where the text of `test` is from, else how it starts.
fn text(test: &Record) -> String {
    /// More words than a row holds.
    const START: usize = MAX_WIDTH as usize / 2;
    match &test.meta.cite {
        Some(cite) => cite.clone(),
        None => test.words[..test.words.len().min(START)].join(" "),
    }
}

/// `text` in `width` columns: cut with an ellipsis or padded.
fn fitted(text: &str, width: usize) -> String {
    let columns = |s: &str| Span::raw(s).width();
    let mut out = text.to_string();
    if columns(&out) > width {
        while columns(&out) + 1 > width && out.pop().is_some() {}
        if width > 0 {
            out.push('…');
        }
    }
    let pad = width.saturating_sub(columns(&out));
    out + &" ".repeat(pad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Flags, Meta, INCOGNITO, RETRY, VERSION};
    use crate::ui::render;

    fn test(at: &str, cite: Option<&str>) -> Record {
        Record {
            v: VERSION,
            at: at.into(),
            meta: Meta {
                source: "english".into(),
                mode: "text".into(),
                cite: cite.map(str::to_owned),
                ..Meta::default()
            },
            completed: true,
            elapsed_ms: 18_823,
            wpm: 91.2,
            raw_wpm: 93.7,
            accuracy: 0.993,
            words: vec!["some".into(), "words".into()],
            typed: vec![],
            keys: vec![],
            flags: Flags::default(),
        }
    }

    fn screen(tests: &[&Record], picked: usize, first: usize) -> Vec<String> {
        let page =
            Page { filter: "dan", tests, of: 9, picked, first, notice: None };
        render(80, 8, |f| _ = draw(f, &page))
    }

    #[test]
    fn a_row_tells_when_how_fast_and_what() {
        let a =
            test("2026-12-22T21:53:10+01:00", Some("danluu, Android (2017)"));
        let mut b = test("2026-12-22T09:12:00+01:00", None);
        b.flags.set(INCOGNITO, true);
        b.flags.set(RETRY, true);
        b.completed = false;
        let c = test("2026-12-21T09:12:00+01:00", None);
        let rows = screen(&[&a, &b, &c], 1, 0);
        assert!(rows[1].starts_with(" / dan▏"), "{rows:#?}");
        assert!(rows[1].ends_with("3 of 9 "), "{rows:#?}");
        let row =
            "   26-12-22 21:53   91   99%  0:18  english text       danluu,";
        assert!(rows[4].starts_with(row), "{rows:#?}");
        assert!(rows[5].starts_with(" ▸          09:12 "), "same day");
        assert!(rows[5].contains("some wor…"), "{rows:#?}");
        assert!(rows[5].ends_with(" ○ retry stopped"), "{rows:#?}");
        assert!(rows[6].starts_with("   26-12-21 "), "{rows:#?}");
    }

    #[test]
    fn the_list_scrolls_to_the_picked_test() {
        let tests: Vec<Record> = (10..20)
            .map(|h| test(&format!("2026-12-22T{h}:00:00+01:00"), None))
            .collect();
        let tests: Vec<&Record> = tests.iter().collect();
        let hours = |picked, first| -> Vec<String> {
            let rows = screen(&tests, picked, first);
            let hour = |r: &String| r.chars().skip(12).take(2).collect();
            assert!(rows[4].contains("26-12-22"), "the day tops the screen");
            rows[4..7].iter().map(hour).collect()
        };
        assert_eq!(hours(0, 0), ["10", "11", "12"]);
        assert_eq!(hours(5, 0), ["13", "14", "15"]);
        assert_eq!(hours(5, 4), ["14", "15", "16"], "no needless scroll");
        assert_eq!(hours(1, 4), ["11", "12", "13"]);
        assert_eq!(hours(9, 20), ["17", "18", "19"]);
    }

    #[test]
    fn no_tests_or_no_room_is_no_panic() {
        assert!(screen(&[], 0, 0)[4].contains("(none)"));
        let a = test("not a time", Some("日本語の長い題名"));
        for (width, height) in [(1, 1), (20, 5), (52, 6)] {
            let page = Page {
                filter: "",
                tests: &[&a],
                of: 1,
                picked: 0,
                first: 0,
                notice: Some("gone"),
            };
            render(width, height, |f| _ = draw(f, &page));
        }
    }

    #[test]
    fn a_long_text_is_cut_by_columns() {
        assert_eq!(fitted("abcdef", 4), "abc…");
        assert_eq!(fitted("ab", 4), "ab  ");
        assert_eq!(fitted("日本語", 4), "日… ");
        assert_eq!(fitted("ab", 0), "");
    }
}
