//! The typing screen: at the centre the text, as a line that slides past the
//! cursor, wrapped as in ttyper, or both, with what it is over it and where
//! it is from under it.

use std::cmp::Ordering;
use std::num::NonZeroU16;
use std::ops::Range;
use std::time::Instant;

use clap::ValueEnum;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};
use ratatui::Frame;

use super::glide::Glide;
use super::{clock, fitted};
use crate::session::Session;

/// Words either side of the cursor the slider lays out at least.
const REACH: usize = 20;
/// Characters of a line unless told: a comfortable measure to read.
const MEASURE: NonZeroU16 = NonZeroU16::new(66).unwrap();
/// Columns of the text's border and padding.
const CHROME: u16 = 4;
/// Lines shown over and under the one typed in the scrolling view.
const AROUND: u16 = 1;
/// Rows of the least box that holds a line of text.
const BOXED_LINE: u16 = 3;

/// How the text to type is shown.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// One line that slides, the cursor staying at its centre.
    #[default]
    Slide,
    /// The whole text, the cursor moving along it.
    #[value(alias = "plain")]
    Page,
    /// The sliding line, and the whole text under it.
    Both,
    /// The text wrapped, moving up a line at a time: the one typed stays in
    /// the middle, between the one before it and the one after.
    Scroll,
}

/// How the typing screen looks: its view, and the characters a line of the
/// text holds at most, which is as wide as the sliding line gets too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub view: View,
    pub wrap: NonZeroU16,
}

impl Look {
    /// The look as far as it is set, the rest by default.
    pub fn new(view: Option<View>, wrap: Option<NonZeroU16>) -> Self {
        Look { view: view.unwrap_or_default(), wrap: wrap.unwrap_or(MEASURE) }
    }

    /// Columns the screen takes at most.
    fn width(self) -> u16 {
        self.wrap.get().saturating_add(CHROME + 1)
    }
}

impl Default for Look {
    fn default() -> Self {
        Look::new(None, None)
    }
}

/// The screen; `cite` names where the text is from, under it, and
/// `glide` carries the sliding line over jumps between frames.
pub fn draw(
    frame: &mut Frame,
    s: &Session,
    look: Look,
    glide: &mut Glide,
    now: Instant,
    title: &str,
    cite: Option<&str>,
) {
    use Constraint::{Fill, Length};

    let view = look.view;
    let width = Constraint::Max(look.width());
    let area = frame.area().centered_horizontally(width);
    let room = area.height.saturating_sub(2);
    let cite = cite.filter(|_| room > BOXED_LINE);
    let under = u16::from(cite.is_some());
    let (line, text) = heights(s, view, area.width, room - under);
    let [_, header, band, page, source, _, footer] = Layout::vertical([
        Fill(1),
        Length(1),
        Length(line),
        Length(text),
        Length(under),
        Fill(1),
        Length(1),
    ])
    .areas(area);
    draw_header(frame, header, s, now, title);
    if line > 0 {
        draw_slider(frame, band, s, glide, now);
    }
    if text > 0 {
        draw_text(frame, page, s, view == View::Scroll);
    }
    if let Some(cite) = cite {
        let width = usize::from(source.width.saturating_sub(2));
        let cite = format!("{} ", fitted(cite, width).trim_end());
        let cite = Line::from(cite).italic().right_aligned();
        frame.render_widget(cite, source);
    }
    if !s.started() {
        let keys = " esc results · tab restart · ctrl-c quit";
        frame.render_widget(Line::from(keys).dim(), footer);
    }
}

/// Rows the boxes of the sliding line and of the wrapped text take of the
/// `room`, 0 for one not shown: the text gives way where both do not fit.
fn heights(s: &Session, view: View, width: u16, room: u16) -> (u16, u16) {
    let left = room.saturating_sub(BOXED_LINE);
    match view {
        View::Slide => (BOXED_LINE, 0),
        View::Page => (0, text_height(s, width, room)),
        View::Both if left < BOXED_LINE => (BOXED_LINE, 0),
        View::Both => (BOXED_LINE, text_height(s, width, left)),
        View::Scroll => (0, (BOXED_LINE + 2 * AROUND).min(room)),
    }
}

