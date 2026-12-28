# McPhee cross-project design

One personal spellcheck system, reused everywhere: the creator's article
editors, prompt boxes, one-off pages, and the unified `personalized-spelling`
Firefox add-on (`personalize-spelling-mcphee/`) that checks form inputs the
creator has allowed and optionally hard-blocks submission on those forms. This
document records the architecture decisions so each host copy can catch up to
master verbatim via `scripts/sync-hosts.sh`.

## Personalization model (borrowed from cSpell)

cSpell (VS Code's spellchecker) has the best-studied personalization layering,
and McPhee adopts its two core ideas:

1. **Word lists always union; settings override.** Merging configuration never
   loses dictionary words. This is what makes multi-source dictionaries and
   sync trivially safe: a word list is a grow-only set, so merge = union, and
   removal is an explicit, rare operation.
2. **Dictionaries have scope; exactly one scope has `addWords`.** cSpell scopes
   dictionaries `user` / `workspace` / `folder` and marks which one the
   "add word" action writes to. McPhee's equivalent layers:

| layer | McPhee mechanism | grows via | scope |
| --- | --- | --- | --- |
| base language | Hunspell en_US (vendored; original file plus optional 2026 ESDB file, each its own spellchecker) | never (replace file) | universal |
| built-in autofix | `COMMON_TYPOS` map | canonical repo commits | universal |
| project jargon | `extraWords` + `autofixMap` options | project commits | per project |
| personal dictionary | localStorage under `customDictStorageKey` | `addCustomWord` (the only `addWords` layer) | per user, per origin |
| context rules | profiles (`standard`/`strict`/`casual`) as presets over per-checker optionsets (`enabled` / `order` / `params`); per-call `rules` still apply | code | per textarea / per call |

Profiles are cSpell's `languageSettings`/`overrides` analog: the word layers
stay constant while rule strictness flips per context. The "japanese" use case
(intentionally lowercase, unpunctuated prose) is `casual`; a form that must not
be submitted with errors is `strict` + `guardForm`.

## Personal dictionary sync (built: v3.13.0, `options.remote`)

Problem: localStorage is per-origin *and* per-browser. Words added in one
host app still nag in another; words added on the desktop nag on the
laptop.

Options considered:

- **Extension `storage.sync`**: 100 KB total / 8 KB per item / 512 items;
  requires sharding the word list across keys; Firefox for Android doesn't
  sync it; only reachable from the extension, not from ordinary pages.
  Verdict: wrong as the canonical store.
- **Grammarly/LanguageTool model** (account-backed server dictionary): correct
  architecture, and the creator already runs a personal always-on server.
- **Flat file in each repo**: no good; per-machine, needs commits for words.

Decision: **the creator's server is the dictionary hub**; every client keeps
localStorage (or extension `storage.local`) as an offline cache and
union-merges with the server.

Contract implemented on the hub behind its authenticated admin prefix:

```text
GET  /<ADMIN_PREFIX>/api/mcphee/dict/
     -> { "updated": "<iso8601>", "words": [...], "ignored": [...], "notRare": [...] }
POST /<ADMIN_PREFIX>/api/mcphee/dict/
     body { "add": [...], "remove": [...],
            "ignoreAdd": [...], "ignoreRemove": [...],
            "notRareAdd": [...], "notRareRemove": [...] }
     -> same shape as GET (post-merge state)
```

- Storage: one row per user server-side holding sorted NFC-normalized lowercase
  lists for personal dictionary words, ignored words, and not-rare words.
  Session auth = identity; CSRF protected; no per-word metadata needed.
- Client behavior (`options.remote` on `McPhee.create` and `sw.syncRemote()`):
  on create, flushes any queued offline mutations or GETs the remote state and
  union-merges into local storage; `addCustomWord` / `removeCustomWord` /
  `ignoreWord` / `unignoreWord` / `markNotRare` / `unmarkNotRare` queue
  mutations in localStorage and POST them, replaying queued changes on the next
  successful sync.
- Conflict story: adds are a set union, so concurrent adds commute; explicit
  removals delete locally and post `remove` / `ignoreRemove` / `notRareRemove`.
- The Firefox add-on supports an optional user-configured hub URL (`Sync` in
  the popup) using the same JSON contract.

## Form-submission gating (built: `guardForm`)

`guardForm(form, opts)` is the reusable primitive: capture-phase submit
listener + optional `watch` mode that live-disables submit buttons while
blocking issues exist. Two policies worth naming:

- A guard is a hard block everywhere (v3.0.0, author's decision 2026-08-02:
  no escape hatches — if the mechanism works, rely on it). The response to a
  false positive is add-to-dict, which unblocks immediately. Through v2.1.0
  `allowOverride` let an unchanged resubmit within 6 s pass; removed.
- `watch: true` is the "insists" mode — the submit button stays disabled
  while blocking issues exist, instead of rejecting at submit time.

## Repetition detectors (`echo` + `obscureRepeat`; phrase echo added v3.9.0)

Inspired by John McPhee's use of Kedit's `All` command (*Draft No. 4*,
"Structure"): show every occurrence of a chosen word with the distances
between them, reconsider any distinctive word appearing twice in a piece, and
respace ordinary words that bunch. (Originally misattributed here to Peter
Matthiessen, whose "you often do plagiarize yourself" is real but manual.)
Design decisions:

- **General phrase discovery, not a phrase list**: `echo` compares every pair
  of dictionary-known word starts within `echoWindowWords` and extends each
  pair to its maximal identical multi-word sequence. Matching is
  case/apostrophe-insensitive but otherwise exact; function words participate,
  so two nearby uses of "at all" are found without naming that phrase in
  advance. Punctuation, exclusion zones, misspellings, and active non-repeat
  issues bound phrases. Competing nested matches are ranked by how much
  repeated text they explain, yielding one useful full-span row rather than
  rows for every contained bigram and trigram. Phrase echoes supersede weaker
  single-word echoes over the same spans.
- **Frequency data over word lists**: a single vendored rank list
  (`vendor/wordfreq/en-30k.txt`, Norvig's Google-corpus counts) powers both
  word-level detectors and their exemptions. Rank thresholds, not booleans,
  so sensitivity is a dial: `echoCommonRank` (2000) keeps everyday individual
  words out of echo; `obscureRank` (10000) defines "obscure". Phrase discovery
  does not use frequency gates because the repeated sequence itself is the
  signal. The web corpus skews odd in places (it ranks "deliberate" as rare),
  which errs toward flagging — the right direction for a style aid with a
  one-click dismiss.
- **No autofix, ever**: unlike spelling, repetition has no mechanical
  correction — choosing the replacement word is exactly the author's job. The
  tooling's whole duty is *locating* the echo (marks, hover highlight, click to navigate) and
  getting out of the way (dismiss).
- **Explicit repetition exemptions (never silent from `+dict`)**: Adding a word
  to the personal dictionary (`addCustomWord`) or `extraWords` establishes that
  the spelling is valid without silently exempting it from repetition checks
  (per `docs/ARCHITECTURE-PRINCIPLES.md`, owner decision 2026-12-27). Repeated
  custom words stay listed until explicitly approved for this writing use case:
  `ignoreRepeat(value)` dismisses a word or exact phrase for the current session
  (deliberate anaphora or topic vocabulary in one piece), while
  `markRepeatExempt(word)` / `markNotRare(word)` explicitly exempt a word across
  sessions. For a phrase, the dismissal key is its exact normalized token
  sequence and suppresses the weaker component-word echoes it superseded.
- Plural/possessive folding is naive (strip `'s`, strip one trailing `s` from
  5+-letter non-`ss` words) — good enough for detection; real stemming would
  add false pairs.

## Firefox extension — personalized-spelling (v0.4.0, `personalize-spelling-mcphee/`)

One unified WebExtension replacing the older split between McPhee Guard
(`extension/`, retired in 3.13.0) and `personalize-spelling-mcphee`. The
creator allows individual form inputs on individual sites; only then does
McPhee see that field, highlight it, offer suggestions, and optionally enforce
a hard submit block on that form's submit button.

- **Opt-in per field.** A one-click teach (popup → click the editable)
  stores a selector for that origin. That per-form step is the creator's
  product choice ("only if allowed by you to see/know about it"), not a
  legal requirement. Firefox's host-permission prompt is separate: it
  only lets the add-on run on the page at all. Selectors prefer stable
  attributes (`data-testid`, `id`, `name`, `aria-label`) and are resolved at
  event time so SPA re-renders cannot stale them.
- **Optional per-form hard submit guard.** Any allowed form row in the popup
  has a `block submit` action (click the submit button to attach a guard;
  `remove guard` clears it). When guarded, capture-phase blocking intercepts
  clicks on the guarded button and Ctrl/Cmd+Enter inside the guarded field
  whenever misspellings remain (excluding @handles, #hashtags, and URLs).
  A toast lists the misspelled words with `+ dict` buttons. Hard block, no
  escape hatch (author's decision 2026-08-02): the only ways through are
  fixing the words or `+ dict`, and the guard fails closed while dictionaries
  are still parsing.
- **Docked default, remembered per site.** The suggestions panel sits
  beside the allowed form when side room allows, or cleanly below/above when
  the composer fills the viewport so the dock never overlaps the input or its
  submit button. A **+** on that form's side expands or shrinks it. Several
  allowed forms on one page each have their own **+**. The docked-vs-drawer
  choice is stored per origin in extension storage (`mcphee_spelling_ui`).
- **Textarea overlay** uses library `attach()` (mirror). **Contenteditable**
  uses range-rect highlights (including khaki `caps` marks) with dirty-checked
  refresh and rAF reposition. Fail closed: if a range's text does not match
  the analyzed span, highlighting hides; the panel still lists issues
  (different job).
- **One shared personal dictionary.** `storage.local` keys `mcphee_dict`,
  `mcphee_ignored`, and `mcphee_notrare` are shared across all sites and live
  in sync between the panel and the submit-guard toast via `storage.onChanged`.
  An optional dictionary hub URL (`mcphee_remote_url`, set via `Sync` in the
  popup) syncs those lists using the `options.remote` contract.
- **Local debug first.** Temporary add-on via `about:debugging`. Listed
  on AMO so anyone can install it after Mozilla review.

## Overlay correctness (v3.4.0): how we never show wrong highlights

Misaligned highlights were observed repeatedly during development. This
section is the systematic answer: why they happen, why the architecture is
what it is, and the invariants that now make wrongness self-detecting.

### Why not a different library or API?

Every option for coloring text inside a `<textarea>` was considered:

- **CSS Custom Highlight API** (`::highlight()`): the modern right answer
  for DOM text — but it operates on Ranges over text nodes and cannot see
  inside a textarea's value. Not applicable.
- **contenteditable / editor frameworks** (CodeMirror, Monaco,
  ProseMirror): these own the text surface, so their highlights can never
  drift — but they replace the textarea, its native undo, its mobile
  behavior, its form semantics, and every consumer's existing wiring.
  McPhee's contract is "drop in next to a plain textarea", so owning the
  surface is out.
- **Mirror-div overlay** (what McPhee and every textarea-highlighting
  library — highlight-within-textarea etc. — uses): the only approach
  compatible with keeping the native textarea. Its single failure mode is
  *divergence*: the mirror wrapping differently than the textarea.

So the architecture keeps the mirror, and treats divergence as a detectable,
recoverable error rather than a hope.

### The three invariants

After every render these must hold, or the marks are lies:

1. **Content parity** — `backdrop.textContent === textarea.value + "\n"`
   (the trailing newline is the scroll-parity line). Guarantees every mark
   sits on exactly the characters the analysis measured.
2. **Origin parity** (v3.13.0) — the backdrop's rendered bounding box sits
   within 1.5 px of the textarea's client-box origin on both axes. Catches
   site CSS margins or offsets on the textarea that would shift every mark by
   a constant offset even while wrap heights match.
3. **Wrap parity** — both boxes' TRUE content heights are equal (±2px).
   Same text + same metrics + same width ⇒ same wrap points ⇒ same height;
   a height difference is direct evidence the layouts diverged (fonts,
   zoom, box-sizing, site CSS, anything). Content height is measured by
   momentarily setting `height: 0` and reading `scrollHeight` (both writes
   in one layout pass, no paint in between). Raw scrollHeights were
   compared through v3.9.0, and that check was VACUOUS whenever the text
   fit inside the visible box: scrollHeight clamps to the element's own
   height, so short text in a tall textarea — the most common state —
   would accept any wrap divergence, even a completely wrong font.

   The measured element also gets `flex: none`, because `height: 0` alone
   does not collapse a textarea that a flex host grows. Since 3.12.2 the
   host holds its current height during the measurement. Before, the
   collapse shortened every ancestor for that layout pass. A page or
   scroll container scrolled near the end of its content clamped its
   scroll position to the shorter content and stayed there after the
   height came back. In Firefox each check then scrolled the page up
   whenever the view reached past the textarea's bottom edge. An empty
   value passes wrap parity without a measurement: it has no marks to
   misplace, and its scrollHeight measures the placeholder, which the
   backdrop does not render.

   Known blind spot: wrap parity observes the *total content height*, not
   the wrap points themselves. A divergence that moves one word to the
   next line without changing the line count (v3.9.1's sub-pixel width bug
   did exactly this) passes both invariants while every mark below the
   divergence displays shifted by one word. A textarea exposes no per-line
   layout to compare against, so this class cannot be detected at render
   time — it must be *prevented* by construction, and the browser suite
   checks wrap points explicitly against an exact-width reference mirror.

### The enforcement ladder

1. Every render verifies both invariants — and a render that throws is
   itself an integrity violation (the marks on screen no longer describe
   the buffer), handled exactly like a failed check. The invariants are
   always verified against the textarea's live value, never against a
   variable recording what the overlay believes it rendered.
2. First violation: automatic self-repair — re-mirror all wrap-affecting
   computed styles, re-render, re-verify (handles late-loading fonts, theme
   flips, zoom).
3. Still violated: **fail closed.** The overlay hides itself, warns on the
   console with diagnostics, and retries on the background poll until it
   verifies again. A missing highlight is an inconvenience; a misplaced one
   is misinformation. (Same philosophy as the extension's hard block.)

### Known divergence causes, each with its defense

| cause | defense |
| --- | --- |
| box-sizing mismatch (content-box textareas) | backdrop forced to border-box, sized from the textarea's client box (v3.0.1) |
| integer rounding of `clientWidth` vs the textarea's fractional layout width | client size measured at full precision from the client rect; `clientWidth` contributes only the integer part (v3.9.1) |
| vertical scrollbar shrinking wrap width | width taken from client box, not offset box |
| late-loading fonts / theme switch / zoom | styles re-mirrored on every forced refresh + on re-enable (v3.2.0); invariant check catches the rest. Remirror reads the textarea background with the transparent class off, so the backdrop does not copy 'transparent' and hollow out the spell area (v3.10.1) |
| textarea resized without a text change | refresh always re-measures geometry and re-renders when the box size changed; a text-only skip used to leave the highlight box at the old size (v3.10.1) |
| site CSS restyling textareas | `white-space`, `overflow-wrap`, `word-break`, `tab-size`, `direction` mirrored explicitly (v3.2.0) |
| programmatic `.value` writes with no event | 700 ms background poll re-renders on any value change |
| stale geometry after element resize | ResizeObserver re-syncs; `refresh(true)` re-measures everything |
| anything unforeseen | the two invariants + fail-closed hiding |

### Rules for future work (the guide)

- Never write a mark's position from anything but offsets computed against
  the exact string that was rendered.
- Never style the backdrop's text metrics independently of the textarea —
  every wrap-affecting property must be mirrored or pinned identical.
- Any new render path must end in the invariant check; there is exactly one
  place that writes `backdrop.innerHTML` (keep it that way).
- When adding mark types, marks must wrap text spans only — never insert or
  remove characters (content parity would break instantly and visibly).
- Prefer hiding to guessing: any state where correctness is unprovable
  renders as no overlay, not a best-effort overlay.

Hiding the in-progress word (the token containing the caret) is a product
rule, not a degraded display: the characters stay in the backdrop, the
integrity check still runs, and form guards still see the word. Only the
mark (and the matching panel row) is omitted until the caret leaves it.
Only a collapsed caret is typing: a selected word (a panel navigation, a
double-click) keeps its mark and row. Otherwise a row click would hide the
very word it navigated to and shift the rows under the pointer.

## Panel navigation (v3.12.1)

Hover only highlights; it never scrolls. Rows rebuild and slide under a
resting pointer (after typing, after acting on a row), and browsers then
fire `mouseenter` on whatever row arrived, so a hover is not a request to
move. A click (row background or **select**) is the only panel gesture
that scrolls: it focuses with `preventScroll`, selects the word, and
`scrollToOffset` centers it. With highlights off the hidden backdrop is
refilled with plain text for that one measurement. Keeping the caret's
row visible scrolls only the panel's own scroller, never the page.

## Control-tap fixer (v3.10.0; hardened v3.13.0; spelling-only boundary v3.14.0)

A Control key tap with no other key applies the nearest confident spelling
fix (local region rewrite, bigram-disambiguated context fix, or
`guessCorrection`) to the nearest misspelled word at or behind the caret
(one occurrence, undo-preserving). By explicit creator decision (2026-11-28),
Control-tap stays strictly spelling-only by default: spacing style,
double/single spaces, capitalization style, and proper-noun culture fixes
remain intentional button actions rather than Control-tap rewrites. Left and
right Control are the same gesture. Ctrl+Z is native undo of that edit; the
next tap then finds the previous misspelling. The shared
`McPhee.bindControlTap` helper is wired in `attach()` and in the add-on's
`contenteditable` path so it works with or without the panel. Chords, long
holds (>450 ms), pointer/wheel/clipboard/blur/input/selection/visibility
events, and uncertain IME `Process` events without a physical Control `code`
cancel the tap; keys pressed during a Control chord are purged on Control
release so swallowed shortcut `keyup` events never jam later taps.

## Phrase-level Viterbi decoder and space-boundary typos (v3.10.0; expanded v3.13.0; bigram Viterbi v3.14.0)

Both missing spaces (`ofthe` → `of the`, `thecat` → `the cat`, `alot` → `a lot`,
`inthemiddle` → `in the middle`, `thequick brownfox` → `the quick brown fox`)
and extra or shifted spaces (`i fi` → `if I`, `beauti ful` → `beautiful`,
`toget her` → `together`, `thec at` → `the cat`, `th ecat` → `the cat`,
`th ehouse` → `the house`, `goin gto` → `going to`, `abou t` → `about`,
`do nt` → `don't`) are detected. When `bigramUrl` is loaded
(`vendor/wordfreq/en-bigrams.txt`, 100,000 case-folded bigrams in half-bit
quantized conditional costs), `src/03b-viterbi.js` runs:

- **QWERTY key-proximity channel costs** (weighted substitution, doubled
  letter, transposition, and apostrophe costs) paired with **Stupid Backoff
  bigram scoring** (`lmCost`) for contextual single-word ranking (`going ot
  sleep` → `going to sleep`, `out ot town` → `out of town`, `lives ni London`
  → `lives in London`). Auto-application requires a clear bit margin
  (3.2 bits when both neighboring bigrams confirm, 4.5 bits on one-sided
  context) so standalone ambiguous typos (`catt`) stay manual.
- **Character-lattice Viterbi beam search** (`decodePhraseWindow`, beam width
  12, Viterbi state recombination on `(lastWord, charEdits)`) over contiguous
  misspelling clusters and long single run-on tokens (`>= 6` letters), jointly
  scoring missing spaces, extra spaces, 1-char space shifts, contraction
  apostrophes, and 1-char edits against neighboring context words.
  `COMMON_TYPOS` keeps precedence so `to teh` fixes to `to the`. Standalone
  "i" in rewrites is emitted as "I".

## Word-origin overlay and Anglo-Saxon equivalents (v3.14.0)

An optional etymology layer (`originsUrl` → `vendor/etymology/en-origins.txt`,
`src/09-origins.js`) compiled offline from English Wiktionary Wiktextract
(60,100 words across 13 origin codes) and Open English WordNet 2025 plus
curated bridges (1,017 living Germanic equivalents — modern everyday English
only, never revived obsolete words):

- **Off by default, never clobbers issues.** The `origin` checker is disabled
  in all three formality profiles until toggled on (`show overlay` or clicking
  a family filter chip in the panel's **origins** block). Origin marks are
  emitted only on clean prose tokens that no higher-priority rule (spelling,
  unknown, culture, echo, obscure, caps, capitalization) already occupies, and
  are excluded from the panel's header issue count and form guards.
- **Same fail-closed overlay invariants.** Origin marks wrap existing token
  character offsets only (`.mcphee-mark-origin mcphee-mark-origin-<group>`),
  never inserting or removing characters, so content parity, origin parity,
  and wrap parity hold identically.
- **Undo-preserving replacements.** Clicking an Anglo-Saxon alternative
  (`applyOriginReplacement`) rewrites every occurrence of that word through
  minimal-span `execCommand("insertText")` edits while preserving per-token
  capitalization; `keep` dismisses the word for the session.

## Caps style (v3.12.0; expanded v3.14.0)

The creator's directive is in the product decision log (2026-10-06). Caps
is a level beside spelling, usage, and repetition: it characterizes the
whole text's capitalization style, says whether that style is consistent,
and converts the text to any named style.

- **Styles are a catalog** (`CAPS_STYLES`): each names a sentence-start
  case and an optional sentence-gap string. `traditional` = capital starts
  and `" "`; `traditional2` (`traditional (2 sp)`) = capital starts and
  `"  "`; `lcstyle` = lowercase starts and no gap rule (`null` leaves gaps
  alone). Adding a style is one catalog entry; the report, conversion,
  panel lines, and tests iterate the catalog.
- **One observation pass feeds everything.** `capsObservations` finds
  sentence starts and sentence gaps once. The report, the change list for
  every style, and the departure marks are all derived from it, so the
  percentages, the preview, and the marks cannot disagree.
- **Sentence boundaries favor precision.** A wrong capital is an edit to
  the author's text; a missed boundary is a missed edit. So ellipses, a
  short abbreviation list, dotted tokens, and capital initials are not
  boundaries, and a new line is (lcstyle writing often has no end
  punctuation, so line starts are the only reliable boundary it has).
- **Neutral words are never changed by any style.** These are the pronoun I,
  acronyms and mixed-case words, and proper nouns: anything on the culture
  list, or a word whose lowercase form the dictionary rejects. They also
  count toward neither style's percentage.
- **Percent = conforming share of what the style has a rule for**, floored
  so 100% means zero changes. lcstyle has no gap rule, so its percent
  counts starts only.
- **Changes carry their expected text.** `applyCapsChanges` checks each
  change's `from` against the text and throws on mismatch or overlap. A
  stale list cannot edit the wrong characters.
- **Departure marks use the text's own majority**, not a named style:
  "consistent" is about the text agreeing with itself. A tie has no
  majority and marks nothing. 3+ space gaps belong to doublespace. A span
  another rule already flags (misspelling, strict-profile capitalization)
  keeps only that rule's mark.
- **Undo/redo in the panel is an explicit history of caps edits**, each
  entry `{ before, after }`. An entry applies only while the textarea
  still holds exactly the text it expects; once the author has typed,
  native Ctrl+Z is the undo (every caps edit also goes through the native
  undo-preserving edit path, one undo step each).
- **Review state survives its own edits.** The preview list's skipped
  changes are offsets shifted through each applied change; any other
  edit to the text resets the list.
- Converting to traditional does not add end punctuation (. vs ? vs ! is a
  guess, as `localFix` has always held).

## Versioning and distribution

- `McPhee.version` + `CHANGELOG.md` are the contract; bump the version on
  every behavior change.
- Authoring lives in focused modules under `src/` (`01-constants.js` through
  `09-origins.js`, including `03b-viterbi.js`); `npm run build` (`scripts/build.js`,
  zero external dependencies) concatenates them into the checked-in `mcphee.js`
  drop-in bundle, and `npm test` verifies that `mcphee.js` matches `src/`.
- Distribution stays copy-the-folder: a host copy can never break because
  master changed, and `scripts/sync-hosts.sh` copies the built drop-in assets
  verbatim into host directories (`--check` detects drift). "Catching up to
  master" = run `sync-hosts.sh` + read the changelog diff + adjust wiring if
  an API changed (avoided when possible; additions only).

## Non-goals

- Multi-language dictionaries (en_US only until a real need appears).
- Server-side rendering integration; McPhee is a client-side authoring aid.

Grammar checking was a non-goal here until 2026-08-16, when the creator
revoked that limitation (see the product decision log). No grammar engine
is integrated yet; candidates are under research.
