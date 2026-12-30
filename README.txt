OUI
===

A terminal typing test that tells you where you are slow, not just how fast
you are. Alongside ttyper's WPM, accuracy and worst keys, oui shows the
two-key combinations you fumble, the bigrams that cost you the most time,
and a keyboard heatmap of both -- and keeps every test, so practice and
oui stat work from your history, not one run.

Named after the word its author finds hardest to type.


-------------------------------------------------------------------------------
INSTALL
-------------------------------------------------------------------------------

    > cargo install --path .

-------------------------------------------------------------------------------
USE
-------------------------------------------------------------------------------

    > oui                       # 50 random English words
    > oui -l russian            # Russian words, ЙЦУКЕН heatmap
    > oui -W p,n                # with punctuation and numbers mixed in
    > oui -m text -l french     # a passage of real French prose
    > oui -m text:classics      # a passage of the bundled classics only
    > oui -m t:c -P             # the same, lowercase and unpunctuated
    > oui -l french -a          # French words with their accents
    > oui -c                    # on from where the last text test stopped
    > oui -m text:external      # a passage of external texts (see below)
    > oui -m funny              # words that follow each other as in prose
    > oui -m funny -P           # the same, lowercase and unpunctuated
    > oui -m n2                 # the language's bigrams, one a word
    > oui -p                    # words that drill your costliest bigrams
    > oui -t 60                 # a timed test of 60 seconds
    > oui read book.txt         # reading speed instead (see OUI READ)
    > oui notes.txt             # your own text, in order
    > oui stat                  # everything recorded so far
    > oui results               # the results of any past test

Flags:

    FILE              Type this text in order instead of random words.
    -l, --language    english (default), french, russian; for text mode,
                      also any language you keep texts for.
    -m, --mode        words (default); text: a passage of real prose, any
                      of a work picked at random from the classics, your
                      texts and external ones;
                      text:classics (or t:c): the bundled classics only;
                      text:external (or t:e): the external texts only;
                      funny (or funnywords): words that follow each other
                      as they do in that prose, punctuation and all, so
                      sentences almost mean something;
                      practice: see -p; ngrams: that prose's single
                      letters, one a word, each as often as it holds it,
                      and ngrams:N (or n:N, nN) its runs of N letters, so
                      -m n2 types bigrams. Each also takes its first
                      letter: -m t.
    -p, --practice    Short for -m practice: random words richest in the
                      bigrams that cost your recorded tests of the language
                      the most time; see PRACTICE.
    -W, --with        Extras for random words, comma-separated:
                      punctuation, numbers, capitals, symbols (or p, n, c,
                      s).
    -P, --plain       Type prose plain: lowercase, bare of punctuation and
                      numbers. For -m text, whichever texts, -m funny and
                      a FILE; --plain=false overrides the config. -W
                      extras go into funny mode only when it is plain.
    -a, --accents     Keep the accents of words and texts, in any mode and a
                      FILE. They are typed without by default: é as e, œ as
                      oe. Russian ё and й are letters with keys of their
                      own and stay. --accents=false overrides the config.
    -w, --words       Words in the test: 50, the whole file, or one
                      passage.
    -t, --time        Make it a timed test of this many seconds.
    -v, --view        How the text to type is shown: slide (default), one
                      line gliding past the cursor, which stays at the
                      centre; page (or plain), the whole text, wrapped,
                      with the cursor moving along it; both, the line over
                      the page; or scroll, the wrapped line you type with
                      the one before it and the one after, moving up a line
                      at a time. Not --plain, which is about the words.
    --wrap            The most characters a line of the text holds: 66 by
                      default, a comfortable measure to read. The sliding
                      line is as wide, though it does not wrap. A narrower
                      terminal makes for shorter lines. -w is the number of
                      words.
    -k, --layout      Heatmap layout: qwerty or jcuken (alias йцукен);
                      detected from the words when omitted.
    -i, --incognito   Record the tests flagged incognito: oui stat leaves
                      them out, practice and -c still use them.
    -c, --continue    Go on from where the last recorded test of FILE, else
                      of text mode, stopped, in that test's mode, language
                      and --plain, with its accents if it kept them; -m, -l
                      and -P pick which test to go on from instead.

