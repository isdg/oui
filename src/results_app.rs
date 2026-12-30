//! `oui results` on the terminal: picks a recorded test and shows it on
//! the results screen as it was when it ended.

use std::time::Instant;

use chrono::{DateTime, FixedOffset};
use clap::{Args, ValueEnum};
use ratatui::crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use ratatui::{DefaultTerminal, Frame};

use anyhow::{Context, Result};

use oui::history::{Flags, Meta, Record, Replay, Store, INCOGNITO, RETRY};
use oui::keyboard::{Layout, Theme};
use oui::misses::Misses;
use oui::pace::{self, Letter};
use oui::practice::{self, Target};
use oui::session::{Input, Session};
use oui::stats::Report;
use oui::typos::Typos;
use oui::ui;
use oui::ui::glide::Glide;
use oui::ui::results::{Keys, Page};
use oui::ui::typing::Look;
use oui::versus::{self, Past, Versus};

use crate::{hangup, VERSUS};

#[derive(Args, Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultsArgs {
    /// Open the latest test right away; esc lists them all.
    #[arg(short, long)]
    last: bool,
    /// The terminal's background, as for a test; $OUI_THEME, else
    /// ~/.ouirc, defaults it.
    #[arg(long, value_enum, env = "OUI_THEME")]
    pub theme: Option<Theme>,
}

pub fn run(
    args: &ResultsArgs,
    theme: Theme,
    look: Look,
    store: Store,
) -> Result<()> {
    let history = store.load()?;
    if history.records.is_empty() {
        println!("no tests recorded in {}", store.history().display());
        return Ok(());
    }
    let mut app = App::new(history.records, theme, store);
    app.look = look;
    if history.skipped > 0 {
        let skipped = history.skipped;
        app.notice = Some(format!("{skipped} unreadable lines skipped"));
    }
    if args.last {
        app.open();
    }
    hangup::watch().context("watching the terminal")?;
    ratatui::run(|terminal| events(terminal, app))
}

fn events(terminal: &mut DefaultTerminal, mut app: App) -> Result<()> {
    loop {
        terminal.draw(|frame| app.draw(frame, Instant::now()))?;
        if let Some(retry) = &app.retry {
            if !event::poll(crate::frame(&retry.glide, Instant::now()))? {
                continue;
            }
        }
        let Event::Key(key) = event::read()? else { continue };
        if key.kind == KeyEventKind::Press && !app.key(key, Instant::now()) {
            return Ok(());
        }
    }
}

struct App {
    store: Store,
    theme: Theme,
    /// How a text typed again is shown.
    look: Look,
    /// Every test, oldest first, and each as others are compared with it.
    records: Vec<Record>,
    past: Vec<Past>,
    /// What the filter matches of each, lowercase.
    texts: Vec<String>,
    filter: String,
    /// The tests it keeps, newest first, as indices into `records`.
    kept: Vec<usize>,
    /// The one picked, as an index into `kept`.
    picked: usize,
    /// The first row of the list as last drawn, and how many it showed.
    first: usize,
    rows: usize,
    /// The picked test, when open.
    opened: Option<Opened>,
    /// Its text being typed again, over it.
    retry: Option<Retry>,
    notice: Option<String>,
}

/// A recorded text typed again.
struct Retry {
    session: Session,
    /// What the new record says it was: as the one it retries.
    meta: Meta,
    title: String,
    glide: Glide,
}

impl Retry {
    /// Of the words `record` holds, those the test got to: of one stopped
    /// or timed the rest is not known, nor a limit.
    fn new(record: &Record) -> Self {
        let meta = Meta { drill: false, ..record.meta.clone() };
        let title = format!("{} · retry of {}", meta.name(), when(record));
        Retry {
            session: Session::new(record.words.clone(), None),
            meta,
            title,
            glide: Glide::default(),
        }
    }
}

/// When the test ended, to the minute.
fn when(record: &Record) -> String {
    match DateTime::parse_from_rfc3339(&record.at) {
        Ok(at) => at.format("%Y-%m-%d %H:%M").to_string(),
        Err(_) => record.at.clone(),
    }
}