/// The title, then how far the test is, or the time it has left, and its
/// misses. No speed: over a few seconds it jumps about, and the results
/// give it.
fn draw_header(
    frame: &mut Frame,
    area: Rect,
    s: &Session,
    now: Instant,
    title: &str,
) {
    let place = match s.limit() {
        Some(limit) => clock(limit.saturating_sub(s.elapsed(now))),
        None => format!("{}/{}", s.current(), s.words().len()),
    };
    let misses = match s.slips().len() {
        0 => String::new(),
        1 => " · 1 miss".to_string(),
        n => format!(" · {n} misses"),
    };
    let left = Line::from(vec![" oui".bold(), format!(" · {title}").into()]);
    let right = Line::from(format!(" {place}{misses} ")).right_aligned();
    frame.render_widget(left, area);
    let width = u16::try_from(right.width()).unwrap_or(area.width);
    let [_, corner] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)])
            .areas(area);
    frame.render_widget(right, corner);
}

/// One line scrolled so the cursor sits at its centre, gliding there
/// when it jumps.
fn draw_slider(
    frame: &mut Frame,
    area: Rect,
    s: &Session,
    glide: &mut Glide,
    now: Instant,
) {
    let cur = s.current();
    // A word takes two columns or more, and each side is half the width.
    let reach = REACH.max(usize::from(area.width.div_ceil(4)));
    let from = cur.saturating_sub(reach);
    let to = (cur + reach + 1).min(s.words().len());
    let before = |end| (0..end).map(|i| width(s, i) + 1).sum::<usize>();
    let cursor = before(cur) + s.input().chars().count();
    let at = glide.follow(cursor, now).saturating_sub(before(from));
    let mut spans = Vec::new();
    for i in from..to {
        spans.extend(word(s, i));
        spans.push(space(s, i));
    }
    slide(frame, area, spans, at);
}

/// A line in a bordered stripe, slid so that its character `at` sits at
/// the centre.
pub(super) fn slide(
    frame: &mut Frame,
    area: Rect,
    mut line: Vec<Span<'static>>,
    at: usize,
) {
    let block = Block::bordered();
    let half = usize::from(block.inner(area).width / 2);
    line.insert(0, Span::raw(" ".repeat(half)));
    let scroll = u16::try_from(at).unwrap_or(u16::MAX);
    let slider = Paragraph::new(Line::from(line)).scroll((0, scroll));
    frame.render_widget(slider.block(block), area);
}

/// Rows the text's box takes: as many as its words, up to the `room`. It
/// never changes as they are typed: a word that overflows onto another
/// line scrolls, and a timed text, which grows, has half the room.
fn text_height(s: &Session, width: u16, room: u16) -> u16 {
    if s.limit().is_some() {
        return room.div_ceil(2).max(BOXED_LINE).min(room);
    }
    let widths: Vec<usize> =
        s.words().iter().map(|w| width_as_typed(w, None)).collect();
    let max = line_width(width.saturating_sub(CHROME));
    let lines = page_lines(&widths, max).len();
    u16::try_from(lines + 2).unwrap_or(room).min(room)
}

/// Columns of a line of text, one kept free for the cursor after a word.
fn line_width(inner: u16) -> usize {
    usize::from(inner.saturating_sub(1)).max(1)
}

/// A line of the page: whole words, or a part of one too wide for a line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PageLine {
    words: Range<usize>,
    /// Which stretch of `max` characters, of a word broken over lines.
    part: Option<usize>,
}

/// The lines words of `widths` take, none wider than `max`.
fn page_lines(widths: &[usize], max: usize) -> Vec<PageLine> {
    let lines = wrap(widths, max).into_iter().flat_map(|words| {
        let parts = widths[words.start].div_ceil(max);
        let broken = parts > 1;
        (0..if broken { parts } else { 1 }).map(move |part| PageLine {
            words: words.clone(),
            part: broken.then_some(part),
        })
    });
    lines.collect()
}