Text mode bundles openings of public-domain classics (Austen, Dickens,
Proust, Hugo, Толстой, Пушкин, Гоголь…). Curly quotes, «», em dashes and
the like are folded into what a keyboard types. oui stat shows every text
test as text, whichever texts it drew on.

-------------------------------------------------------------------------------
KEYS
-------------------------------------------------------------------------------

While typing:

    space                    Submit the word.
    backspace, ctrl-h        Delete a character, or reopen a wrong previous
                             word.
    ctrl-w, ctrl-u,          Delete the word.
    alt-backspace
    tab                      Restart with new words.
    esc                      Show results; quit if nothing is typed yet.
    ctrl-c                   Quit.

The words typed fade, but for the letters you missed, which stay red. Over
the box is what you type and how many words are done, or the time left of a
timed test, with your misses so far; under it, where the text is from. How
fast you were is on the results. The keys at the bottom go once you type.

On the results screen o shows the text you typed -- hits green, misses red, the
rest dimmed, with its citation; up/down, or ctrl-n/ctrl-p, scroll it and o goes
back -- r types the same text again, n or tab starts a new test, p starts
practice, i flags the test just typed incognito -- and i again counts it: the
mark beside the key fills, ●, while it is flagged, and the line under the title
says incognito -- and q quits. For a text or a file, c continues it: the next
test starts where this one stopped, so a text can be read through passage by
passage. A new text test starts on a random passage of a work picked at random,
so a work that comes up again rarely opens the same way.

O opens that work to read: its passages in order, the ones behind your place
dimmed, with the same keys to scroll. The passage at the top is marked, and
enter starts typing from it; O or esc goes back to the results.

p practises as oui -p does, in the language and with the -w or -t you started
with: see PRACTICE. Its tests are recorded as practice. p, or tab while
typing, practises on; n or tab on the results goes back to the test you came
for. c and O still know your place in the text.

-------------------------------------------------------------------------------
PRACTICE
-------------------------------------------------------------------------------

-p ranks every bigram of your recorded tests in the language by the time it
costs: the gaps over your usual one (the median after a space for word
starts, after any other key otherwise), plus three usual gaps per miss. The
16 costliest, and the pairs behind the fingering marks of oui stat -g, are
the targets; the 150 words of the language's list with the most target cost
per keystroke are the pool a test draws from at random, honouring -w, -t and
-W. No target leads more than a fifth of the pool while others still have
words, and the title names the three costliest. Practice tests are recorded
like any other, so the pool follows your typing as it improves. p on the
results of any test starts the same practice. Ngrams tests are left out: n-grams typed apart set
a pace of their own, with spaces where the language never has them.
oui stat -p lists each language's targets -- pairs, misses, mean gap, time
lost -- and the words they draw.

-------------------------------------------------------------------------------
READING THE RESULTS
-------------------------------------------------------------------------------

  - WPM counts correctly typed words only; raw counts every key. Accuracy
    counts corrected mistakes too.
  - Misses give the keys missed, the time they lost -- typing again what
    you had reached, and hesitating after one -- and the WPM without it,
    every word being right. It is a ceiling: typing with more care is
    slower too.
  - Beside them the test is set against the last 30 like it. Usually is
    their mean, one standard deviation either way: about two tests in
    three fall within it, so a test there is as usual, and only one
    outside gets an arrow. With fewer than five there is no telling, and
    the arrow is always shown. Today is the mean of the day's tests like
    it, those oui stat counts, beside that of the seven days before.
  - The plot is WPM over a trailing five-second window, so slowdowns show
    instead of averaging away. Rhythm is the mean gap between clean keys
    and how far the gaps stray from it.
  - The grey line across the plot is the test's WPM, avg: the pace over it
    was faster, under it slower, and where the pace runs along it the line
    gives way. The axis counts from it in even steps, each number at the
    middle of its row. The heavier tick on the axis is the raw WPM, its
    number in place of that row's label. The title names both, unless the
    terminal is too narrow.
  - Weak spots are the pairs of keys that cost the test the most time:
    each clean gap over the test's usual one, plus three usual gaps a
    miss. A pair is listed once it was missed, or timed twice. ␣ marks a
    word boundary, so ␣t is starting a word with t; pauses over two
    seconds are left out. p practises the same cost over all your tests.
  - Typos give the key wanted and the key pressed, how often, a letter
    for the likely cause, and the words it happened in beside what stood
    typed, the wrong letter underlined. A is a key touching the right
    one, N the next key pressed a place early, M the right finger and
    row on the wrong hand, O anything else.
  - The heatmaps shade each key's tile, one by mean latency and one by
    miss rate, white (best) to dark grey (worst); dim keys were never
    typed. On a dark terminal set theme = dark, or pass --theme dark, and
    the greys run the other way, so the worst keys still stand out.
    $OUI_THEME says the same from the environment, over the config and
    under the flag, for a shell that switches themes.
    Piped, oui stat shows plc's · ░ ▒ ▓ █ after each key instead.
  - A terminal under 90 columns shows the sections one under another.
  - oui stat ranks error bigrams, the target pairs whose second key you
    missed, and slow bigrams, the pairs with the longest gap between keys.