/// What the results screen shows of a recorded test.
struct Opened {
    session: Session,
    report: Report,
    letters: Vec<Letter>,
    spots: Vec<Target>,
    typos: Typos,
    misses: Option<Misses>,
    versus: Option<Versus>,
    /// When the test ended, for how long before it others were.
    at: DateTime<FixedOffset>,
    layout: Layout,
    title: String,
    /// How far the text is scrolled while shown instead of the results.
    review: Option<usize>,
}

impl Opened {
    /// `record` against the tests before it.
    fn new(record: &Record, before: &[Past], replay: Replay) -> Self {
        let Replay { session, .. } = replay;
        let (meta, report) = (&record.meta, record.report());
        let layout = Layout::from_str(&meta.layout, false)
            .unwrap_or_else(|_| Layout::detect(&record.words));
        let at = DateTime::parse_from_rfc3339(&record.at)
            .unwrap_or_else(|_| chrono::Local::now().fixed_offset());
        let mut title = format!("{} · {}", meta.name(), when(record));
        if let Some(cite) = &meta.cite {
            title = format!("{title} · {cite}");
        }
        Opened {
            letters: pace::letters(&session),
            spots: practice::spots(session.log(), &report),
            typos: Typos::new(&session, layout),
            misses: Misses::new(&session, report.elapsed),
            versus: versus::versus(before, &record.typed_as(), VERSUS, at),
            at,
            layout,
            title,
            review: None,
            session,
            report,
        }
    }
}

impl App {
    fn new(records: Vec<Record>, theme: Theme, store: Store) -> Self {
        let mut app = App {
            store,
            theme,
            look: Look::default(),
            past: records.iter().map(Past::from).collect(),
            texts: records.iter().map(searched).collect(),
            records,
            filter: String::new(),
            kept: Vec::new(),
            picked: 0,
            first: 0,
            rows: 0,
            opened: None,
            retry: None,
            notice: None,
        };
        app.list();
        app
    }

    /// Lists the tests that hold every word of the filter, on the one
    /// picked before if it is still among them.
    fn list(&mut self) {
        let picked = self.kept.get(self.picked).copied();
        let filter = self.filter.to_lowercase();
        let words: Vec<&str> = filter.split_whitespace().collect();
        let keeps =
            |&i: &usize| words.iter().all(|w| self.texts[i].contains(w));
        self.kept = (0..self.records.len()).rev().filter(keeps).collect();
        let still = self.kept.iter().position(|&i| Some(i) == picked);
        self.picked = still.unwrap_or(0);
    }

    /// Picks the test `by` rows down the list, or up it if negative.
    fn step(&mut self, by: isize) {
        let last = self.kept.len().saturating_sub(1);
        self.picked = self.picked.saturating_add_signed(by).min(last);
    }

    fn open(&mut self) {
        let Some(&i) = self.kept.get(self.picked) else { return };
        let record = &self.records[i];
        let replay = record.replay();
        self.notice = (!replay.placed)
            .then(|| "keys out of place: no pace nor typos".to_string());
        self.opened = Some(Opened::new(record, &self.past[..i], replay));
    }

    /// Opens the test `by` rows from the one open, its text if that is
    /// what is shown; the end of the list stays put.
    fn turn(&mut self, by: isize) {
        let from = self.picked;
        self.step(by);
        if self.picked == from {
            return;
        }
        let review = self.opened.as_ref().and_then(|o| o.review);
        self.open();
        if let Some(opened) = &mut self.opened {
            opened.review = review.map(|_| 0);
        }
    }

    /// Flags the open test incognito in the history, or clears the flag.
    fn toggle_incognito(&mut self) {
        let Some(&i) = self.kept.get(self.picked) else { return };
        let record = &self.records[i];
        let mut flagged = record.clone();
        flagged.flags.set(INCOGNITO, !record.incognito());
        self.notice = match self.store.replace(record, &flagged) {
            Ok(true) => {
                self.past[i] = Past::from(&flagged);
                self.texts[i] = searched(&flagged);
                self.records[i] = flagged;
                None
            }
            Ok(false) => Some("history: no longer holds this test".into()),
            Err(e) => Some(format!("history: {e:#}")),
        };
    }

