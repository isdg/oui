//! The typing screen: a header, the sliding line, and the whole text below
//! it as in ttyper, the two at the centre.

use std::cmp::Ordering;
use std::ops::Range;
use std::time::Instant;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};
use ratatui::Frame;

use super::glide::Glide;
use super::{clock, MAX_WIDTH};
use crate::session::Session;
use crate::stats;

/// Words either side of the cursor the slider lays out.
const REACH: usize = 20;

/// The screen; `cite` names where the text is from, under it, and
/// `glide` carries the slider over jumps between frames.
pub fn draw(
    frame: &mut Frame,
    s: &Session,
    glide: &mut Glide,
    now: Instant,
    title: &str,
    cite: Option<&str>,
) {
    use Constraint::{Fill, Length};

    let area = frame.area().centered_horizontally(Constraint::Max(MAX_WIDTH));
    let room = area.height.saturating_sub(5);
    let [header, _, slider, text, _, footer] = Layout::vertical([
        Length(1),
        Fill(1),
        Length(3),
        Length(text_height(s, area.width, room)),
        Fill(1),
        Length(1),
    ])
    .areas(area);
    draw_header(frame, header, s, now, title);
    draw_slider(frame, slider, s, glide, now);
    draw_text(frame, text, s, cite);
    let keys = " esc results · tab restart · ctrl-c quit";
    frame.render_widget(Line::from(keys).dim(), footer);
}