-------------------------------------------------------------------------------
OUI READ
-------------------------------------------------------------------------------

oui read times silent reading, and checks that the text was taken in
without anyone having written questions about it:

    > oui read book.txt         # 400 words of a book, from your place in it
    > oui read article.md       # a markdown article, its prose only
    > oui read -w 800 book.txt  # a longer stretch
    > oui read -r book.txt      # from the start of the book again
    > oui read -p 350 book.txt  # the text slides past at 350 WPM
    > oui read -p 350 -b book.txt   # or blinks past, a word at a time
    > oui read -l french        # excerpts of a bundled French work

The text stays hidden until space starts the clock. It comes a page at a
time, at most 72 columns wide -- space, enter, → or j turns the page, ← or
k turns back -- and the clock stops when the last page is left; none is
shown meanwhile. Then ten sentences come one by one, the text gone: y or →
if the sentence was in what you read, n or ← if it was not. Those that
were not are from the part of the same text still unread, so nothing but
having read tells them apart; each is one or the other by its own coin, so
their number tells nothing either. esc abandons a test unrecorded.

The results give the speed twice: WPM at five characters a word, as typing
tests count, and words as written a minute, as reading rates are published
(about 240 for English non-fiction). A test counts when 8 of 10 sentences
are told right; guessing gets there one time in eighteen, so trust the
rate over many tests more than any one. r reads on, i flags the test
incognito or counts it again.

A FILE of running prose -- a book from Project Gutenberg, an article -- is
the text to measure with: each test reads on from where the last one
stopped, in whole paragraphs, and stops short of the end so that sentences
are left to ask about. Without a FILE the excerpts of a bundled work are
read, one never typed nor read before; excerpts do not read as a story
does, so these tests are marked and kept apart from the others. Tests go
to ~/.oui/reads.jsonl: the time on each page and every answer.

-p WPM tests a pace instead of finding yours: the text slides through the
stripe of the typing screen at that speed, five characters a word, with
no way to slow it or go back, and the same ten sentences follow. space
holds the text out of sight with its clock stopped, and lets it go on;
esc or q abandons the test unrecorded. Such a test counts when the pace
still let the text in; raise the pace until it does not. A sliding line
is harder to read than a page, so the paces that count say nothing of
your speed on a page, and stats list them apart.

-b, --blink shows the paced text a word at a time in one place instead,
so the eyes stay still: each word is set with the letter the eye takes it
in best from, a little left of its middle and in bold, at the centre of
the stripe. Words share the time the text would take to slide past by
their length, a short one no less than four letters' worth, and stay
longer before a comma and longer still at the end of a sentence. Nothing
can be read again, which costs understanding well before it costs speed,
so a pace that counts blinking is not one for a page either. -s, --slide
names the default.

oui stat ends with these tests: how many count, the sentences told right
over all of them with hits and false alarms, then per text the median WPM
and words a minute of the tests that count -- running prose, excerpts
and sliding and blinking tests on rows of their own. -n and -s select them as they do
typing tests.

-------------------------------------------------------------------------------
HISTORY AND STATS
-------------------------------------------------------------------------------

Every test that saw a keystroke is appended to ~/.oui/history.jsonl as it
ends: a summary plus the raw keystrokes, so any statistic can be recomputed
later. Three kinds of test stay in the history but out of oui stat, which
says how many it left out, unless given --all (alias --incognito):

  - One flagged incognito, by -i or by i on its results: "flags":
    ["incognito"].
  - A retry, the text of a test typed again: "flags": ["retry"]. The text
    is familiar, so it goes faster than a new one. No test is compared
    with it, nor does -c go on from it.
  - One stopped with esc before its end.