/// The whole text, wrapped and scrolled only as far as [`first_row`] needs,
/// or so that the line typed is `held` in the middle.
fn draw_text(frame: &mut Frame, area: Rect, s: &Session, held: bool) {
    let block = Block::bordered().padding(Padding::horizontal(1));
    let inner = block.inner(area);
    let widths: Vec<usize> =
        (0..s.words().len()).map(|i| width(s, i)).collect();
    let max = line_width(inner.width);
    let lines = page_lines(&widths, max);
    let cursor = |line: &PageLine| {
        let within = |part| {
            let last = widths[s.current()].saturating_sub(1);
            s.input().chars().count().min(last) / max == part
        };
        line.words.contains(&s.current()) && line.part.is_none_or(within)
    };
    let at = lines.iter().position(cursor).unwrap_or(lines.len());
    let height = usize::from(inner.height);
    let (blank, first) = match held {
        true => {
            let over = height.saturating_sub(1) / 2;
            (over.saturating_sub(at), at.saturating_sub(over))
        }
        false => (0, first_row(at, lines.len(), height)),
    };
    let render = |line: &PageLine| {
        let mut spans = Vec::new();
        for i in line.words.clone() {
            let word = word(s, i);
            match line.part {
                Some(part) => spans.extend(stretch(word, part * max, max)),
                None => spans.extend(word),
            }
            if line.part.is_none_or(|part| (part + 1) * max >= widths[i]) {
                spans.push(space(s, i));
            }
        }
        Line::from(spans)
    };
    let blank = std::iter::repeat_n(Line::default(), blank);
    let shown = blank.chain(lines.iter().skip(first).map(render));
    let shown: Vec<Line> = shown.take(height).collect();
    frame.render_widget(Paragraph::new(shown).block(block), area);
}

/// The `len` characters of `spans` from character `from`.
fn stretch(
    spans: Vec<Span<'static>>,
    from: usize,
    len: usize,
) -> Vec<Span<'static>> {
    let chars = spans.iter().flat_map(|span| {
        let style = span.style;
        span.content.chars().map(move |c| Span::styled(c.to_string(), style))
    });
    chars.skip(from).take(len).collect()
}

/// The top line to show: the first while the text fits, else the one above
/// the current line, if there is room for both, but never so low that the
/// panel's bottom goes empty.
fn first_row(current: usize, rows: usize, height: usize) -> usize {
    let above = usize::from(height > 1);
    current.saturating_sub(above).min(rows.saturating_sub(height))
}

/// Columns word `i` takes: its target, or what was typed for it if that
/// overflows it.
fn width(s: &Session, i: usize) -> usize {
    let typed = match i.cmp(&s.current()) {
        Ordering::Less => Some(s.typed()[i].as_str()),
        Ordering::Equal => Some(s.input()),
        Ordering::Greater => None,
    };
    width_as_typed(&s.words()[i], typed)
}

/// The space after word `i`, under the cursor once the word is typed out.
fn space(s: &Session, i: usize) -> Span<'static> {
    let typed = s.input().chars().count();
    let due = i == s.current() && typed >= s.words()[i].chars().count();
    let style = Style::new();
    Span::styled(" ", if due { style.reversed() } else { style })
}

/// Word `i`: faded once typed, but for its misses, so that what is still to
/// type stands out; the current one is bold and carries the cursor.
fn word(s: &Session, i: usize) -> Vec<Span<'static>> {
    let target = &s.words()[i];
    let hit = Style::new().dim();
    match i.cmp(&s.current()) {
        Ordering::Less => as_typed(target, Some(&s.typed()[i]), hit),
        Ordering::Greater => vec![Span::raw(target.to_string())],
        Ordering::Equal => {
            let typed = s.input().chars().count();
            let mut spans = typed_spans(target, s.input(), hit);
            for (j, c) in target.chars().enumerate().skip(typed) {
                let style = Style::new().bold();
                let style = if j == typed { style.reversed() } else { style };
                spans.push(Span::styled(c.to_string(), style));
            }
            spans
        }
    }
}

/// Columns a word takes once typed: its target, or the input if longer.
pub(super) fn width_as_typed(target: &str, typed: Option<&str>) -> usize {
    let typed = typed.map_or(0, |t| t.chars().count());
    target.chars().count().max(typed)
}

