# oui — design

`oui` is a terminal typing test in the spirit of
[ttyper](https://github.com/max-niederman/ttyper), built around one question
ttyper only half answers: **where should I improve?** ttyper reports WPM,
accuracy and a list of worst keys; `oui` keeps all of that and adds a keyboard
heatmap, the two-key combinations you mistype, the bigrams that cost you the
most time, and practice that feeds those weak spots back to you.

## Goals

- ttyper's feel: instant start, word or time limits, bundled lists plus any
  text file, results the moment the last word lands.
- Diagnostics per key **and** per bigram, for both errors and speed.
- A results screen in the plain-text style of `plc stat`: stepped box-drawing
  line plot, a heatmap of grey key tiles, aligned `Label : value` stats.
- Pure, unit-tested logic: the session engine, statistics, plots and screens
  are free of IO; only `main.rs` touches the terminal.

Non-goals: themes, multiplayer.

## Typing screen

The text at the centre, what is typed over it and where it is from under it:
the eyes are on the box, so nothing is said at the edges of the screen. By
default the text slides:

```
 oui · french text                                        6/50 · 1 miss
┌──────────────────────────────────────────────────────────────────────┐
│               maison est grande et le jardin aussi                   │
└──────────────────────────────────────────────────────────────────────┘
                                                   Proust, Swann (1913)
```

With `--view page` it is the whole text:

```
 oui · french text                                        6/50 · 1 miss
┌──────────────────────────────────────────────────────────────────────┐
│ la maison est grande et le jardin aussi mais il faut voir avec lui   │
│ si nous pouvons venir demain chez votre père                         │
└──────────────────────────────────────────────────────────────────────┘
                                                   Proust, Swann (1913)
```

- **Slide** — one line that scrolls horizontally so the cursor stays at the
  centre: the words just typed slide off to the left, upcoming ones come in
  from the right. The eyes stay in one place, but nothing shows how much is
  left, so the header does.
- **Page** — the whole test, word-wrapped as in ttyper, scrolled so the
  current line is always visible, a word wider than a line, as a URL can
  be, broken over several. The box is as tall as the text, up to the
  whole screen, and keeps its height as words overflow. A timed text grows,
  so its box has half the screen from the start.
- **Both** — the line over the page: the eyes on one, the other for what is
  left. Where both do not fit the line stays. This is what oui showed at
  first, with a box for the current word between them. The same words two
  or three times over is more than most need, so it is not the default.
- **Scroll** — three wrapped lines, the one typed always in the middle, so
  the eyes move along a line but never down. The text moves up a whole line
  at a time, as a terminal has no less, and the first and last lines have a
  blank beside them rather than leaving the middle.
- **Emphasis** — what is to be typed is what the eyes are on, a few
  characters ahead of the fingers: typed words are dimmed, those to come
  are not, the current one is bold. A wrong word keeps its marks character
  by character: misses red, what was never typed dimmed and underlined.
  The results' text, which is about what was typed, has the hits green.
- **Header** — words done, or time left, and misses. WPM and accuracy were
  here, but over the first seconds of a short test they jump about, and one
  miss in ten keys reads as 90%.
- The keys are listed until the first one is typed.

Lines hold 66 characters unless `--wrap` says otherwise, about what books are
set at: a longer line is easy to lose on the way back to the next. The
sliding line has no way back, but is as wide: 34 characters ahead of the
cursor are several times what the eyes are ahead of the fingers, and the
views then differ in how the text moves, not in where the box is.

The cursor is on the next character, and on the space once a word is typed
out.

### Editing rules

- Space submits the current word once it has at least one character.
- Characters past the end of a word stay in the input as overflow errors.
- Backspace or `ctrl-h` deletes one character; `ctrl-w`, `ctrl-u` or
  `alt-backspace` the whole word. The keys are the ones readline and emacs
  delete with, less those that move or delete forward: there is nothing
  ahead of the cursor to delete.
- On an empty input, backspace reopens the previous word **only if it was
  wrong** (as Monkeytype does), so a correct word is final.
- The clock starts on the first keystroke. A word test ends when the last
  word is correct or submitted; a time test ends at the limit.

## Results screen

```
── Results ─────────────────────────    ── Weak spots — time lost ───────
  WPM          : 64 · raw 71              #  pair  missed  mean     lost
  Accuracy     : 96.8%  (301/311 keys)    1  ␣t    0/9     380 ms   1.4 s  ████
  Misses       : 10 · 4.2 s · 70 WPM …    2  qu    2/4     290 ms   1.1 s  ███
  Time         : 0:47                     3  ré    0/3     412 ms   0.7 s  ██
  Words        : 48 / 50 correct
  Rhythm       : 163 ms ± 51 ms  (31% variation)

── Pace — wpm, 5 s window ──────────    ── Typos ─────── 6 of 8 corrected
86 ┼                 ╭──╮    ╭────        o→i  ×2   A  pour pi · vous vi
64 ┤     ╭───────────╯  ╰────╯            t→h  ×1   N  the h
42 ┤●────╯                                d→k  ×1   M  monde monk
42 └──────────────────────────────

── Keyboard — speed ────────────────    ── Keyboard — errors ────────────
   `  1  2  3  4  5  6  7  8  9  0         `  1  2  3  4  5  6  7  8  9  0
     Q  W  E  R  T  Y  U  I  O  P            Q  W  E  R  T  Y  U  I  O  P
   ...                                     ...
   <150ms  <200  <250  <350  ≥350          clean  <5%  <10%  <20%  ≥20%
```

- Six sections, two abreast, each pair under rules on one row: what was
  typed beside what to fix, speed at the left and accuracy at the right.
  Nothing is behind a key: both heatmaps show at once. Under 90 columns
  the sections stack in reading order and the bottom is cut.
- **Pace** carries the test's WPM as a dim line in every band, so slow
  stretches stand out against the test's own speed. The axis is even and
  counts whole steps from the line, so a pace near the average is drawn
  near it. A cell has one colour, so the line gives way to the pace where
  both fall in one. Raw WPM is a tick, its
  number in place of its row's label. The title names both, once for all
  bands and at no cost in columns to the text.
- **Misses** are priced by where keys fell, not by the gap after a miss: a
  gap is lost when its key typed a place the cursor had reached before, so
  letters deleted with a wrong one and typed again count, and the first key
  past a miss loses what it took over the test's median clean gap. A test
  that does not replay has no places, so it lists the count alone.
- **vs.** sets the test against the last 30 like it. Tests of 25 words
  stray by 7 or 8 WPM within a day, so a difference from the average is
  mostly noise: one within a standard deviation is called usual and gets no
  arrow. The day's mean strays less, and is what to watch.
- **Weak spots** rank the test's bigrams by practice's cost against the
  test's own baselines, so the screen needs no history; a bigram counts
  once missed or timed twice.
- **Typos** come from the session's slips: each miss with its word, its
  place and the input as it stood, which the keystroke log cannot give
  back since backspaces are not logged. A slip is *next* (`N`) when the
  key pressed was due one place later, and a typo is when most of its
  slips are; else the board says *adjacent* (`A`, keys touching on the
  staggered rows), *mirror* (`M`, same finger and row, other hand) or
  *other* (`O`). A slip is corrected when its place holds the right
  character in the end.
- `n` or tab starts a new test, `r` the same text again, `p` practice of
  your costliest bigrams, `q` quits.
- The plot is a port of `plc`'s `line_chart`: one column per sample, `●`
  start, `─ │ ╭ ╮ ╰ ╯` joins, a right-aligned label on every row, `┼ ┤ └`
  axis, six rows tall from its lowest sample. Samples are resampled to
  the available width.
- The heatmap is one row of tiles per key row: each key's own label shaded by
  level on a five-step grey ramp, white to dark (`plc`'s fixed thresholds),
  or dark to white under `theme = dark`: the best tile is the one nearest
  the terminal's background, which oui is told rather than asks for,
  untyped keys dimmed, a tiled legend. Without colour (`oui stat` piped)
  each label carries `plc`'s `· ░ ▒ ▓ █` shade instead.

## Model

### Keystrokes

Every printable key press — including space and wrong keys — is logged as

```rust
pub struct Keystroke {
    pub at: Duration,     // since the first keystroke
    pub expected: char,   // target character at the cursor (' ' past the end)
    pub typed: char,
    pub prev: Option<char>, // target character before the cursor
    pub chained: bool,    // previous keystroke was a hit, no edit in between
}
```

`expected` and `prev` are taken from the **target** text, so the bigram a
keystroke belongs to is the one the typist was supposed to produce, which is
what practice must target. Backspace is not logged; it only breaks the chain.

### Statistics

- **WPM** — characters of correctly typed words (plus their trailing
  spaces) / 5 per minute. **Raw** — every logged keystroke / 5 per minute.
- **Accuracy** — hits / logged keystrokes; corrected errors still count.
- **Latency** — for a chained hit, the gap since the previous keystroke.
  Gaps above two seconds are pauses, not typing, and are dropped.
- **Per key** and **per bigram** tallies: hits, misses, timed samples, total
  latency. Rankings: worst keys by miss rate, error bigrams by misses, slow
  bigrams by mean latency (at least two samples), typos as expected→typed.
- **Timeline** — hits in a trailing five-second window, as WPM, per second.

### Heatmap

Keyboard layouts (`qwerty`, `jcuken`) are rows of keys, each key the set of
characters it produces. A character is placed on its key directly, through
its lowercase form, or through its unaccented base letter (`ê` → `e` on
QWERTY), and tallies are summed per physical key. Without `-k`, the layout
is the one that places the most characters of the test, so Russian text
gets ЙЦУКЕН and everything else QWERTY.

### Funny mode

`--mode funny` walks a Markov chain over the language's passages, bundled
and the user's: which words follow the two before them, where the prose
goes on in more than one way, and else which follow the one before. The
fallback keeps walks from retracing a passage, so phrases read like the
language while sentences drift into nonsense. Words walk as the prose
spells them, capitals and punctuation included, so a sentence's end is
followed by a word that began one. With `--plain` the chain is built over
bare words instead, as in words mode, and takes `--with` extras the same.

### Plain prose

`--plain` strips text mode's passages, the prose funny mode walks and a
`FILE` to bare words: lowercase but for `I`, without the punctuation
around them, numbers and lone punctuation dropped. It strips at load, so
passage lengths and `-w` count what is typed; a passage left empty is
dropped. Modes that are bare already ignore it, and history records `plain`
only where it applied.

### Accents

Words are typed without accents unless `--accents` keeps them: on QWERTY
each takes a dead key or a chord, so what a test of French timed was the
input method. They come off at load, before `--plain` strips, by canonical
decomposition (`é` → `e`) and a short table for the Latin letters Unicode
does not decompose (`œ` → `oe`). Cyrillic letters are left whole, since
`й` and `ё` decompose too but have keys of their own; stress marks go. A
list keeps one of the words that then read the same, `ou` and `où`, or it
would draw them twice as often.

No word is added or dropped, so a place in a text is the same with accents
or without: `-c` finds it across the two, comparing words but for their
accents. Unlike `plain`, the config's `accents` goes for a `FILE` as well:
it says what the keyboard types, not how the text should read. History
records `accents` only where kept and held. Records from before the flag
kept them unsaid, so tests are compared by the words of those.

### Ngrams mode

`--mode ngrams:N` counts the N-letter runs inside the words of the same
passages, lowercased and split at anything not a letter, so `dit-il`
holds `dit` and `il` but no `t-i`. Counting running prose rather than the
word list weighs each n-gram by how often it is typed. Each word of the
test is one n-gram drawn by count: N=1 types single letters as often as
the language does, N=2 its bigrams. Tests record their mode as
`ngrams:N`; practice leaves them out, as n-grams typed apart set a pace of their own and their spaces fall
where the language's never do.

### Practice

`-p` ranks the bigrams of a language's recorded tests by time lost: the sum
of each clean gap over a baseline, plus three baselines per miss. The
baseline is the median clean gap after a space for word starts and after
any other key for the rest: every word has one start, so word choice can
only target the starts slower than usual. The 16 costliest bigrams, and
those behind moved or as-one fingering marks, are targets; words of the
bundled list (else of the passages) are ranked by target cost per
keystroke, the space after them included, and the top 150 form the pool.
Ranking is deterministic, ties keeping list order. Words are credited to
the target costing them the most, and no target leads more than a fifth
of the pool while words led by others remain, so one slow start such as
`␣ж` cannot fill it. The title names the three costliest targets and
`oui stat -p` prints them all with the pool.

`p` on the results sets the same practice up from what the app was launched
with, the mode aside, and sets the run aside: `r` returns to it, and `c`
and the reader still go on in its text. It replaced a drill that sampled
the run's own words by their weak bigrams over the last 20 tests; records
of those carry `drill` and are shown as practice.

### Reading test

`oui read` measures silent reading speed. A speed alone rewards skimming,
so each test ends in a check that needs no authored questions: sentence
recognition. Ten probes follow the text, each a sentence of it or a foil,
and the reader says which.

- **Foils** come from the unread remainder of the same text, so author,
  style and names give nothing away; one the text also holds is dropped.
  A foil must be unread, hence a test never reads to the end of its text
  and a bundled work serves once.
- **Targets** come one from each equal stretch of the text read, so no
  part can be skipped unasked. Each probe is old or new by its own coin:
  a fixed half would let the last answers be inferred.
- **Sentences** end at `.` `?` `!` before a capital, initials and listed
  abbreviations aside; those of 8 to 35 words are asked. A wrong cut makes
  a fragment, and targets and foils are cut alike, so it is no cue.
- **Text**: a FILE of running prose, read on from the last test of it (the
  record keeps the canonical path, the first word and the word count; a
  changed count starts over). The bundled passages are excerpts spread
  through each book, not prose that runs on, so a work read without a
  FILE is recorded as `continuous: false` and kept apart in stats.
- **Clock**: from the key that shows the first page to the one that leaves
  the last; no clock is shown, as it would hurry the reader. Time is
  logged per stretch of words shown, `[first, end, ms]`, not per page
  number, so a resize re-lays the pages and loses nothing.
- **Rates**: WPM at five characters a word for comparison with typing, and
  words as written a minute for comparison with published rates.
- **Pace**: `--pace WPM` slides the text through the typing screen's
  stripe by the clock instead, with no key to slow it: the same probes
  then tell whether that pace let the text in. It measures the fastest
  pace followed, not a speed of one's own, and a sliding line reads
  unlike a page, so the record carries `pace` and stats keep it apart.
  The end is timed from the pace, not from the frame that notices it.
  `space` pauses: the clock stops and the text is hidden, so a pause
  cannot be used to read again, and each run between pauses is a turn.
- **Blink**: `--blink` shows the paced text a word at a time instead
  (RSVP), since following a sliding line takes pursuit movements of the
  eyes that reading does not. Each word sits with its pivot, a letter
  left of its middle, at the centre of the stripe. The words share the
  time the text would slide past in, so the pace is the same figure in
  both views: each by its length, no less than four letters, plus a
  pause after a comma and twice that at a sentence's end. The record
  carries `view`; a paced record without one slid.
- **Counting**: a test counts from 80% right. Ten probes are a coarse
  gate (guessing passes one time in eighteen); the pooled rate is the one
  to trust.

Records go to `reads.jsonl`, apart from the typing history, whose readers
expect keystrokes. `oui stat` ends with them: answers pooled over
all tests, then per text and kind of text the median rates of the tests
that count.

## Code layout

```
src/
  lib.rs       module list
  words.rs     bundled lists, text sources, sampling
  accents.rs   accents off letters
  practice.rs  costliest bigrams and the words richest in them, for -p
  chain.rs     word chains over prose for --mode funny
  ngrams.rs    letter n-grams of prose as words for --mode ngrams
  session.rs   typing state machine and keystroke log
  sentences.rs sentence ends in prose
  probes.rs    sentences to recognise after a text, old and new
  read.rs      reading test: text, stretch read, pages turned, clock
  reads.rs     reading record and its scoring
  stats.rs     Report: WPM, accuracy, tallies, rankings, timeline
  plot.rs      plc-style line chart
  keyboard.rs  layouts, character → key, heat aggregation and glyphs
  geometry.rs  finger, hand and row per key; tallies summed over them
  fingering.rs the fingers really used, inferred from pair timing
  typos.rs     a test's typos: cause and words of each
  misses.rs    the time a test's misses lost
  ui/          typing and results screens (pure render functions)
  main.rs      CLI, terminal, event loop
  read_app.rs  `oui read`: which text, keys, event loop
  results_app.rs `oui results`: list, filter, keys, event loop
```

Rendering functions take plain data and draw into a ratatui `Frame`, so each
screen is tested against ratatui's `TestBackend`.

## CLI

```
oui [FILE] [-l LANG] [-w N | -t SECS] [-k qwerty|jcuken]
oui read [FILE] [-l LANG] [-w N] [-p WPM] [-r] [-i]
oui results [-l]
```

Help pages are laid out by hand in `src/help/`: clap neither groups flags
nor aligns the values they take. `-h` is one screen, `--help` adds the
config and the files; tests hold every page to the flags, commands and
values there are, and to 80 columns.

`FILE` types a text in order instead of random words. `-w` defaults to 50
random words, or the whole text for a file; `-t` switches to a timed test.

## History, stats and config

- Every test with a keystroke is appended to `~/.oui/history.jsonl`
  (`$OUI_HOME`): a versioned summary plus the target words, typed words and
  raw keystrokes, so stats are recomputed rather than trusted. Newer or
  unreadable lines are skipped. A cited passage's source is kept too, as an
  optional field, so older readers and records are unaffected.
- Keystrokes are logged without the edits between them, so a record is
  replayed (`session/replay.rs`) by inferring the fewest backspaces under
  which every key falls where it was logged and the text ends as it was
  submitted. Where a typo's input could have been one of several, that
  picks one; a record no edits explain has no places nor slips.
- A record may carry `flags`, plain strings so ones a build does not know
  survive a rewrite. `incognito` (`-i`, or `i` on the results, which
  rewrites the line in place) keeps a test out of `oui stat` unless
  `--all`, as stopping it with esc does, its keys telling of a run
  abandoned; practice and `-c` still use both, and nothing is deleted.
  Older builds ignore the field and count such tests.
- `oui stat` combines the records: a `plc stat`-style block, WPM per test
  and the recent texts, which list left-out tests too, marked;
  `--detailed` adds both heatmaps over every keystroke and the rankings.
  `--plot dots` and `--plot ribbon` draw WPM on a braille canvas (2×4 dots
  a cell) for four times the vertical resolution of the box-drawing line,
  labels a whole step apart. The mean WPM is a dim line of the plot's
  own strokes in the blanks of its row, so it never covers the trend,
  dashed without colour to tell the two apart. The mean raw WPM is a
  tick: raw is a reference for a plot of WPM, not a level the trend
  crosses. Both numbers go in the key: beside their rows they made the
  widest line, next to a label rounded to another value.
- `oui results` picks a recorded test and draws it on the same results
  screen. It lists the tests stats leave out too, marked, as nothing else
  reaches them. A test is compared with those before it alone, so it reads
  as it did when it ended. A new test, `c`, practice and `O` need the
  source it was drawn from, which a record does not hold, so `n` and `p`
  turn through the list there.
- `r` on any typing results types the same text again. The text is familiar,
  so the record is flagged `retry` and left out of the stats, of what other
  tests are compared with and of what `-c` goes on from; practice still
  draws on it.
- `--geometry` adds the key and bigram tallies summed per finger, row and
  hand move. Fingers follow touch typing on the ANSI board, keyed by
  physical position, so every layout shares them. The fingering the
  timing implies is inferred per layout from median gaps between pairs of
  keys, against the median gap of them all. Rhythm pools squared
  deviations from each test's own mean, so getting faster over months does
  not read as unevenness.
- `~/.oui/config` defaults every test flag in `plcrc` format; flags win. It
  is tracked in `~/.rc/oui/ouirc` and linked here, while the history is
  snapshotted into the private `~/.rcstate` by its `sync.sh`.

## Later

More layouts (Mac variants, Dvorak, Colemak); per-day views, possibly as
`plc oui` reusing plc's calendars once the history is long enough to pay.