Practice draws on them all the same, and -c on all but retries. oui stat
reads the history back:

    > oui stat                      # all tests: stats, WPM per test, texts
    > oui stat -d                   # plus heatmaps and key and bigram
                                    # rankings
    > oui stat -n 20 -s russian     # the last 20 Russian tests
    > oui stat --by week            # a table of weeks, WPM plotted per week
    > oui stat --plot ribbon        # WPM as a median and its spread
    > oui stat --all                # incognito, retried and stopped too
    > oui stat --geometry           # plus fingers, rows and hand moves
    > oui stat --practice           # plus what -p targets, and its words

-b, --by day|week|month groups tests by calendar period (ISO weeks, in the
time zone each test was taken in): tests, time typed, mean and best WPM and
accuracy per period, with the plot showing the mean per period instead of
every test. Its y-axis starts at the slowest value's ten, not at zero, so a
trend of a few WPM stays visible. The same scale runs down its right side
in CPM, characters a minute: five to the word of WPM.

A grey line crosses the plot at the mean WPM of its tests, avg, drawn as
the plot is but dimmed, or dashed where there is no colour. A tick on the
axis marks their mean raw WPM, so the gap between them is the speed lost to
errors. The key under the plot gives both numbers, an arrow after one off
the scale. With --by both are still means over tests, not over periods.

--plot steps|dots|ribbon picks how WPM is drawn. steps (the default) is a
line of box-drawing characters, one level a row. dots draws it in braille,
four levels a row and two values a column, its rows a whole number of WPM
apart from the tightest floor that fits. ribbon draws, on the same scale,
the rolling median over a band from the lower quartile to the upper,
reaching a fortieth of the values (two at least) either side; in colour the
band is grey, without it the median is cut out of the band.

Text-mode tests are recorded with their passage's citation, and oui stat
lists the last ten under Recent texts: when, how fast, how accurate, and
what it was. Tests it leaves out are listed all the same, marked incognito
or stopped.

oui results opens any recorded test on the results screen it ended on. It
lists them all, newest first, incognito ones marked ○ and stopped ones
stopped; what you type filters them by day, kind and citation (or the text,
where it cites nothing), every word of it having to match:

    > oui results                   # pick one
    > oui results -l                # open the latest at once

    enter                    Open the test picked.
    up/down, ctrl-n/ctrl-p   Move; page up/down, home and end too.
    ctrl-h, ctrl-w, ctrl-u   Delete a character of the filter, a word (as
                             alt-backspace does), or all of it.
    esc                      Quit.

On an open test n turns to the next one down the list, which is older, and p
to the one above it; r types its text again, o shows it, i flags the test
incognito, esc goes back to the list and q quits. A retry is a test of its
own, opened as it ends at the top of the list; of a test stopped or timed only
the words it got to are known, so those are what it types. It is compared with
the 30 tests before it, not with later ones. Backspaces are not recorded, so
where keys fell is worked out from the rest: now and then a typo's word shows
a wrong key more or less than you typed.

Rhythm is the mean gap between keys, its standard deviation within each
test, and that deviation as a share of the mean: the higher it is, the more
uneven the typing, whatever its speed.

-d, --detailed adds both heatmaps and the rankings of worst keys, error and
slow bigrams and typos over every recorded keystroke.

-g, --geometry adds where those keys sit under the hands, in standard touch
typing on the one board every layout shares: keys, share, miss rate and
mean latency per finger and per row, then per hand move between consecutive
keys -- alternating hands, same hand, same finger on two keys, the same key
twice, or to and from space. Same-finger bigrams, the slowest move, are
listed by the time they took in all. Last come the fingers per key,
numbered as in typing courses (1–4 left pinky to index, 7–0 right index to
pinky): the standard board, then per layout the one your timing implies.
Standard same-finger pairs typed quickly, or pairs on different fingers
typed as slowly as one finger, move a key (? where no finger clearly takes
it, ≈ where neighbouring fingers move as one), each mark listed with the
pairs behind it.