/// A word as it was typed: whole and styled as a `hit` when right, else
/// character by character, with the characters never typed dimmed and
/// underlined; a word not typed at all is dimmed.
pub(super) fn as_typed(
    target: &str,
    typed: Option<&str>,
    hit: Style,
) -> Vec<Span<'static>> {
    let Some(typed) = typed else {
        return vec![Span::styled(target.to_string(), Style::new().dim())];
    };
    if typed == target {
        return vec![Span::styled(target.to_string(), hit)];
    }
    let mut spans = typed_spans(target, typed, hit);
    let rest: String = target.chars().skip(typed.chars().count()).collect();
    if !rest.is_empty() {
        spans.push(Span::styled(rest, Style::new().red().dim().underlined()));
    }
    spans
}

/// The typed part of a word: target characters styled `hit` when they were
/// and red when missed, then any overflow as typed.
fn typed_spans(target: &str, input: &str, hit: Style) -> Vec<Span<'static>> {
    let mut want = target.chars();
    let span = |c: char| match want.next() {
        Some(w) if w == c => Span::styled(w.to_string(), hit),
        Some(w) => Span::styled(w.to_string(), Style::new().red()),
        None => Span::styled(c.to_string(), Style::new().light_red()),
    };
    input.chars().map(span).collect()
}