    fn retry(&mut self) {
        let Some(&i) = self.kept.get(self.picked) else { return };
        self.notice = None;
        self.retry = Some(Retry::new(&self.records[i]));
    }

    /// Records the finished `retry` and opens it, at the top of the list:
    /// a filter that would hide it goes.
    fn finish(&mut self, retry: Retry, now: Instant) {
        let Retry { session, meta, .. } = retry;
        let mut flags = Flags::default();
        flags.set(RETRY, true);
        let record = crate::record(&session, now, &meta, flags);
        let saved = self.store.append(&record);
        let new = self.records.len();
        self.past.push(Past::from(&record));
        self.texts.push(searched(&record));
        self.records.push(record);
        self.list();
        if self.kept.first() != Some(&new) {
            self.filter.clear();
            self.list();
        }
        self.picked = 0;
        self.open();
        if let Err(e) = saved {
            self.notice = Some(format!("not saved: {e:#}"));
        }
    }

    fn retry_key(&mut self, key: KeyEvent, now: Instant) {
        let Some(retry) = &mut self.retry else { return };
        let session = &mut retry.session;
        match key.code {
            KeyCode::Esc if !session.started() => {
                self.retry = None;
                return;
            }
            KeyCode::Esc => session.finish(now),
            KeyCode::Tab => return self.retry(),
            _ => {
                if let Some(input) = crate::input(key) {
                    session.apply(input, now);
                }
            }
        }
        if let Some(retry) = self.retry.take_if(|r| r.session.finished()) {
            self.finish(retry, now);
        }
    }

    /// Handles a key press; returns false to quit.
    fn key(&mut self, key: KeyEvent, now: Instant) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') {
            return false;
        }
        if self.retry.is_some() {
            self.retry_key(key, now);
            return true;
        }
        match self.opened {
            Some(_) => self.opened_key(crate::command(key)),
            None => self.list_key(key),
        }
    }

    fn opened_key(&mut self, code: KeyCode) -> bool {
        let Some(opened) = &mut self.opened else { return true };
        let review = &mut opened.review;
        match code {
            KeyCode::Char('q') => return false,
            KeyCode::Char('n') => self.turn(1),
            KeyCode::Char('p') => self.turn(-1),
            KeyCode::Char('r') => self.retry(),
            KeyCode::Char('i') => self.toggle_incognito(),
            KeyCode::Char('o') => {
                *review = if review.is_some() { None } else { Some(0) };
            }
            KeyCode::Esc if review.is_some() => *review = None,
            KeyCode::Esc => {
                (self.opened, self.notice) = (None, None);
                // A flag set meanwhile may have changed what it matches.
                self.list();
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(row) = review {
                    *row = (*row + 1).min(opened.session.words().len());
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(row) = review {
                    *row = row.saturating_sub(1);
                }
            }
            _ => {}
        }
        true
    }

    fn list_key(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let page = isize::try_from(self.rows.max(1)).unwrap_or(isize::MAX);
        match key.code {
            KeyCode::Esc => return false,
            KeyCode::Enter => self.open(),
            KeyCode::Down => self.step(1),
            KeyCode::Up => self.step(-1),
            KeyCode::Char('n') if ctrl => self.step(1),
            KeyCode::Char('p') if ctrl => self.step(-1),
            KeyCode::PageDown => self.step(page),
            KeyCode::PageUp => self.step(-page),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Char('u') if ctrl => {
                self.filter.clear();
                self.list();
            }
            _ => {
                if let Some(input) = crate::input(key) {
                    self.edit(input);
                }
            }
        }
        true
    }

    /// Types into the filter, or deletes from it.
    fn edit(&mut self, input: Input) {
        match input {
            Input::Char(c) => self.filter.push(c),
            Input::Backspace => _ = self.filter.pop(),
            Input::DeleteWord => {
                let kept = self.filter.trim_end();
                let word = kept.rfind(' ').map_or(0, |i| i + 1);
                self.filter.truncate(word);
            }
        }
        self.list();
    }

    /// Draws the screen; a scrolled one keeps the scroll it could show.
    fn draw(&mut self, frame: &mut Frame, now: Instant) {
        if let Some(retry) = &mut self.retry {
            let Retry { session, meta, title, glide } = retry;
            let cite = meta.cite.as_deref();
            let look = self.look;
            ui::typing::draw(frame, session, look, glide, now, title, cite);
            return;
        }
        let notice = self.notice.as_deref();
        let Some(opened) = &mut self.opened else {
            let tests: Vec<&Record> =
                self.kept.iter().map(|&i| &self.records[i]).collect();
            let page = ui::picker::Page {
                filter: &self.filter,
                tests: &tests,
                of: self.records.len(),
                picked: self.picked,
                first: self.first,
                notice,
            };
            (self.first, self.rows) = ui::picker::draw(frame, &page);
            return;
        };
        let record = &self.records[self.kept[self.picked]];
        if let Some(row) = &mut opened.review {
            let (title, cite) = (&opened.title, record.meta.cite.as_deref());
            let keys = ui::review::PAST;
            *row = ui::review::draw(
                frame,
                &opened.session,
                title,
                cite,
                *row,
                keys,
            );
            return;
        }
        let incognito = record.incognito();
        let page = Page {
            report: &opened.report,
            letters: &opened.letters,
            spots: &opened.spots,
            typos: &opened.typos,
            misses: opened.misses,
            versus: opened.versus.as_ref(),
            now: opened.at,
            layout: opened.layout,
            theme: self.theme,
            title: &opened.title,
            incognito,
            retry: record.retry(),
            completed: record.completed,
            notice,
            offered: Keys {
                past: true,
                incognito: Some(incognito),
                ..Keys::default()
            },
        };
        ui::results::draw(frame, &page);
    }
}