$OUI_HOME moves ~/.oui elsewhere; the config stays in ~/.ouirc.

-------------------------------------------------------------------------------
CONFIG
-------------------------------------------------------------------------------

~/.ouirc defaults any test flag, one key = value a line, in the same format
as plcrc; flags override it. Unknown keys are errors.

    language = russian
    mode     = words          # or text, text:classics, funny
    with     = punctuation, numbers
    plain    = true           # as --plain; a FILE ignores it
    accents  = true           # as --accents, for a FILE too
    words    = 50             # or time = 60
    layout   = auto           # or qwerty, jcuken
    view     = slide          # or page, both, scroll
    wrap     = 66             # characters a line of the text holds
    theme    = light          # or dark: your terminal's background

Your own passages for -m text go in ~/.oui/texts/<language>/*.txt,
separated by blank lines. A line [[Author, Work (year)]] cites the passages
after it, shown under the text as you type and on the results. oui --help
lists all of this too.

    [[Jane Austen, Emma (1815)]]
    Emma Woodhouse, handsome, clever, and rich, ...

    Another passage from Emma.

-------------------------------------------------------------------------------
EXTERNAL TEXTS
-------------------------------------------------------------------------------

oui external DIR... (or oui ext) extracts passages from an archive of
markdown articles, such as a feed reader's -- each with --- front matter
giving its title, url or guid, published and feed -- into ~/.oui/external/:

    > oui external ~/feed/feeds   # ~/.oui/external/english.txt, russian.txt

Only plain paragraphs are kept, cut at sentence ends into passages of 30 to
110 words, sorted by language and cited by feed, title and year; at most
three come from one article. ~/.oui/external/readme.txt explains the
directory, logs each run (date, articles, passages per language, source)
and lists every article used, one tab-separated line each: date, languages,
feed, guid or url, title. Running it again appends only the articles not
listed yet. -m text:external types these passages alone, -m text among the
classics and your texts. The articles stay their authors' copyright, so external
texts are extracted locally and never bundled.

-------------------------------------------------------------------------------
BUNDLED WORDS AND TEXTS
-------------------------------------------------------------------------------

Word lists hold the most frequent forms in the bundled books, found in at
least four of them, without names or archaic forms. Passages are taken
verbatim from public-domain classics -- Project Gutenberg for English and
French, ilibrary.ru for Russian -- spread through each book and cited by
author, work and year; old French spellings are left out:

    Language    Words    Passages    Works
    English     5,000    2,000       139
    French      5,000    2,000       116
    Russian     5,000    2,000       132

-------------------------------------------------------------------------------
FILES
-------------------------------------------------------------------------------

    src/main.rs         CLI, config merge, terminal and the event loop
    src/read_app.rs     oui read: its texts, keys and event loop
    src/results_app.rs  oui results: its list, keys and event loop
    src/help.rs         the -h and --help pages, in src/help/
    src/session.rs      the typing state machine and keystroke log
    src/session/replay.rs
                        a recorded test as a session again
    src/stats.rs        WPM, accuracy, timeline, key and bigram tallies
    src/history.rs      the history.jsonl and reads.jsonl store
    src/read.rs         the reading test: its text, pages and clock
    src/reads.rs        a reading test as recorded and scored
    src/sentences.rs    where the sentences of prose end
    src/probes.rs       the sentences asked after a text
    src/summary.rs      oui stat
    src/geometry.rs     finger, hand and row per key; tallies over them
    src/fingering.rs    the fingers your timing implies
    src/config.rs       ~/.ouirc
    src/misses.rs       the time a test's misses lost
    src/words.rs        word lists, passages, texts
    src/accents.rs      accents off letters
    src/external.rs     oui external: passages from a markdown archive
    src/practice.rs     the costliest bigrams and the words for -p
    src/typos.rs        a test's typos, their causes and words
    src/chain.rs        the word chains behind --mode funny
    src/extras.rs       --with punctuation, numbers, capitals, symbols
    src/keyboard.rs     layouts, character-to-key mapping, heatmap tiles
    src/plot.rs         the line chart, ported from plc
    src/ui/             the typing, results and other screens
    resources/          word lists and bundled texts
    docs/design.md      design notes

-------------------------------------------------------------------------------
LICENSE
-------------------------------------------------------------------------------

MIT — see LICENSE.