fn draw_header(
    frame: &mut Frame,
    area: Rect,
    s: &Session,
    now: Instant,
    title: &str,
) {
    let elapsed = s.elapsed(now);
    let shown =
        s.limit().map_or(elapsed, |limit| limit.saturating_sub(elapsed));
    let wpm = stats::wpm(s.correct_chars(), elapsed);
    let accuracy = stats::accuracy(s.log()) * 100.0;
    let live = format!("{}   {wpm:.0} wpm   {accuracy:.0}% ", clock(shown));
    let left = Line::from(vec![" oui".bold(), format!(" · {title}").into()]);
    frame.render_widget(left, area);
    frame.render_widget(Line::from(live).right_aligned(), area);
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
    let from = cur.saturating_sub(REACH);
    let to = (cur + REACH + 1).min(s.words().len());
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

/// Rows the text's box takes: as many as its words, up to half the `room`.
/// It never changes as they are typed: a word that overflows onto another
/// line scrolls, and a timed text, which grows, has its box full height.
fn text_height(s: &Session, width: u16, room: u16) -> u16 {
    let most = room.div_ceil(2);
    if s.limit().is_some() {
        return most;
    }
    let widths: Vec<usize> =
        s.words().iter().map(|w| width_as_typed(w, None)).collect();
    let rows = wrap(&widths, line_width(width.saturating_sub(4))).len();
    u16::try_from(rows + 2).unwrap_or(most).min(most)
}

/// Columns of a line of text, one kept free for the cursor after a word.
fn line_width(inner: u16) -> usize {
    usize::from(inner.saturating_sub(1))
}

/// The whole text, wrapped and scrolled only as far as [`first_row`] needs.
fn draw_text(frame: &mut Frame, area: Rect, s: &Session, cite: Option<&str>) {
    let mut block = Block::bordered().padding(Padding::horizontal(1));
    if let Some(cite) = cite {
        let cite = Line::from(format!(" {cite} ")).italic().right_aligned();
        block = block.title_bottom(cite);
    }
    let inner = block.inner(area);
    let widths: Vec<usize> =
        (0..s.words().len()).map(|i| width(s, i)).collect();
    let rows = wrap(&widths, line_width(inner.width));
    let at = rows.iter().position(|r| r.contains(&s.current()));
    let height = usize::from(inner.height);
    let first = first_row(at.unwrap_or(rows.len()), rows.len(), height);
    let render = |row: &Range<usize>| {
        let mut spans = Vec::new();
        for i in row.clone() {
            spans.extend(word(s, i));
            spans.push(space(s, i));
        }
        Line::from(spans)
    };
    let lines: Vec<Line> =
        rows.iter().skip(first).take(height).map(render).collect();
    frame.render_widget(Paragraph::new(lines).block(block), area);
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

/// Word `i` coloured by how it was typed; the current one carries a cursor.
fn word(s: &Session, i: usize) -> Vec<Span<'static>> {
    let target = &s.words()[i];
    match i.cmp(&s.current()) {
        Ordering::Less => as_typed(target, Some(&s.typed()[i])),
        Ordering::Greater => as_typed(target, None),
        Ordering::Equal => {
            let typed = s.input().chars().count();
            let mut spans = typed_spans(target, s.input());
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

/// A word as it was typed: whole and green when right, else character by
/// character, with the characters never typed dimmed and underlined; a
/// word not typed at all is dimmed.
pub(super) fn as_typed(
    target: &str,
    typed: Option<&str>,
) -> Vec<Span<'static>> {
    let Some(typed) = typed else {
        return vec![Span::styled(target.to_string(), Style::new().dim())];
    };
    if typed == target {
        return vec![Span::styled(target.to_string(), Style::new().green())];
    }
    let mut spans = typed_spans(target, typed);
    let rest: String = target.chars().skip(typed.chars().count()).collect();
    if !rest.is_empty() {
        spans.push(Span::styled(rest, Style::new().red().dim().underlined()));
    }
    spans
}

/// The typed part of a word: target characters green when hit and red when
/// missed, then any overflow as typed.
pub(super) fn typed_spans(target: &str, input: &str) -> Vec<Span<'static>> {
    let mut want = target.chars();
    let span = |c: char| match want.next() {
        Some(w) if w == c => Span::styled(w.to_string(), Style::new().green()),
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
        for height in [24, 10] {
            let rows =
                render(20, height, |f| draw(f, &s, glide, now, "en", None));
            let text = rows.iter().filter(|r| r.contains('│')).nth(1);
            assert!(text.unwrap().contains("ijkl"), "{}", rows.join("\n"));
        }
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
        assert_eq!(as_typed("ab", Some("ab"))[0].style, Style::new().green());
        let wrong = as_typed("abc", Some("ax"));
        assert_eq!(text(&wrong), ["a", "b", "c"]);
        assert_eq!(wrong[1].style, Style::new().red());
        assert_eq!(wrong[2].style, Style::new().red().dim().underlined());
        assert_eq!(text(&as_typed("ab", Some("abcd"))), ["a", "b", "c", "d"]);
        assert_eq!(as_typed("ab", None)[0].style, Style::new().dim());
    }

    #[test]
    fn a_passed_word_keeps_its_marks_character_by_character() {
        let s = session(&["abc", "de", "fg"], "axc de ");
        let missed = word(&s, 0);
        assert_eq!(text(&missed), ["a", "b", "c"]);
        let styles: Vec<Style> = missed.iter().map(|s| s.style).collect();
        let (hit, miss) = (Style::new().green(), Style::new().red());
        assert_eq!(styles, [hit, miss, hit], "only the b is marked");
        assert_eq!(word(&s, 1), as_typed("de", Some("de")));
        assert_eq!(word(&s, 2)[0].style, Style::new().bold().reversed());
    }

    #[test]
    fn typed_spans_show_targets_then_overflow() {
        let spans = typed_spans("ab", "xbz");
        let text: Vec<_> =
            spans.iter().map(|s| s.content.to_string()).collect();
        assert_eq!(text, ["a", "b", "z"]);
        assert_eq!(spans[0].style, Style::new().red());
        assert_eq!(spans[1].style, Style::new().green());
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
        terminal.draw(|f| draw_text(f, f.area(), &s, None)).unwrap();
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
        assert_eq!(height(&session(&["abcd"; 90], "")), 10, "half the room");
        let words = words.map(str::to_owned).to_vec();
        let timed = Session::new(words, Some(Duration::from_secs(9)));
        assert_eq!(height(&timed), 10);
        assert_eq!(text_height(&timed, 0, 0), 0);
    }

    fn screen(s: &Session, glide: &mut Glide, now: Instant) -> Vec<String> {
        render(40, 16, |f| draw(f, s, glide, now, "english", None))
    }

    /// The character at the centre of the slider.
    fn centre(s: &Session, glide: &mut Glide, now: Instant) -> Option<char> {
        screen(s, glide, now)[6].chars().nth(20)
    }

    #[test]
    fn slider_centres_the_cursor() {
        let s = session(&["ab", "cd", "ef"], "ab ");
        let rows = screen(&s, &mut Glide::default(), Instant::now());
        assert_eq!(rows[6].chars().nth(20), Some('c'), "{}", rows.join("\n"));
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
    fn screen_shows_header_slider_and_text() {
        let s = session(&["ab", "cd", "ef"], "ab c");
        // Not at once, or the rate is wide enough to cover the title.
        let later = Instant::now() + Duration::from_secs(60);
        let rows = screen(&s, &mut Glide::default(), later);
        let screen = rows.join("\n");
        assert!(rows[0].starts_with(" oui · english"), "{screen}");
        assert_eq!(screen.matches('┌').count(), 2, "{screen}");
        assert!(screen.contains("│ ab cd ef"), "text area");
        assert!(screen.contains("esc results"));
        assert!(!screen.contains("Austen"));
    }

    #[test]
    fn text_area_cites_its_source_underneath() {
        let s = session(&["ab", "cd"], "");
        let cite = Some("Austen, Emma (1815)");
        let glide = &mut Glide::default();
        let now = Instant::now();
        let rows = render(40, 16, |f| draw(f, &s, glide, now, "en", cite));
        let bottom = rows.iter().rfind(|r| r.contains('└')).unwrap();
        assert!(bottom.ends_with("─ Austen, Emma (1815) ┘"), "{bottom}");
    }
}