/// What the filter matches of a test: when, what kind, why stats leave it
/// out, and where its text is from, else the text.
fn searched(record: &Record) -> String {
    let when = record.at.get(..16).unwrap_or(&record.at).replace('T', " ");
    let incognito = if record.incognito() { INCOGNITO } else { "" };
    let retry = if record.retry() { RETRY } else { "" };
    let stopped = if record.completed { "" } else { "stopped" };
    let text = match &record.meta.cite {
        Some(cite) => cite.clone(),
        None => record.words.join(" "),
    };
    let name = record.meta.name();
    format!("{when} {name} {incognito} {retry} {stopped} {text}").to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    use oui::history::Meta;

    use super::*;

    /// A scratch directory removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("oui-results-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A test of "ab cd" typed as `keys`, `gap` ms a key.
    fn record(day: u32, cite: Option<&str>, keys: &str, gap: u32) -> Record {
        let words = vec!["ab".to_string(), "cd".to_string()];
        let mut session = Session::new(words, None);
        let start = Instant::now();
        let at = |i: usize| start + Duration::from_millis(1) * gap * i as u32;
        for (i, c) in keys.chars().enumerate() {
            let input =
                if c == '<' { Input::Backspace } else { Input::Char(c) };
            session.apply(input, at(i));
        }
        session.finish(at(keys.len()));
        let meta = Meta {
            source: "english".into(),
            mode: "text".into(),
            layout: "qwerty".into(),
            cite: cite.map(str::to_owned),
            ..Meta::default()
        };
        let when = format!("2026-12-{day:02}T10:00:00+01:00");
        Record::new(&session, at(keys.len()), when, meta)
    }

    /// Three tests: of Emma, stopped and of Dracula, a day apart.
    fn app(tmp: &TempDir) -> App {
        let store = Store::at(&tmp.0);
        for record in [
            record(1, Some("Austen, Emma"), "ab cd", 100),
            record(2, None, "ab", 100),
            record(3, Some("Stoker, Dracula"), "ax<b cd", 200),
        ] {
            store.append(&record).unwrap();
        }
        App::new(store.load().unwrap().records, Theme::default(), store)
    }

    fn press(app: &mut App, code: KeyCode) -> bool {
        app.key(KeyEvent::new(code, KeyModifiers::NONE), Instant::now())
    }

    fn ctrl(app: &mut App, c: char) -> bool {
        let key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        app.key(key, Instant::now())
    }

    fn write(app: &mut App, text: &str) {
        text.chars().for_each(|c| _ = press(app, KeyCode::Char(c)));
    }

    fn screen(app: &mut App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 50)).unwrap();
        terminal.draw(|f| app.draw(f, Instant::now())).unwrap();
        let buffer = terminal.backend().buffer();
        let row = |y| -> String {
            (0..100).map(|x| buffer[(x, y)].symbol()).collect()
        };
        (0..50).map(row).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn the_filter_keeps_tests_holding_each_word_newest_first() {
        let tmp = TempDir::new("filter");
        let mut app = app(&tmp);
        assert_eq!(app.kept, [2, 1, 0]);
        write(&mut app, "emma TEXT");
        assert_eq!(app.kept, [0]);
        ctrl(&mut app, 'h');
        assert_eq!(app.filter, "emma TEX");
        ctrl(&mut app, 'u');
        assert_eq!(app.filter, "", "all of it");
        write(&mut app, "emma te");
        let key = KeyEvent::new(KeyCode::Backspace, KeyModifiers::ALT);
        app.key(key, Instant::now());
        assert_eq!(app.filter, "emma ");
        write(&mut app, "TEX");
        ctrl(&mut app, 'w');
        assert_eq!(app.filter, "emma ");
        ctrl(&mut app, 'u');
        assert_eq!(app.kept.len(), 3);
        assert_eq!(app.kept[app.picked], 0, "still on the one picked");
        write(&mut app, "stopped");
        assert_eq!(app.kept, [1]);
        ctrl(&mut app, 'u');
        write(&mut app, "12-03");
        assert_eq!(app.kept, [2]);
        write(&mut app, "zz");
        assert!(app.kept.is_empty());
        press(&mut app, KeyCode::Enter);
        assert!(app.opened.is_none());
        assert!(screen(&mut app).contains("0 of 3"));
    }

    #[test]
    fn enter_opens_the_picked_test_and_esc_lists_them_again() {
        let tmp = TempDir::new("open");
        let mut app = app(&tmp);
        assert!(screen(&mut app).contains("▸ 26-12-03 10:00"));
        press(&mut app, KeyCode::Enter);
        let shown = screen(&mut app);
        for part in [
            "english text · 2026-12-03 10:00 · Stoker, Dracula",
            "b→x",
            "1 of 1 corrected",
            "2 d ago",
            "n older · p newer · r retry",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        press(&mut app, KeyCode::Char('o'));
        let text = screen(&mut app);
        assert!(text.contains("│ ab cd"), "{text}");
        assert!(text.contains("n older · p newer"), "{text}");
        assert!(press(&mut app, KeyCode::Esc));
        assert!(screen(&mut app).contains("Weak spots"));
        assert!(press(&mut app, KeyCode::Esc));
        assert!(app.opened.is_none());
        assert!(!press(&mut app, KeyCode::Esc), "quits from the list");
    }

    #[test]
    fn n_and_p_turn_through_the_tests_listed() {
        let tmp = TempDir::new("turn");
        let mut app = app(&tmp);
        write(&mut app, "a");
        press(&mut app, KeyCode::Backspace);
        ctrl(&mut app, 'n');
        ctrl(&mut app, 'p');
        write(&mut app, "text , ");
        assert_eq!(app.kept, [2, 0], "the stopped one cites nothing");
        press(&mut app, KeyCode::Enter);
        let picked = app.picked;
        ctrl(&mut app, 'n');
        ctrl(&mut app, 'p');
        ctrl(&mut app, 'r');
        assert_eq!(app.picked, picked, "ctrl-n scrolls, it does not turn");
        assert!(app.retry.is_none() && app.opened.is_some());
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(app.picked, 0, "none newer");
        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::Char('n'));
        let opened = app.opened.as_ref().unwrap();
        assert!(opened.title.ends_with("Austen, Emma"), "{}", opened.title);
        assert_eq!(opened.review, Some(0), "still on the text");
        assert!(opened.versus.is_none(), "nothing before the first");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.picked, 1, "none older");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert!(screen(&mut app).contains("▸ 26-12-01"), "the last open");
    }

    #[test]
    fn a_test_is_compared_with_those_before_it_alone() {
        let tmp = TempDir::new("before");
        let mut app = app(&tmp);
        press(&mut app, KeyCode::Enter);
        let versus = app.opened.as_ref().unwrap().versus.as_ref().unwrap();
        assert_eq!(versus.tests, 1, "neither the stopped one nor itself");
        assert_eq!(versus.best.wpm, app.records[0].wpm);
    }

    #[test]
    fn i_flags_the_open_test_in_the_history() {
        let tmp = TempDir::new("flag");
        let mut app = app(&tmp);
        let before = app.records.clone();
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('i'));
        let flags = |app: &App| -> Vec<bool> {
            let records = app.store.load().unwrap().records;
            records.iter().map(Record::incognito).collect()
        };
        assert_eq!(flags(&app), [true, false, false]);
        assert!(screen(&mut app).contains("i incognito ●"));
        press(&mut app, KeyCode::Esc);
        write(&mut app, "incognito");
        assert_eq!(app.kept, [0]);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('i'));
        assert_eq!(app.store.load().unwrap().records, before);
        fs::remove_file(app.store.history()).unwrap();
        press(&mut app, KeyCode::Char('i'));
        assert!(app.notice.is_some() && !app.records[0].incognito());
    }

    #[test]
    fn r_retries_a_past_text_and_opens_the_retry() {
        let tmp = TempDir::new("retry");
        let mut app = app(&tmp);
        write(&mut app, "emma 12-01");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('r'));
        let shown = screen(&mut app);
        let title = "english text · retry of 2026-12-01 10:00";
        assert!(shown.contains(title), "{shown}");
        assert!(shown.contains("Austen, Emma"), "{shown}");
        assert!(press(&mut app, KeyCode::Esc));
        assert!(app.retry.is_none() && app.opened.is_some(), "back to it");
        assert_eq!(app.store.load().unwrap().records.len(), 3);

        press(&mut app, KeyCode::Char('r'));
        write(&mut app, "ax");
        press(&mut app, KeyCode::Tab);
        assert!(!app.retry.as_ref().unwrap().session.started(), "over again");
        write(&mut app, "ab cd");
        assert!(app.retry.is_none());
        let records = app.store.load().unwrap().records;
        assert_eq!(records.len(), 4);
        assert!(records[3].retry() && records[3].completed);
        assert_eq!(records[3].meta, records[0].meta);
        assert_eq!((app.kept[app.picked], app.filter.as_str()), (3, ""));
        let shown = screen(&mut app);
        assert!(shown.lines().nth(1).unwrap().starts_with(" retry"), "{shown}");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.kept[app.picked], 2, "older ones follow it");
    }

    #[test]
    fn a_retry_cut_short_or_unsaved_is_shown_all_the_same() {
        let tmp = TempDir::new("cut");
        let mut app = app(&tmp);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('r'));
        write(&mut app, "a");
        press(&mut app, KeyCode::Esc);
        assert!(app.opened.is_some() && app.records[3].retry());
        assert!(!app.records[3].completed);
        fs::remove_dir_all(&tmp.0).unwrap();
        fs::write(&tmp.0, "a file, not a dir").unwrap();
        press(&mut app, KeyCode::Char('r'));
        write(&mut app, "ab");
        let _ = fs::remove_file(&tmp.0);
        let notice = app.notice.clone().unwrap();
        assert!(notice.starts_with("not saved"), "{notice}");
        assert!(app.opened.is_some());
    }

    #[test]
    fn keys_that_do_not_replay_leave_the_numbers() {
        let tmp = TempDir::new("unplaced");
        let mut app = app(&tmp);
        app.records[2].words[0] = "zz".into();
        press(&mut app, KeyCode::Enter);
        let shown = screen(&mut app);
        assert!(shown.contains("keys out of place"), "{shown}");
        assert!(shown.contains("WPM"), "{shown}");
        press(&mut app, KeyCode::Char('n'));
        assert!(app.notice.is_none(), "of that test alone");
    }
}