/// Greedy word wrap: the word ranges of each line, none wider than `max`
/// unless a single word is.
pub(super) fn wrap(widths: &[usize], max: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (i, &w) in widths.iter().enumerate() {
        if i > start && used + 1 + w > max {
            rows.push(start..i);
            (start, used) = (i, 0);
        }
        used += if i > start { 1 + w } else { w };
    }
    if start < widths.len() {
        rows.push(start..widths.len());
    }
    rows
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::session::Input;
    use crate::ui::render;

    fn session(words: &[&str], keys: &str) -> Session {
        let words = words.iter().map(|w| w.to_string()).collect();
        let mut s = Session::new(words, None);
        let now = Instant::now();
        keys.chars().for_each(|c| s.apply(Input::Char(c), now));
        s
    }

    fn look(view: View) -> Look {
        Look { view, ..Look::default() }
    }

    #[test]
    fn wrapped_lines_hold_66_characters_unless_told() {
        let s = session(&["abcd"; 60], "");
        let widest = |look: Look, width| {
            let (glide, now) = (&mut Glide::default(), Instant::now());
            let rows = render(width, 24, |f| {
                draw(f, &s, look, glide, now, "en", None)
            });
            let boxes = boxes(&rows);
            let lines = boxes.last().unwrap().iter();
            lines.map(|l| l.chars().count()).max().unwrap()
        };
        for view in [View::Page, View::Both, View::Scroll] {
            let wrap = |n| Look::new(Some(view), NonZeroU16::new(n));
            assert_eq!(widest(look(view), 120), 64, "13 words, {view:?}");
            assert_eq!(widest(wrap(69), 120), 69, "exactly 14, {view:?}");
            assert_eq!(widest(wrap(68), 120), 64);
            assert_eq!(widest(wrap(4), 120), 4);
            assert_eq!(widest(wrap(u16::MAX), 120), 114, "all there is");
            assert_eq!(widest(look(view), 40), 34, "a narrow terminal");
        }
    }

    #[test]
    fn every_view_is_as_wide_as_a_line_of_text() {
        let s = session(&["abcd"; 60], "");
        let width = |look: Look, columns| {
            let (glide, now) = (&mut Glide::default(), Instant::now());
            let rows = render(columns, 24, |f| {
                draw(f, &s, look, glide, now, "en", None)
            });
            let border = rows[top(&rows)].trim();
            border.chars().count()
        };
        for &view in View::value_variants() {
            assert_eq!(width(look(view), 120), 71, "{view:?}");
            assert_eq!(width(look(view), 50), 50, "{view:?}");
            let wide = Look::new(Some(view), NonZeroU16::new(95));
            assert_eq!(width(wide, 120), 100, "{view:?}");
        }
    }

    #[test]
    fn short_words_fill_a_wide_slider() {
        let typed = "a ".repeat(100);
        let s = session(&["a"; 200], &typed);
        let look = Look::new(None, NonZeroU16::new(150));
        let (glide, now) = (&mut Glide::default(), Instant::now());
        let rows =
            render(200, 9, |f| draw(f, &s, look, glide, now, "en", None));
        let line = &boxes(&rows)[0][0];
        assert!(line.chars().count() >= 152, "{line}");
    }

    #[test]
    fn wrap_breaks_before_overflowing_words() {
        assert_eq!(wrap(&[2, 2, 2], 5), [0..2, 2..3]);
        assert_eq!(wrap(&[9, 1], 5), [0..1, 1..2]);
        assert_eq!(wrap(&[], 5), []);
    }

    #[test]
    fn text_that_fits_never_scrolls() {
        assert_eq!(first_row(3, 4, 9), 0);
        assert_eq!(first_row(0, 0, 9), 0);
    }

    #[test]
    fn long_text_keeps_a_line_of_context_and_a_full_panel() {
        assert_eq!(first_row(5, 20, 4), 4);
        assert_eq!(first_row(19, 20, 4), 16);
        assert_eq!(first_row(0, 20, 4), 0);
    }

    #[test]
    fn a_box_of_one_line_shows_the_current_one() {
        assert_eq!((first_row(1, 2, 1), first_row(0, 2, 1)), (1, 0));
        let s = session(&["abcd", "efgh", "ijkl"], "abcdxx efgh i");
        let (glide, now) = (&mut Glide::default(), Instant::now());
        for height in [24, 5] {
            let rows = render(20, height, |f| {
                draw(f, &s, look(View::Page), glide, now, "en", None)
            });
            let text = rows.iter().find(|r| r.contains('│'));
            assert!(text.unwrap().contains("ijkl"), "{}", rows.join("\n"));
        }
    }

    /// Whether a cell of the screen is under the cursor.
    fn has_cursor(s: &Session, view: View, width: u16, height: u16) -> bool {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let (glide, now) = (&mut Glide::default(), Instant::now());
        let cite = Some("Austen, Emma (1815)");
        let screen =
            |f: &mut Frame| draw(f, s, look(view), glide, now, "en", cite);
        terminal.draw(screen).unwrap();
        let cells = &terminal.backend().buffer().content;
        let reversed = ratatui::style::Modifier::REVERSED;
        cells.iter().any(|c| c.modifier.contains(reversed))
    }

    #[test]
    fn the_cursor_never_leaves_the_screen() {
        let long = "x".repeat(70);
        let words = ["see", &long, "for", "more", "now"];
        let over = format!("see {long} for{} mo", "y".repeat(80));
        for keys in (0..=over.len()).map(|n| &over[..n]) {
            let s = session(&words, keys);
            for (width, height) in [(80, 24), (40, 10), (40, 5), (12, 6)] {
                for &view in View::value_variants() {
                    assert!(
                        has_cursor(&s, view, width, height),
                        "{view:?} at {width}x{height} after {keys:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_timed_page_has_a_line_however_short_the_screen() {
        let words = vec!["abcd".to_string(); 60];
        let timed = Session::new(words, Some(Duration::from_secs(60)));
        for height in 5..30 {
            assert!(has_cursor(&timed, View::Page, 80, height), "{height}");
        }
    }

    #[test]
    fn a_word_wider_than_the_page_is_broken_over_lines() {
        let s = session(&["ab", "cdefghijklmno", "pq"], "");
        let page = |height| {
            let glide = &mut Glide::default();
            render(11, height, |f| {
                draw(f, &s, look(View::Page), glide, Instant::now(), "en", None)
            })
        };
        let rows = page(12);
        let text = rows.iter().filter(|r| r.contains('│'));
        let text: Vec<&str> =
            text.map(|r| r.trim_matches(['│', ' '])).collect();
        assert_eq!(text, ["ab", "cdefgh", "ijklmn", "o", "pq"]);
    }

    #[test]
    fn overflow_widens_a_word_while_and_after_it_is_typed() {
        let s = session(&["ab", "cd"], "abxy");
        assert_eq!((width(&s, 0), width(&s, 1)), (4, 2));
        let s = session(&["ab", "cd"], "abxy ");
        assert_eq!((width(&s, 0), width(&s, 1)), (4, 2));
        assert_eq!(width_as_typed("ab", Some("abcd")), 4);
    }

    fn text(spans: &[Span]) -> Vec<String> {
        spans.iter().map(|s| s.content.to_string()).collect()
    }

    #[test]
    fn words_show_how_they_were_typed() {
        let hit = Style::new().green();
        assert_eq!(as_typed("ab", Some("ab"), hit)[0].style, hit);
        let wrong = as_typed("abc", Some("ax"), hit);
        assert_eq!(text(&wrong), ["a", "b", "c"]);
        assert_eq!(wrong[1].style, Style::new().red());
        assert_eq!(wrong[2].style, Style::new().red().dim().underlined());
        assert_eq!(
            text(&as_typed("ab", Some("abcd"), hit)),
            ["a", "b", "c", "d"]
        );
        assert_eq!(as_typed("ab", None, hit)[0].style, Style::new().dim());
    }

    #[test]
    fn a_passed_word_keeps_its_marks_character_by_character() {
        let s = session(&["abc", "de", "fg"], "axc de ");
        let missed = word(&s, 0);
        assert_eq!(text(&missed), ["a", "b", "c"]);
        let styles: Vec<Style> = missed.iter().map(|s| s.style).collect();
        let (hit, miss) = (Style::new().dim(), Style::new().red());
        assert_eq!(styles, [hit, miss, hit], "only the b is marked");
        assert_eq!(word(&s, 1), as_typed("de", Some("de"), hit));
        assert_eq!(word(&s, 2)[0].style, Style::new().bold().reversed());
    }

    #[test]
    fn typed_spans_show_targets_then_overflow() {
        let hit = Style::new().green();
        let spans = typed_spans("ab", "xbz", hit);
        let text: Vec<_> =
            spans.iter().map(|s| s.content.to_string()).collect();
        assert_eq!(text, ["a", "b", "z"]);
        assert_eq!(spans[0].style, Style::new().red());
        assert_eq!(spans[1].style, hit);
    }

    #[test]
    fn the_cursor_is_on_the_space_a_typed_word_is_owed() {
        let on = |keys, i| {
            let s = session(&["ab", "cd"], keys);
            space(&s, i).style == Style::new().reversed()
        };
        assert!(!on("a", 0) && on("ab", 0) && on("abx", 0));
        assert!(!on("ab", 1) && !on("ab ", 0));
        assert!(on("ab cx", 1), "after the last word too");
    }

    #[test]
    fn a_line_leaves_a_column_for_the_cursor() {
        let s = session(&["abcdef", "ghi"], "abcdef");
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(11, 4))
                .unwrap();
        terminal.draw(|f| draw_text(f, f.area(), &s, false)).unwrap();
        let cell = &terminal.backend().buffer()[(8, 1)];
        assert!(cell.modifier.contains(ratatui::style::Modifier::REVERSED));
    }

    #[test]
    fn the_box_fits_the_text_and_holds_still() {
        let words = ["abcd"; 10];
        let height = |s: &Session| text_height(s, 24, 19);
        assert_eq!(height(&session(&words, "")), 5, "four words a line");
        let overflown = session(&words, "abcdxxxxxxxxxxxxxxx");
        assert_eq!(height(&overflown), 5);
        assert_eq!(height(&session(&["abcd"; 90], "")), 19, "all the room");
        let words = words.map(str::to_owned).to_vec();
        let timed = Session::new(words, Some(Duration::from_secs(9)));
        assert_eq!(height(&timed), 10, "half of it, to grow in");
        assert_eq!(text_height(&timed, 0, 0), 0);
    }

    fn screen(s: &Session, glide: &mut Glide, now: Instant) -> Vec<String> {
        shown(s, View::Slide, glide, now)
    }

    fn shown(
        s: &Session,
        view: View,
        glide: &mut Glide,
        now: Instant,
    ) -> Vec<String> {
        let cite = Some("Austen, Emma (1815)");
        render(40, 15, |f| draw(f, s, look(view), glide, now, "english", cite))
    }

    /// The row of the box's top border.
    fn top(rows: &[String]) -> usize {
        rows.iter().position(|r| r.contains('┌')).unwrap()
    }

    /// The character at the centre of the slider.
    fn centre(s: &Session, glide: &mut Glide, now: Instant) -> Option<char> {
        let rows = screen(s, glide, now);
        rows[top(&rows) + 1].chars().nth(20)
    }

    #[test]
    fn slider_centres_the_cursor() {
        let s = session(&["ab", "cd", "ef"], "ab ");
        let at = centre(&s, &mut Glide::default(), Instant::now());
        assert_eq!(at, Some('c'));
    }

    #[test]
    fn slider_glides_over_a_skipped_word() {
        use crate::ui::glide::STEP;

        let (mut glide, t0) = (Glide::default(), Instant::now());
        let typed = session(&["abcdefgh", "ij"], "a");
        assert_eq!(centre(&typed, &mut glide, t0), Some('b'));
        let skipped = session(&["abcdefgh", "ij"], "a ");
        assert_eq!(
            centre(&skipped, &mut glide, t0),
            Some('e'),
            "a third of the way"
        );
        assert_eq!(centre(&skipped, &mut glide, t0 + STEP * 5), Some('i'));
        let back = session(&["ab", "cd"], "ab c");
        let mut settled = Glide::default();
        assert_eq!(centre(&back, &mut settled, t0), Some('d'));
    }

    #[test]
    fn each_view_shows_the_text_in_a_box_of_its_own() {
        let s = session(&["ab", "cd", "ef"], "ab c");
        for view in [View::Slide, View::Page] {
            let glide = &mut Glide::default();
            let rows = shown(&s, view, glide, Instant::now());
            let screen = rows.join("\n");
            assert_eq!(screen.matches('┌').count(), 1, "{screen}");
            assert_eq!(screen.matches("ab cd ef").count(), 1, "{screen}");
            let page = screen.contains("│ ab cd ef");
            assert_eq!(page, view == View::Page, "{screen}");
        }
    }

    #[test]
    fn the_names_are_next_to_the_box_at_the_centre() {
        let s = session(&["ab", "cd", "ef"], "ab c");
        for view in [View::Slide, View::Page] {
            let glide = &mut Glide::default();
            let rows = shown(&s, view, glide, Instant::now());
            let screen = rows.join("\n");
            let top = top(&rows);
            assert_eq!(top, 6, "{screen}");
            assert!(rows[top - 1].starts_with(" oui · english"), "{screen}");
            assert_eq!(rows[top + 2], format!("└{}┘", "─".repeat(38)));
            let under = rows[top + 3].trim_start();
            assert_eq!(under, "Austen, Emma (1815) ", "{screen}");
        }
    }

    /// The text of each row between borders, by its box.
    fn boxes(rows: &[String]) -> Vec<Vec<String>> {
        let mut boxes = Vec::new();
        for row in rows {
            if row.contains('┌') {
                boxes.push(Vec::new());
            } else if let Some(text) = row.trim().strip_prefix('│') {
                let text = text.trim_end_matches('│').trim();
                boxes.last_mut().unwrap().push(text.to_string());
            }
        }
        boxes
    }

    #[test]
    fn the_scrolling_view_holds_the_line_typed_in_the_middle() {
        let words = ["abcd", "efgh", "ijkl", "mnop", "qrst", "uvwx"];
        let lines = ["abcd efgh", "ijkl mnop", "qrst uvwx"];
        let shown = |keys, height| {
            let s = session(&words, keys);
            let (glide, now) = (&mut Glide::default(), Instant::now());
            let rows = render(16, height, |f| {
                draw(f, &s, look(View::Scroll), glide, now, "en", None)
            });
            boxes(&rows).concat()
        };
        assert_eq!(shown("", 12), ["", lines[0], lines[1]]);
        assert_eq!(shown("abcd efgh", 12), ["", lines[0], lines[1]]);
        assert_eq!(shown("abcd efgh ", 12), lines);
        let last = "abcd efgh ijkl mnop q";
        assert_eq!(shown(last, 12), [lines[1], lines[2], ""]);
        assert_eq!(shown(last, 5), [lines[2]], "where one line fits");
    }

    #[test]
    fn both_views_show_the_line_over_the_text() {
        let s = session(&["ab", "cd", "ef"], "ab c");
        let shown = |height| {
            let (glide, now) = (&mut Glide::default(), Instant::now());
            let rows = render(12, height, |f| {
                draw(f, &s, look(View::Both), glide, now, "en", None)
            });
            boxes(&rows)
        };
        assert_eq!(shown(14), [vec!["ab cd ef"], vec!["ab cd", "ef"]]);
        assert_eq!(shown(8), [vec!["ab cd ef"], vec!["ab cd"]]);
        assert_eq!(shown(7), [vec!["ab cd ef"]], "the line comes first");
    }

    #[test]
    fn no_view_moves_its_boxes_as_words_are_typed() {
        let words = ["abcd"; 12];
        let typed = "abcd abxxxxxxxxxxxxx abcd a abcd abcd";
        for &view in View::value_variants() {
            for height in 5..20 {
                let borders = |n: usize| {
                    let s = session(&words, &typed[..n]);
                    let (glide, now) = (&mut Glide::default(), Instant::now());
                    let rows = render(24, height, |f| {
                        draw(f, &s, look(view), glide, now, "en", Some("Emma"))
                    });
                    let border = |r: &String| r.contains(['┌', '└']);
                    rows.iter().map(border).collect::<Vec<_>>()
                };
                let still = borders(0);
                for n in 1..=typed.len() {
                    assert_eq!(borders(n), still, "{view:?} at {height}");
                }
            }
        }
    }

    #[test]
    fn a_source_is_cut_at_its_end_and_goes_when_there_is_no_room() {
        let s = session(&["ab"], "");
        let last = |cite, height| {
            let (glide, now) = (&mut Glide::default(), Instant::now());
            let rows = render(20, height, |f| {
                draw(f, &s, look(View::Page), glide, now, "en", Some(cite))
            });
            let bottom = rows.iter().position(|r| r.contains('└')).unwrap();
            rows[bottom + 1].clone()
        };
        let long = "Proust, Du côté de chez Swann (1913)";
        assert_eq!(last(long, 9), " Proust, Du côté d… ");
        assert_eq!(last("Emma", 6), "               Emma ");
        assert!(last("Emma", 5).starts_with(" esc"), "the box comes first");
    }

    #[test]
    fn the_keys_show_until_the_first_one() {
        let hints = |keys| {
            let s = session(&["ab", "cd"], keys);
            let rows = screen(&s, &mut Glide::default(), Instant::now());
            rows.join("\n").contains("esc results")
        };
        assert!(hints("") && !hints("a"));
    }

    #[test]
    fn the_header_tells_how_far_and_what_was_missed() {
        let header = |s: &Session, now| {
            let rows = screen(s, &mut Glide::default(), now);
            rows[top(&rows) - 1].trim_end().to_string()
        };
        let now = Instant::now();
        let words = ["ab", "cd", "ef"];
        let right = |keys| header(&session(&words, keys), now);
        assert!(right("").ends_with(" 0/3"));
        assert!(right("ab c").ends_with(" 1/3"), "{}", right("ab c"));
        assert!(right("ab x").ends_with(" 1/3 · 1 miss"));
        assert!(right("xb xd ").ends_with(" 2/3 · 2 misses"));
        let words = words.map(str::to_owned).to_vec();
        let mut timed = Session::new(words, Some(Duration::from_secs(60)));
        timed.apply(Input::Char('x'), now);
        let later = header(&timed, now + Duration::from_secs(18));
        assert!(later.ends_with(" 0:42 · 1 miss"), "{later}");
    }

    #[test]
    fn a_long_title_gives_way_to_the_place() {
        let (s, now) = (session(&["ab", "cd"], "x"), Instant::now());
        let title = "x".repeat(60);
        let rows = render(40, 9, |f| {
            draw(
                f,
                &s,
                look(View::Slide),
                &mut Glide::default(),
                now,
                &title,
                None,
            )
        });
        let header = &rows[top(&rows) - 1];
        assert!(header.ends_with("xx 0/2 · 1 miss "), "{header}");
    }

    #[test]
    fn words_to_come_stand_out_from_those_typed() {
        let s = session(&["ab", "cd", "ef"], "ab c");
        let styles =
            |i| word(&s, i).iter().map(|s| s.style).collect::<Vec<_>>();
        let (faded, bold) = (Style::new().dim(), Style::new().bold());
        assert_eq!(styles(0), [faded]);
        assert_eq!(styles(1), [faded, bold.reversed()]);
        assert_eq!(styles(2), [Style::new()]);
    }

    #[test]
    fn plain_is_another_name_for_the_page() {
        let view = |name| View::from_str(name, true);
        assert_eq!(view("plain"), Ok(View::Page));
        assert_eq!(
            (view("page"), view("slide")),
            (view("plain"), Ok(View::default()))
        );
    }
}
