# McPhee changelog

## 4.0.0 — 2026-12-27

Unify all linguistic analysis into one pure-Rust core crate (`core/mcphee-core`) compiled to WebAssembly (`mcphee_core.wasm`) for browsers and native JNI for Android, eliminating the duplicated JavaScript engine and `typo.min.js`.

- **Canonical Rust engine (`Cargo.toml`, `core/`, `core/tests/parity_and_style.rs`):** Moved Hunspell `.aff`/`.dic` parsing (encoding-aware `SET`, cross-product PFX/SFX, REP, 27-bit mask banded OSA<=2 index), frequency & bigram Viterbi decoding, contextual and region fixes, repetition & phrase echo detection, capitalization style analysis, Anglo-Saxon word origins, lazy etymology thesaurus + inflection, personal-style conformance validation/matching, UTF-8↔UTF-16 span mapping, and optional `harper-core` grammar integration into `mcphee-core`.
- **Zero-dependency WASM bridge and thin DOM shell (`wasm/`, `mcphee_core.wasm`, `src/03-wasm-bridge.js`, `src/09-chooser-ui.js`, `scripts/build-wasm.sh`, `scripts/build-all.sh`):** Replaced the seven JavaScript linguistic modules (`03-checker.js`, `03b-viterbi.js`, `03c-personal-style.js`, `04-repetition.js`, `05-caps.js`, `09-origins.js`, `09b-thesaurus.js`) and retired `vendor/typo/typo.min.js`. `mcphee.js` is now a thin DOM/storage/sync/overlay/panel/chooser shell calling `mcphee_core.wasm` synchronously after `McPhee.create()`.
- **Firefox add-on 0.6.0 and host sync (`personalize-spelling-mcphee/`, `scripts/sync-hosts.sh`, `demo.html`):** Updated the MV3 extension manifest (`wasm-unsafe-eval`, `mcphee_core.wasm` web-accessible resource), removed `typo.min.js` from extension injection and host sync, and verified all 13 Node suites and the Chromium/Firefox Playwright browser suite against the WASM core.

## 3.18.0 — 2026-12-22

Add canonical personal-style schema, punctuated personal-form protection, profile-scoped preferred-form rules, and document consistency checks with shared cross-platform conformance fixtures.

- **Personal style spec and fixtures (`spec/personal-style.schema.json`, `spec/style-conformance-tests.json`, `scripts/sync-hosts.sh`):** Defined a versioned schema separating custom words, personal typos, shorthands, profile-scoped preferred forms (`suggest` vs `enforce`), and document consistency checks (`warn_mixed` vs `require_preferred`), together with executable cross-platform conformance fixtures synced via `--data-only`.
- **Boundary-aware punctuated form matching and style diagnostics (`src/03c-personal-style.js`, `src/03-checker.js`, `scripts/build.js`):** Added `PersonalStyle` validation (rejecting cycles, conflicting targets per profile, duplicate shorthand triggers, and blind enforcement of context-dependent rules), longest-first boundary-aware matching for punctuated abbreviations (`to'`, `w/`, `w/o`, curly apostrophe equivalence, single-quote and URL/code guards), double-quoted speech guards on style rewrites, and `style_preference` / `style_consistency` diagnostics in `analyze()` and `localFix()`.
- **Node conformance suite (`test/node/style.js`, `test/node/run-all.js`):** Added automated execution of `spec/style-conformance-tests.json` under `npm test`.

## 3.17.0 — 2026-12-20

Unify curated vocabulary, common person names, and a clean build-time lexicon directly in upstream McPhee so every platform consumes one source of truth with zero ship-and-discard filtering.

- **Unified canonical vocabulary (`spec/vocabulary.json`, `spec/rules.json`, `scripts/build.js`, `src/01-constants.js`, `src/03-checker.js`):** Replaced `rules.json`'s `modernSupplement` with a single structured `spec/vocabulary.json` covering ranked modern words, short function words, unambiguous two-letter acronyms, brands, places, computing terms, conversational chat terms, everyday words, crawl exclusions, editorial abbreviations, and extra web typos. Lowercase entries accept lowercase directly, while cased entries (such as `Cupertino`, `GitHub`, and `ADB`) accept their canonical spelling and continue to trigger `culture` hints when typed lowercase in standard mode.
- **Upstream common person names (`vendor/names/common-names-en.txt`, `src/01-constants.js`, `src/03-checker.js`, `src/08-dock-guard.js`, `personalize-spelling-mcphee/`):** Moved the curated 9,218-entry US first- and last-name list into upstream `vendor/names/common-names-en.txt`, synced via `scripts/sync-hosts.sh` and loaded through `namesUrl` across Web, the Firefox add-on, and native clients.
- **Build-time clean frequency lexicon and remapped bigrams (`scripts/build-lexicon.py`, `vendor/wordfreq/en-30k.txt`, `vendor/wordfreq/en-bigrams.txt`, `package.json`):** Cleaned 5,473 crawl junk, markup, typo, single-letter, foreign-fragment, and non-US rows out of `en-30k.txt` at build time (`24,680` verified words, zero runtime discards), rewrote apostrophe-stripped contractions (`dont`, `im`, `cant`, `wont`) to their canonical apostrophe spellings (`don't`, `i'm`, `can't`, `won't`), remapped `en-bigrams.txt` (`98,760` bigrams, `98.8%` retained) to the clean word indices, and wired `python3 scripts/build-lexicon.py --check` into `npm test`.
- **Cross-platform parity fixtures (`spec/parity-fixtures.json`, `test/node/parity.js`):** Added shared parity checks for unified vocabulary acceptance, cased culture hints (`cupertino` → `Cupertino`, `adb` → `ADB`), and common person names across platforms.

## Extension 0.5.2 — 2026-12-19

Add a per-site enable/disable toggle in the Firefox add-on popup and fix contenteditable detach hygiene, stale upgrade UI cleanup, target status visibility, and MV3 host-permission requests.

- **Per-site toggle (`personalize-spelling-mcphee/popup.html`, `personalize-spelling-mcphee/popup.js`, `personalize-spelling-mcphee/content.js`):** Added an `Enabled on <host>` switch backed by `mcphee_spelling_disabled_origins` alongside the global `Enabled on all sites` switch (`mcphee_spelling_enabled`). Toggling a site off detaches mounts, pauses submit guards, and disconnects the DOM watcher live across open tabs on that origin without deleting allowed forms or guards; toggling back on reattaches immediately without a page reload.
- **Contenteditable `spellcheck` restoration and orphan UI cleanup (`personalize-spelling-mcphee/editable.js`, `personalize-spelling-mcphee/content.js`):** Saved the element's original `spellcheck` attribute in `adapt()` and restored it in `unadapt()` so pausing or removing a form re-enables the browser's native spellcheck. Removed orphaned `.mcphee-ext-toggle`, `.mcphee-ext-dock`, `.mcphee-ce-layer`, `.mcphee-teach-banner`, and `.mcphee-guard-toast` direct children on `documentElement` at content-script startup so add-on upgrades do not leave stale UI behind on already-open tabs.
- **Popup selector visibility, live match status, and MV3 permission gesture (`personalize-spelling-mcphee/popup.html`, `personalize-spelling-mcphee/popup.js`, `personalize-spelling-mcphee/content.js`):** Displayed each saved target's CSS selector together with a live `active` / `paused` / `duplicate` / `not on page` badge (plus the saved page title) so stale or broken selectors stand out immediately, and replaced the silent async `permissions.request()` call on popup open with an explicit `Grant automatic site access` button shown only when `<all_urls>` is missing.

## Extension 0.5.1 — 2026-12-19

Prevent the Firefox add-on from mounting on non-editable page containers or loading dictionaries before an allowed form appears on SPA sites such as `x.com`.

- **Editable-root target filtering and deduplication (`personalize-spelling-mcphee/editable.js`, `personalize-spelling-mcphee/content.js`):** Added `McPheeEditable.isEditableRoot()` and filtered `queryBestField()`, `resolveGuardedField()`, and `Ctrl/Cmd+Enter` submit-guard lookup through it so drifted or generic structural selectors (such as `div:nth-of-type(1) > ...`) never attach to non-editable React layout wrappers or inner `contenteditable` child blocks. Deduplicated mounted DOM elements across overlapping target rules so one composer never mounts duplicate overlays or drawers.
- **Resilient semantic and anchored selector generation (`personalize-spelling-mcphee/content.js`):** Kept semantic selectors (`data-testid`, `name`, `aria-label`, `placeholder`) when multiple identical widgets exist simultaneously on a page (such as a timeline composer and reply modal) instead of falling through to unanchored `div:nth-of-type(1)` chains, and qualified structural fallback paths with an anchor (`#id`, `[data-testid]`, or `body`) plus an explicit `[contenteditable]` / `[role="textbox"]` leaf discriminator.
- **Deferred SPA startup and scroll/DOM observer hygiene (`personalize-spelling-mcphee/content.js`, `personalize-spelling-mcphee/editable.js`):** Delayed dictionary loading until a matching editable root or guarded submit button is present in the DOM, excluded McPhee's own UI and edits inside already-mounted fields from `watchDom()`'s `MutationObserver` (disconnecting it when disabled or when no targets exist), throttled `positionAll()` with `requestAnimationFrame` and passive scroll listeners, deferred duplicate initial range-overlay redraws until `attachPanel()` applies rules, skipped offscreen/empty scroll repaints without triggering false integrity failures, and skipped background-tab polling.

## Extension 0.5.0 — 2026-12-18

Bundle McPhee 3.16.0 (`en-origins.txt`, lazy-loaded `en-thesaurus.txt`, and `README_origins.txt`), bind the `Ctrl+Space` etymology word chooser on allowed textarea and `contenteditable` fields, and add optional popup configuration (`AI`) for user-triggered contextual synonym lookups.

## 3.16.0 — 2026-12-18

Upgrade the offline etymology compiler and add an on-demand, inflection-preserving, origin-grouped word chooser (`Ctrl+Space` on Web and Origins tab / single-word chip on Android) with an optional user-triggered contextual AI synonym hook.

- **Etymology compiler fixes and OEWN 2026 upgrade (`scripts/build-etymology.py`, `vendor/etymology/en-origins.txt`, `vendor/etymology/README_origins.txt`):** Fixed `gmw-*` Scots classification (Middle Scots now maps to `gm` instead of `oe`, with transparent intermediary pass-through so `narrative` resolves to `fr`/deep `la`), added `es`/`it`/`pt` language code mappings so `zero` resolves to `ar`, filtered Latin calques of Greek (`subject`, `object`, `conscience` stay `fr`/deep `la`), cleaned nested Wiktionary template artifacts, removed slang/obsolete `[anglo]` suggestions while merging Wiktionary synonyms (60,252 words and 2,009 living Germanic equivalents), and updated CC BY-SA 4.0 / CC BY 4.0 attribution.
- **Lazy offline etymology thesaurus (`vendor/etymology/en-thesaurus.txt`, `src/09b-thesaurus.js`, `spec/parity-fixtures.json`):** Compiled 27,919 ancestry chains (`[roots]`), exact verb/noun/adjective inflection tables (`[infl]`), and 34,071 sense-grouped Open English WordNet 2026 + Wiktionary synonym sets (`[senses]`) into a lazy-loaded asset synced via `scripts/sync-hosts.sh` and `personalize-spelling-mcphee/build.sh`. Added `loadThesaurus()`, `wordAncestry()`, `lookupSynonyms()`, `lookupContextualSynonyms()`, and shared cross-platform parity fixtures (`test/node/thesaurus.js`, `test/node/parity.js`).
- **On-demand word chooser and opt-in AI context (`src/06-overlay.js`, `src/09b-thesaurus.js`, `mcphee.css`, `personalize-spelling-mcphee/`):** Bound `Ctrl+Space` on textareas and `contenteditable` fields to open a floating chooser showing word ancestry, sense-grouped Germanic / Latin-French / Greek / Other synonyms inflected and cased to match the target word (with auxiliary past-participle and determiner noun cues), single-occurrence undoable replacement, and an optional `"Context (AI)"` button backed by a user-configured endpoint in the extension popup whose output is re-classified against Wiktionary origins.

## 3.15.0 — 2026-12-18

Extract all shared rules, lexical tables, profiles, caps styles, morphological stemmer rules, Viterbi/contextual scoring parameters, non-prose exclusions, and the trimmed modern dictionary supplement into one canonical `spec/rules.json` embedded by `scripts/build.js` and shared with native engines via `--data-only` sync and cross-platform parity fixtures (`spec/parity-fixtures.json`).

- **Canonical base dictionary and shared spec (`spec/rules.json`, `spec/parity-fixtures.json`, `scripts/build.js`, `scripts/sync-hosts.sh`):** Established `en_US_2026` plus a trimmed shared supplement (16 genuinely missing lowercase words and 14 properly cased tech/brand terms) as the canonical base dictionary across platforms; added `--data-only` to `scripts/sync-hosts.sh` so native non-JS consumers sync linguistic data and spec files without copying web runtime files; added `test/node/parity.js` covering all shared fixtures.
- **Internal honesty and personal knowledge separation (`src/03-checker.js`, `src/04-repetition.js`, `src/06-overlay.js`, `src/07-panel.js`, `src/09-origins.js`):** Separated word-origin visualization marks (`originMarks()`) from error `issues[]` so `analyze()` never emits synthetic non-error origin items; made `rankOf()` return truthful corpus/morphological frequency ranks without synthetic rank `1` for `notRareWords` (`isNotRare()` checked explicitly); added honest fix provenance (`source`) and causal telemetry fields (`operation_id`, `modality`); added `personalTypos`, `repeatExemptWords`, and explicit privacy-flagged `snippets` (never emitted to telemetry or page DOM); added a clean `storage` adapter option and fixed `syncRemote()` so remote deletions are never resurrected after initial seed and mid-flight queued mutations are preserved; fixed `personalize-spelling-mcphee/content.js` and `editable.js` to use the storage adapter with echo suppression and preserve `originGroups`.
- **Architecture principles (`docs/ARCHITECTURE-PRINCIPLES.md`, `AGENTS.md`, `docs/product-decisions.md`):** Recorded the four-layer separation of concerns, internal honesty rule, mandatory workaround call-out rule, and ban on fake blurred or pulsing loading placeholders.

## Extension 0.4.4 — 2026-12-11

Add Firefox for Android compatibility (`gecko_android` `strict_min_version: "142.0"`), viewport-bounded mobile popup/banner/toast widths, and an unlisted AMO signing helper (`personalize-spelling-mcphee/sign-unlisted.sh`).

## 3.14.3 — 2026-12-10

Fix missing contraction auto-fixes and apostrophe frequency ranking so everyday apostrophe-dropped forms such as `im`, `Im`, `ive`, `thats`, `youre`, and `havent` classify cleanly and rank ahead of generic short words.

- **Contraction typo map and frequency priors (`src/01-constants.js`):** Expanded `COMMON_TYPOS` with unambiguous apostrophe-dropped contractions (`im` → `I'm`, `ive` → `I've`, `thats` → `that's`, `youre` → `you're`, `theyre`, `theres`, `whats`, `whos`, `heres`, `hes`, `shes`, `havent`, `hasnt`, `hadnt`, `arent`, `werent`, `weve`, `youve`, `theyve`, `youll`, `theyll`, `youd`, `theyd`, `itll`, `thatll`, and `-ve` / `-n't` / `o'clock` / `ma'am` forms) while keeping real dictionary words (`cant`, `wont`, `its`, `ill`, `id`, `were`, `well`, `lets`, `wheres`) ambiguous. Added `CONTRACTION_FREQ_RANK` so apostrophe tokens receive realistic English frequency priors instead of web-typo stripped ranks.
- **Capitalized `I'` contraction recovery and style casing (`src/01-constants.js`, `src/03-checker.js`, `src/03b-viterbi.js`):** Added `pronounIForm()` and extended `polishPronounI()` so `_tokenOk()`, `_editDistance1Words()`, `_suggest()`, `_pickCorrection()`, `_contextualRank()`, and Viterbi chunk decoding recognize and preserve `"I'm"`, `"I've"`, `"I'll"`, and `"I'd"` even though `en_US.dic` stores them only with capital `I`, and lowered missing-apostrophe channel cost in `channelCost()` to `2.6` bits.

## 3.14.2 — 2026-12-09

Eliminate page-load main-thread stalls when rendering suggestion lists and initializing panels.

- **Length-bucketed bitmask edit-distance-2 lookup (`src/03-checker.js`):** Replaced brute-force `typo-js` `suggest()` sweeps with a lazily built lowercase bitmask and banded optimal-string-alignment index over `dictionaryTable` plus Hunspell `REP` checks. Panel rendering no longer blocks on 100+ ms per-word suggestion searches, while mock dictionaries with only `check()` and `suggest()` continue to work unchanged.
- **Closed drawer and disabled overlay startup savings (`src/06-overlay.js`, `src/07-panel.js`, `src/08-dock-guard.js`):** Treated an unopened `.mcphee-drawer` container as hidden so panel rendering stays idle until the drawer opens, respected initial `enabled: false` on `attach()`, deduplicated redundant `attach()` and `setRules()` startup redraws, skipped no-op remote sync redraws when `changed` is `false`, and yielded between dictionary parses inside `McPhee.create()`.

## 3.14.1 — 2026-12-08

Eliminate synchronous typing lag on mobile and long-word prompts while keeping
identical highlight and Viterbi correction quality.

- **Highlight-only analysis skips unused fix generation (`src/06-overlay.js`, `src/03-checker.js`, `src/07-panel.js`, `src/08-dock-guard.js`, `personalize-spelling-mcphee/`):**
  Added `includeFixes: false` for `renderHtml()`, overlay redraws, submit
  guards, and position-lookup click handlers so keystroke-time highlighting does
  not run `attachRegionFixes()` or `attachViterbiFixes()`.
- **Skip in-progress typing word in fix passes (`src/03-checker.js`, `src/03b-viterbi.js`):**
  Passed the active `typingSpan` into `attachRegionFixes()` and
  `attachViterbiFixes()` so half-typed words at the caret are never decoded.
- **Fast edit-distance-1 candidate lookup for Viterbi (`src/03-checker.js`, `src/03b-viterbi.js`):**
  Extracted bounded cached `_editDistance1Words()` and used it directly in
  `decodePhraseWindow()` and `_contextualRank()` instead of invoking
  `typo-js` edit-distance-2 `d.suggest()`, and short-circuited long single
  tokens when no 0-char-edit multi-word split exists.
- **Idle hidden panels (`src/07-panel.js`, `src/08-dock-guard.js`):**
  Skipped background panel re-renders and timers while the panel container has
  no layout box, and refreshed explicitly when opening the dock/drawer.

## 3.14.0 — 2026-11-28

Client-side bigram Viterbi phrase decoder, toggleable word-origin overlay with
living Germanic ("Anglo-Saxon") equivalents, panel category filtering,
morphological stem frequency backoff, and `traditional (2 sp)` caps style.

- **Bigram Viterbi phrase decoder (`src/03b-viterbi.js` + `vendor/wordfreq/en-bigrams.txt`):**
  Added a compact 535 KB bigram language model (100,000 case-folded bigrams
  quantized in half-bit steps, compiled reproducibly by `scripts/build-bigrams.py`
  from Norvig's Google Web Trillion Word Corpus `count_2w.txt`) paired with
  QWERTY key-proximity edit channel costs and a character-lattice Viterbi beam
  decoder (`decodePhraseWindow`, `lmCost`, `attachViterbiFixes`). Jointly
  resolves multi-word missing-space runs (`thequick brownfox` → `the quick
  brown fox`, `inthemiddle` → `in the middle`), shifted/extra spaces (`th
  ehouse` → `the house`, `goin gto` → `going to`, `beauti ful` → `beautiful`),
  split contractions (`do nt` → `don't`), and bigram-disambiguated single
  misspellings (`going ot sleep` → `going to sleep`, `out ot town` → `out of
  town`, `lives ni London` → `lives in London`). Control-tap remains strictly
  spelling-only by default (creator decision 2026-11-28). Failed `bigramUrl`
  loads reject loudly.
- **Word-origin view and living Germanic equivalents (`src/09-origins.js` + `vendor/etymology/en-origins.txt`):**
  Added a 558 KB etymology dataset covering 60,100 English words across 13
  origin codes (97.6% top-2k, 93.7% top-10k, 84.8% top-30k coverage; compiled
  reproducibly by `scripts/build-etymology.py` from English Wiktionary
  Wiktextract) plus 1,017 living Germanic equivalents (compiled from Open
  English WordNet 2025 filtered to modern lowercase Germanic synonyms plus
  curated bridges such as `liberty` → `freedom`, `commence` → `begin`,
  `interrogate` → `ask`, `royal` → `kingly`). Added `wordOrigin`,
  `angloSuggestions`, `ignoreOriginSuggestion`, `originReport`, and
  `applyOriginReplacement`, optional `origin` checker (off by default,
  non-clobbering over spelling/style marks), `McPhee.originFamilies` /
  `McPhee.originGroups`, and the panel's collapsible **origins** block
  (`% Germanic` readout, `show overlay` toggle, clickable family filter chips,
  and undo-preserving Anglo-Saxon replacement rows with `keep` dismissal).
  Failed `originsUrl` loads reject loudly.
- **Filtering quality and caps style switching:**
  - Added a compact panel issue-category filter bar (`all`, `spelling`,
    `names`, `repetition`, `caps`, `spaces`) whenever two or more categories
    are active.
  - Added morphological stem frequency backoff in `rankOf()` so everyday
    inflections of common words (`softened`, `brightly`) inherit stem
    frequency instead of falsely triggering `obscureRepeat`.
  - Added `traditional2` (`traditional (2 sp)`) to `CAPS_STYLES` so texts can
    be characterized and converted globally (with preview and undo/redo)
    between one-space traditional, two-space traditional, and `lcstyle`.
- **Firefox add-on (`personalize-spelling-mcphee/` v0.4.0):** Bundled
  `en-bigrams.txt` and `en-origins.txt` in `build.sh` and `manifest.json`,
  wired `bigramUrl` and `originsUrl` in `content.js`, and added `origin` mark
  colors to `editable.js` and `page.css`. Updated `scripts/sync-hosts.sh` to
  copy both new datasets into host directories.

## 3.13.0 — 2026-11-28

Modular source layout, reconciled canonical fixes, space-error suggestions,
hardened Control-tap, jumpless panel updates, dictionary sync, and one unified
Firefox add-on.

- **Modular authoring (`src/` + `scripts/build.js`):** Split `mcphee.js` into
  eight source modules (`src/01-constants.js` through `src/08-dock-guard.js`)
  concatenated into the checked-in `mcphee.js` drop-in bundle via
  `npm run build`. `npm test` checks that `mcphee.js` matches `src/`. Added
  `scripts/sync-hosts.sh` to copy built assets verbatim to host folders.
- **Reconciled editing and classification improvements:** Unicode-aware word
  matching with NFC normalization, title-case and curly-apostrophe
  preservation on replacements, minimal-span native-undo edits (`applyEdits`,
  `caretAfterRewrite`, `applyWordReplacement`) with no silent `setRangeText`
  fallback, Markdown trailing-space protection, merged multi-dictionary
  suggestion caching, and stricter formal sentence-capitalization handling
  (quotes, paragraphs, pronoun `I`, abbreviations).
- **Space-error suggestions and complete edit-distance-1 discovery:** Added
  missing-space 2- and 3-word splits (`ofthe` → `of the`, `thecat` → `the cat`,
  `alot` → `a lot`), forward/backward/both-misspelled extra- and shifted-space
  region fixes (`beauti ful` → `beautiful`, `toget her` → `together`,
  `thec at` → `the cat`, `th ecat` → `the cat`, `abou t` → `about`), complete
  edit-distance-1 generation (fixing words `typo-js` ranked badly or dropped,
  filtering 1-letter non-words), and a 3-letter floor on the Capitalized-form
  proper-noun probe so 2-letter typos like `th` stay misspelled rather than
  matching chemical symbols. Manual region fixes no longer get overridden by
  unrelated single-word guesses, and `COMMON_TYPOS` beats speculative region
  rewrites (`to teh` → `to the`).
- **Hardened Control-tap (`McPhee.bindControlTap`):** Added a 450 ms hold
  ceiling, cancellation on chords/modifiers/pointer/wheel/clipboard/blur/input/
  selection/visibility events, strict physical-Control checks for IME
  `Process` events, and chord-key tracking so swallowed shortcut `keyup`
  events cannot jam subsequent taps.
- **UI stability and wiring fixes:** Switching formality in the panel now
  updates the overlay controller's profile immediately; `.mcphee-formality-selected`
  uses an inset box-shadow instead of a wider border (0 px layout shift); the
  undo chip is sticky so rows stop bouncing; panel actions preserve panel and
  textarea/window scroll positions; `attach()` mirrors sub-pixel textarea
  position and `verifyIntegrity()` checks `originParity()` to catch CSS margin
  drift; `localFix()` respects `ignoredWords`; `sectionRank()` skips disabled
  checkers; `attachPanel()` preserves `config.checkers` and stops mutating
  shared `Checker` thresholds; `dock()` forwards storage keys; `capitalization`
  panel fixes target the clicked occurrence; `guardForm()` and `attachPanel()`
  clean up listeners and timers on `detach()`; failed `freqUrl` loads fail
  loudly instead of silently degrading; bounded caps slicing and binary-search
  phrase overlap cut 8,001-word `analyze()` time roughly in thirds.
- **Dictionary sync (`options.remote` + `syncRemote()`):** Syncs personal
  words, ignored words, and not-rare words against a JSON endpoint using
  commutative set union and an offline localStorage queue.
- **Unified Firefox add-on (`personalize-spelling-mcphee/` v0.3.0):** Merged
  McPhee Guard into `personalized-spelling` as an optional per-allowed-form
  hard submit guard (`block submit` / `remove guard`) sharing one
  `storage.local` dictionary (`mcphee_dict`, `mcphee_ignored`,
  `mcphee_notrare`) plus an optional dictionary-hub sync URL, full caps
  highlighting on `contenteditable`, fixed domain-exclusion false positives
  (`hello.teh`), non-overlapping inline dock placement, and retired
  `extension/`.

## 3.12.2 — 2026-11-02

The integrity check no longer moves the page.

- The check measures the textarea's content height by collapsing it for
  one layout pass. The collapse also shortened the page. When the view
  reached past the textarea's bottom edge, the page clamped its scroll
  position to the shorter content and stayed there. In Firefox every check
  then scrolled the page up by that distance, so clicking into the lower
  part of a tall textarea moved the text away from the click. The host now
  keeps its height during the measurement.
- A textarea that a flex host grows (`flex: 1`) no longer fails the check.
  `height: 0` alone does not collapse it, so the measurement also sets
  `flex: none`.
- An empty textarea whose placeholder is taller than one line no longer
  fails the check. Its scrollHeight measured the placeholder, which the
  backdrop does not render, so the overlay hid itself and re-rendered on
  every background poll. An empty value has no marks to misplace, and it
  now passes.
- The browser suite runs these checks in Chromium and Firefox.

## 3.12.1 — 2026-10-20

Panel navigation stays where you click.

- Hovering a panel row only highlights its marks; it never scrolls the
  text. Rows rebuild and slide under a resting pointer (after typing, after
  acting on a row), so a hover is not a request to move. Caps change rows no
  longer scroll on hover either.
- Clicking a row (or **select**) selects the word and centers it in the
  text box. Focusing no longer scrolls the page, or in Firefox the text, on
  its own.
- A selected word is not the word being typed: it keeps its mark and its
  panel row. Before, the selection hid both, the rows shifted under the
  pointer, and the next row's hover scrolled the text elsewhere.
- `scrollToOffset` and click navigation work with highlights off.
- Keeping the caret's row in view scrolls only the panel, never the page.
- Rows whose occurrences are all off screen are no longer dimmed (reduced
  contrast turned their text gray); their word is set in normal weight
  instead, so bold rows match the text in view.
- The drawer opens and closes without a slide transition (no transitions
  anywhere, 2026-08-03).

## 3.12.0 — 2026-10-06

Caps: a new level that characterizes the whole text's capitalization style,
tells whether it is consistent, and converts it to any named style, either
all at once or one approved change at a time.

- Two styles, `McPhee.capsStyles`: **traditional** (sentences start with a
  capital; one space after a sentence end) and **lcstyle** (sentences start
  lowercase; no spacing rule, no end punctuation required).
- `capsReport(text)` counts capital vs lowercase sentence starts and one /
  two / three+ space sentence gaps, says whether either is mixed, and gives
  each style a match percent and change count.
- `capsChanges(text, style)` lists every edit; `applyCapsChanges(text,
  changes)` applies any subset and throws if a change does not match the
  text; `convertCaps(text, style)` applies them all.
- New `caps` checker (on in every profile): marks the sentence starts and
  one/two-space gaps that depart from the text's own majority, in khaki.
  It never adds a second mark on a span another rule already flags.
- Panel: a caps block with the verdict, the counts, and one line per style
  (match percent, change count, preview, apply all). Preview opens the
  diff list with apply / skip per change and apply all remaining. Undo /
  redo step through caps edits while the text is unchanged since; Ctrl+Z
  still works natively. Caps departure rows fix one spot to the majority
  form.
- Sentence starts: the first word of each line (after list/quote markers
  and opening quotes) and the first word after `.` `!` `?` plus spaces.
  Ellipses, listed abbreviations, dotted tokens, and capital initials are
  not sentence ends. I, acronyms, mixed-case words, and proper nouns are
  neutral and never changed. Code-indented lines and exclusion zones are
  skipped.

## 3.11.2 — 2026-09-22

- Preserve host typography targeting the integration class when refreshing
  overlay styles, so late font changes keep highlights aligned.
- Verified by the fractional-width and late-font browser checks.

## 3.11.1 — 2026-08-18

A Control tap still applies when IBus (or another IME) injects a Process
keydown while Control is held.

- The tap detector treats left and right Control the same (`key` or
  `code`). IME `Process` / `Unidentified` / composing keydowns are not a
  chord, so they no longer cancel the tap. Focus is accepted if it is
  inside the field, not only when the field node is `activeElement`.

## 3.11.0 — 2026-08-16

Each checker is its own optionset, and the 2026 dictionary is a second
spellchecker.

- Config lists every checker with its own on/off, order, and params. Formality
  profiles are presets over those optionsets. Stored overrides are
  `ruleOverrides.checkers[id] = { enabled, order, params }`; the older
  `rules` / `params` keys still apply.
- Two Hunspell files can be loaded (`affUrl`/`dicUrl` and optional
  `affUrl2026`/`dicUrl2026`). A word is a misspelling only if every enabled
  spellchecker rejects it. When the 2026 file is present it is the default
  spelling dictionary; the original file stays available in config.
- `McPhee.checkers` is the catalog. Panel section order follows checker
  order.
- Per-call checker params (`analyze(text, { checkers: { echo: { params:
  … } } })`) apply to that run only; instance defaults are untouched.

## 3.10.1 — 2026-08-13

The overlay keeps the textarea's real background and follows resizes.

- Remirroring wrap styles no longer copies the textarea's *transparent*
  background onto the backdrop (that class is what lets marks show
  through). The spell area was going hollow after any forced refresh.
- A size change without a text change now re-renders. Resize used to
  skip the render path, so the highlight box stayed at the old size.

## 3.10.0 — 2026-08-13

The word currently being typed is not shown as misspelled; a Control tap
applies a naive guess to the nearest misspelling behind the caret; first
suggestion buttons share a vertical line; local space-slips such as
"i fi" become "if I".

- While the caret is inside a word (or at either edge of it), that word is
  not marked misspelled, unknown, culture, or capitalization — overlay and
  panel. Form guards still see it. The mark returns once the caret leaves
  the word.
- Tapping Control with no other key replaces the nearest misspelling at or
  behind the caret with the best guess (confident pick, else the top
  Hunspell suggestion). One occurrence, undo-preserving, so Ctrl+Z reverts
  it; the next Control tap walks to the previous misspelling. Other Control
  chords are unchanged.
- The first suggestion (or cased-fix) button of every spelling row in the
  panel aligns on one vertical line.
- A misspelling immediately after a real word, separated by one space, is
  also tried as a local slip: the pair is rewritten if there is exactly one
  dictionary-word reading one edit away (join, or a different place to put
  the space). "i fi" becomes "if I" — "fi" is not a word, and guessing
  "fi"→"if" would leave "i if". Standalone "i" in that rewrite is the
  pronoun and is capitalized.

## 3.9.1 — 2026-08-11

Three overlay-correctness fixes, found while diagnosing visibly misplaced
highlights that appeared during typing (observed in Firefox in a host app).

- The backdrop was sized from `clientWidth`, which is integer-rounded,
  while the textarea wraps its text against its true fractional width. The
  up-to-half-pixel difference could wrap a line one word differently than
  the textarea; when the flipped wrap point kept the total line count
  unchanged, wrap parity could not detect it, and every mark below the
  divergence displayed shifted by one word. The backdrop is now sized at
  full precision: the fractional part of the client width is recovered
  from the client rect and combined with `clientWidth`'s integer part
  (including the exact half-pixel tie, where browsers round up).
- The wrap-parity invariant compared raw scrollHeights, which clamp to the
  element's own box — so while the text fit inside the visible textarea
  (the most common state), the check was vacuous and would have accepted
  any wrap divergence, even a wrong font after a late style change. Both
  content heights are now measured for real (momentary `height: 0`, one
  layout pass, no paint), so wrap parity holds meaning at every text
  length.
- A state audit (prompted by the creator asking whether the recorded state
  of play could drift from the buffer's real contents) found that
  `lastRendered` was assigned before the render: an analyzer exception
  mid-keystroke would leave stale marks visible AND believed-current, so
  even the background poll never repaired them. A render that does not
  complete is now an integrity failure like any other — the overlay hides
  and the poll retries until a full render verifies. The integrity check
  also now compares the display against the textarea's live value, never
  against the variable recording what we think we rendered.
- The browser suite gains a wrap-point matrix at fractional widths in a
  proportional font, plus an aimed case that plants a word boundary inside
  the clientWidth rounding gap by measurement (with a canary asserting the
  old sizing diverges there, so the case cannot silently go dull). Wrap
  points are compared against an exact-width reference mirror, since the
  integrity self-check is blind to same-line-count divergence by
  construction.

Echo detection now covers complete repeated phrases, not only individual
content words.

- Any exact sequence of two or more dictionary-known words repeated within
  `echoWindowWords` is found automatically; there is no curated phrase list.
  Function-word phrases such as "at all" therefore participate even though
  their individual words remain exempt from single-word echo.
- Matching is case/apostrophe-insensitive and bounded by punctuation,
  exclusion zones, misspellings, and other active issues. Competing nested
  matches collapse to the phrase that explains the most repeated text, so a
  repeated four-word phrase produces one row rather than overlapping bigram,
  trigram, and four-word rows.
- Every full occurrence receives the existing lavender echo mark and one
  grouped panel row; hover highlights all phrase spans together. Dismissal is
  session-scoped to the exact phrase and also suppresses the weaker
  component-word echoes it replaced.

## 3.8.2 — 2026-08-03

- Fixes invisible highlights introduced in 3.7.0: the geometry reset on
  `.mcphee-backdrop mark` included `background: transparent`, and that
  selector (class + element) outweighs the single-class category rules —
  every mark rendered colorless while classes, geometry, and integrity all
  passed. The reset no longer touches background. The browser suite now
  asserts actual paint: every mark's computed background is non-transparent
  and the hover highlight computes to the exact amber.

## 3.8.1 — 2026-08-03

- Contractions (won't, don't, they're, could've, ...) join the stopword
  set as their own closed class, so they can never be flagged as rare or
  echoed regardless of frequency-list gaps. This is the structural fix for
  the list's missing-apostrophes problem; the not-rare list remains for
  everything else, and the apostrophe-stripped rank fallback stays.

## 3.8.0 — 2026-08-03

Hover highlighting is now a solid color change, and frequency-list gaps get
a permanent correction.

- Hovering a panel row solidly recolors every occurrence of the issue —
  full-word background swap, amber, applied the instant the pointer enters
  and removed the instant it leaves. No pulsing, no animation, no
  transitions, anywhere. Repeat rows (echo, obscure) recolor both/all uses
  at once, so the two occurrences under discussion are always visible
  together. Controller API: `hoverStart(starts)` / `hoverStop()` replace
  `pulseStart` / `pulseStop`.
- "not rare": obscure-repeat rows carry a persistent button that marks the
  word as not actually rare — the correction for gaps in the vendored
  frequency list (its web corpus lost apostrophes, so contractions like
  "won't" are unranked and counted as obscure). Marked words rank as
  maximally common: never obscure, exempt from echo, in every text, stored
  per browser. Checker API: `markNotRare`, `unmarkNotRare`,
  `listNotRareWords`.
- Rank lookups for contractions fall back to the apostrophe-stripped form
  (won't → wont) before counting a word as unranked.

## 3.7.0 — 2026-08-03

Fixes the disappearing highlights, separates the repetition sections, and
rebuilds the test setup.

- **Host-page `mark` styling no longer kills the overlay.** CSS frameworks
  (Bootstrap's reboot among them) pad `mark` elements; with hundreds of
  marks the padding compounded into extra line-wraps in the backdrop, the
  wrap-parity integrity check failed, and the overlay correctly hid itself —
  leaving no highlights and no hover pulse while the panel kept listing
  issues. Backdrop marks now carry a full geometry reset (padding, margin,
  border, font, spacing) so a mark occupies exactly its text.
- Echo (lavender) and obscure repeat (green) are separate panel sections;
  they previously shared one section and interleaved by document position.
- Suggestions are skipped for words longer than 24 characters: Hunspell
  suggestion cost explodes with length, and a pasted long token could
  freeze the panel for minutes. No real word loses anything.
- Tests reorganized by area. `test/node/` holds the analysis suites (rules,
  exclusions, caret) on a shared harness, with caret tests rewritten in
  caret notation ("|" marks the caret in plain strings — no offset
  arithmetic). `test/browser/suite.py` is a Playwright suite covering
  overlay visibility, integrity across a content matrix (including
  host-page mark styling), hover pulse, panel section order, and suggestion
  acceptance, using the overlay's own integrity self-check as the oracle.
  `npm test` runs the Node layer.

## 3.6.2 — 2026-08-02

Accepting a suggestion now drops you to the next item instead of losing
your place. Previously a panel action rewrote the whole text (leaving the
caret at the end of the document) and rebuilt the panel (clamping its
scroll to the top), so caret-follow could then yank the panel to its last
row.

- Whole-text panel edits (suggestion buttons, culture fixes, collapse
  spaces) restore the caret to where it was, adjusted for the length
  changes of replacements before it; a caret inside a replaced word lands
  at the replacement's end. Still one undo step.
- The panel re-render preserves the scroll position of whatever element
  scrolls it (container, dock side column, or drawer), so the acted-on
  row's neighbors stay in place and the next row moves up into its spot.
- `applyFixes` likewise re-anchors the caret through the rewrite (common
  prefix/suffix mapping) instead of leaving it at the end.

## 3.6.1 — 2026-08-02

Documentation restructure; no behavior changes.

- `AGENTS.md` is the master index: every doc is linked through it, and it
  records the project's standing rules (public-text approval, product-only
  README, no private information in public text) and the product decision
  log (`docs/product-decisions.md`).
- `README.md` rewritten as product-only. All technical material (files,
  setup, API, rule catalog, profiles, design notes, distribution) moved to
  `docs/integration.md`.
- References to pre-release history and internal project details removed
  from all documentation and code comments.

## 3.6.0 — 2026-08-02

- Culture by dictionary omission: a lowercase word the dictionary rejects
  whose Capitalized form it knows (jupiter/Jupiter, friday/Friday,
  virginians/Virginians) is provably a proper noun written lowercase — it
  now surfaces as a teal culture issue with the one-click cased fix instead
  of a vague blue unknown. A second probe catches ALLCAPS forms
  (nasa → NASA; length >= 3 so "ok" is left alone). Both probes are
  conservative by construction: turkey, china, polish, and black never fire
  because their lowercase forms are ordinary dictionary words. The curated
  nation/group/language list remains as a backstop for names the Hunspell
  dictionary lacks, and `cultureWords` still adds per-project entries. Zero
  extra dictionary lookups for the Capitalized probe — classify() had
  already performed it.

## 3.5.0 — 2026-08-02

- Exclusion zones: `options.exclude` — an array of global RegExps (each
  match is a zone) or a function `(text) -> [[start, end), ...]` — makes
  matched spans invisible to EVERY rule: no spelling/space/capitalization/
  culture flags, no repetition counting (an excluded word is not an echo
  partner), no `localFix`/`applyFixes` edits, no panel replace-all or
  collapse touching them, and `concordance`/`repetitionReport` skip them.
  Accepted at `create` (instance default) and per call (`opts.exclude`;
  pass `null` to disable). The host page knows its own markup: a wiki-style
  editor might exclude its double-brace component blocks; other hosts might
  exclude fenced code, template tags, or bare URLs.

## 3.4.0 — 2026-08-02

- Hover pulse rework: pulsing now starts the instant the pointer enters a
  panel row and stops the instant it leaves — no trailing animation, ever,
  and only one row's marks pulse at a time. Echo/repeat rows pulse EVERY
  occurrence of the word together. Controller API: `pulseStart(starts)` /
  `pulseStop()` replace `flashAt(offset)`.
- Clicking anywhere on a panel row's background (not just "select") selects
  the issue's text in the textarea.
- Persistent ignore: every word row carries an `ignore` button — a per-word
  mute stored in localStorage (`customDictStorageKey + ":ignored"`), separate
  from the personal dictionary. A 3-second "undo ignore" chip guards against
  misclicks; the header's `ignored (N)` button opens the full list for
  one-by-one unignoring or a two-click-confirmed "unignore all". Checker
  API: `ignoreWord`, `unignoreWord`, `unignoreAll`, `listIgnoredWords`.
- Normal-case fallback: an all-caps word with no dictionary suggestions now
  offers its normal-cased form (SMITTH → Smitth) as a one-click fix.
- New `culture` rule (own gentle teal): nation/group/language/religion
  names written lowercase — "japanese" → Japanese, "usa" → USA. The default
  list is deliberately conservative: words whose lowercase form is a common
  English word (turkey, china, polish, black...) are excluded to avoid
  constant false positives; add project-specific entries via
  `options.cultureWords`. On in standard/strict, off in casual. `+dict` and
  `ignore` both exempt a word.
- Formality chooser: three always-visible buttons — casual / normal /
  formal — mapping to the casual/standard/strict profiles, persisted per
  origin (`formalityStorageKey`, default `mcphee_formality`). The selected
  level is a thick-bordered, obviously-different button.
- Rule config: a `⚙ config` toggle beside the chooser opens per-rule
  on/off checkboxes plus the three repetition knobs (echo window, echo
  common-rank exemption, obscure rank threshold), persisted per origin as
  overrides on top of the chosen formality (`ruleOverridesStorageKey`,
  default `mcphee_rule_overrides`).
- Overlay integrity self-check (never display wrong highlights): after
  every render the controller verifies content parity (backdrop text ===
  textarea value) and wrap parity (equal scrollHeights). On violation it
  re-mirrors and re-renders once; if the invariant still fails the overlay
  hides itself — fail closed, a missing highlight beats a misplaced one —
  warns on the console, and keeps retrying on the background poll until it
  verifies again. See DESIGN.md "Overlay correctness".
- Node smoke tests for the analysis layer: `test/node-smoke-3.4.js`.

## 3.3.0 — 2026-08-02

- New `dock(textarea, opts)`: batteries-included layout that claims space
  for the whole McPhee UI. Two placements, switchable live from the panel
  chrome and remembered in localStorage (per origin, so every
  hostname/browser pair keeps its own choice):
  - `inline` — the textarea keeps ~70% of its row; the panel docks beside
    it (sticky, rides along with page scroll; `panelFraction` tunes the
    split).
  - `drawer` — the textarea keeps all its space; the panel slides in from
    the right edge, opened by a floating "✓ spelling" handle or
    `openDrawer()`.
- Scroll linkage (`followViewport`, default on with a controller): panel
  rows whose every occurrence is scrolled off screen are dimmed, so the
  bright rows always correspond to text currently in view. Judged against
  the textarea-viewport intersection, so it works for inner-scrolling and
  auto-grown textareas alike. New controller method `visibleStarts()`.
- Caret linkage (`followCaret`, default on with a controller): the panel
  row nearest the caret is highlighted and kept scrolled into view in the
  panel — navigate the text to reach its corrections.
- Demo now dogfoods `dock()`.

## 3.2.0 — 2026-08-02

- Force regenerate: the panel header now carries a `↻ recheck` button that
  fully rebuilds the overlay (styles, geometry, marks) and the panel.
  `controller.refresh(true)` is the same operation programmatically.
- `refresh(true)` and `setEnabled(true)` now re-mirror the textarea's
  computed styles instead of trusting the copy taken at attach time, so
  late-loading fonts, theme switches, or zoom changes can no longer leave
  the backdrop wrapping differently than the textarea.
- The backdrop additionally mirrors `white-space`, `overflow-wrap`,
  `word-break`, `tab-size`, and `direction` from the textarea (previously
  stylesheet defaults were trusted), guarding against site CSS that
  restyles textareas.
- Verified aligned in-browser across: programmatic phrase moves, real
  typing, toggle off → edit → toggle on, scrolling, element resize, and
  110% zoom — on both the demo page and a host article editor.

## 3.1.0 — 2026-08-02

- Panel rows are a three-slot grid (content | dict-action | select): every
  `+ dict`/`dismiss` and every `select` button aligns vertically across rows.
- Hovering a panel row now gently flashes the issue's mark in the text
  (blue pulse, two beats) in addition to the hover-scroll. New controller
  method `flashAt(offset)`; overlay marks carry `data-start`.

## 3.0.3 — 2026-08-02

- Panel ordering refined per author feedback on 3.0.2: sections by issue
  type — misspelled (red), unknown (blue), repetition, capitalization,
  punctuation, extra spaces — with document order (first occurrence) within
  each section.

## 3.0.2 — 2026-08-02

- Panel rows are sorted by text position (first occurrence), all kinds
  merged. Previously spelling rows came first and repetition rows after,
  each in document order but not interleaved — the panel now reads in the
  same order as the text.

## 3.0.1 — 2026-08-02

- Fix overlay mark drift on `content-box` textareas: the backdrop is now
  always `border-box` instead of mirroring the textarea's `box-sizing`.
  Mirroring content-box double-counted padding/borders, so the backdrop
  wrapped ~18px wider and every mark drifted leftward within wrapped lines.
  Hosts with a global `* { box-sizing: border-box }` reset never saw it;
  the demo page did. Diagnosed with a computed-style diff, verified
  pixel-aligned in-browser.
- Panel rows no longer wrap: `.mcphee-panel-item` is `nowrap` with
  non-shrinking children. Give the panel container ~430px or more.

## 3.0.0 — 2026-08-02

Breaking: `guardForm`'s `allowOverride`/`overrideMs` options are gone. A
guard is a hard block — fix the words or add them to the dictionary; the
unchanged-resubmit-within-6s escape hatch no longer exists anywhere
(author's decision: no belt-and-suspenders; rely on the mechanism). No
consumer used the options.

## extension 0.2.0 — 2026-08-02

- Escape hatch removed (author's decision: no belt-and-suspenders). A guard
  is a hard block; the only ways through are fixing the words or `+ dict`.
- Fails closed: clicking the guarded button while the dictionary is still
  parsing blocks with a "still loading" toast instead of passing unchecked.
- `testbed.html`: fake x.com composer (contenteditable +
  `data-testid` button, no form) for end-to-end guard testing.

## extension 0.1.0 — 2026-08-02

McPhee Guard, the Firefox extension (`extension/`, versioned separately from
the library; library unchanged at 2.1.0):

- Teach-a-guard flow: popup → click the editable → click the submit button.
  Guards are per browser profile, stored per origin in `storage.local`.
- Blocks the taught button (and Ctrl/Cmd+Enter in the taught field) in the
  capture phase while the text has misspelled words; toast lists them with
  `+ dict`. Unchanged-text resubmit within 6 s passes — the escape hatch.
- `casual` profile, misspellings only; @handles, #hashtags, and URLs are
  masked before analysis. Dictionary loads lazily, only on guarded origins.
- Personal dictionary in extension storage, shared across sites in the
  profile; `+ dict` from any site silences the word everywhere.

## 2.1.0 — 2026-08-02

The Kedit `All` primitives, for building deep-look/concordance UIs:

- `concordance(text, word)` — every occurrence of one chosen word (case,
  possessive, plural folded) with offsets, word indexes, and the gaps
  between successive occurrences. No thresholds; judgment stays with the
  author, as in Kedit.
- `repetitionReport(text, { minLength, limit })` — the automatic All: every
  repeated word ranked by bunching surprise (expected gap N/k over closest
  actual gap), so bunched ordinary words surface and "the" never does. Rare
  words (>= obscureRank or unranked) sort above everything — one appearance
  per piece is the rule. Personal-dictionary/extraWords/dismissed words
  excluded.

## 2.0.0 — 2026-08-02

Renamed the library to **McPhee**, for John McPhee, who ran Kedit's `All`
command over every piece to spot repeated distinctive words and bunched
ordinary ones (*Draft No. 4*, "Structure") — the job this library's
repetition detectors now do. (The v1.4.0 entry below credited the practice
to Peter Matthiessen; the program anecdote is McPhee's. Matthiessen's
"you often do plagiarize yourself" quote is real but he worked by hand.)
Breaking changes, all mechanical:

- Global renamed to `McPhee`; files renamed to `mcphee.js/.css`; CSS class
  prefix renamed to `mcphee-*`.
- Default localStorage key renamed to `mcphee_custom_dict`. Hosts with
  explicit keys are unaffected; hosts using the default should
  `importWords` the old key once.
- No behavior changes.

## 1.5.0 — 2026-08-02

- Every issues-panel row gets a `select` button ("move cursor here"): focuses
  the textarea with the issue's text SELECTED, ready to retype over, and
  scrolls it into view. The issue is re-located in the current text at click
  time, so stale offsets can't select the wrong span.
- Demo sample text replaced with the author's regression text covering the
  misspelled-vs-correct rare-word pair, gibberish runs, name-shaped unknowns
  (SMITTH / Smytye / fABJ), trailing-space runs before blank lines, and a
  far-apart obscure-reuse pair.

## 1.4.0 — 2026-08-02

Repetition detectors (the Matthiessen rules — after Peter Matthiessen, *Under
the Mountain Wall* / *The Snow Leopard*, who hated discovering he had reused a
word: "you often do plagiarize yourself"):

- New rule `echo`: the same content word (case/possessive/plural-folded)
  reappears within `echoWindowWords` words (default 50). Both occurrences get
  lavender marks. Function words (built-in stopword list) and words more
  common than `echoCommonRank` (default 2000) in the frequency list are
  exempt.
- New rule `obscureRepeat`: a dictionary word rarer than `obscureRank`
  (default 10000) — or absent from the frequency list — used 2+ times
  anywhere in the text. Every occurrence gets a light-green mark. Inert
  without a frequency list.
- New optional `freqUrl` create option pointing at a rank list (one word per
  line, most common first). Vendored: `vendor/wordfreq/en-30k.txt`, the top
  30,000 alphabetic words of Peter Norvig's Google Web Trillion Word Corpus
  counts (https://norvig.com/ngrams/).
- Personal-dictionary and `extraWords` entries are exempt from both detectors
  (topic vocabulary gets to repeat); adding a word to the dictionary is the
  permanent opt-out.
- No autofix — word choice is the author's. Panel rows show
  `word ×N · M words apart` / `word ×N · rare word reused` with
  hover-to-scroll and a session-scoped `dismiss` button
  (`checker.ignoreRepeat(word)`).
- Profiles: `standard` and `strict` enable both rules; `casual` disables both.

## 1.3.0 — 2026-08-02

- Hovering an issues-panel row scrolls the textarea to that issue's location
  (first occurrence for grouped word rows) so the author sees what they'd be
  correcting; rows get a subtle hover tint.
- New controller method `ctl.scrollToOffset(offset)` — positions any
  character offset roughly a third of the way down the view, measured from
  the mirrored backdrop so wrapping is exact.

## 1.2.0 — 2026-08-01

Space-run policy rework:

- Exactly two spaces after sentence-ending punctuation (`.` `!` `?` `…`,
  closing quotes/brackets allowed in between) are a deliberate sentence
  separator: never flagged, never collapsed.
- Line-leading space runs are indentation (Markdown code blocks, list
  continuations): never flagged, never collapsed.
- Every other 2+ space run is a violation rendered as ONE joined yellow
  rectangle with no internal divisions (previously each extra space got its
  own box).
- Fixes (`localFix`, `applyFixes`, panel collapse) shrink a sentence
  separator that grew to 3+ spaces back to two spaces, and any other
  violation to one; `doublespace` issues now carry `collapseTo`.
- Panel wording: "N extra-space runs".

## 1.1.0 — 2026-08-01

Standalone repo established (previously lived only as a drop-in inside a
host project).

- Rule profiles: `standard` (historical behavior), `strict`, `casual`
  (the "japanese" mode — no unknown-word/capitalization/punctuation nagging).
  Per-call `{ profile }` / `{ rules }` overrides on every entry point;
  `ctl.setRules()` switches live.
- New strict-profile rules: `sentenceCapitalization` (lowercase sentence-start
  dictionary word, orange) and `terminalPunctuation` (text ends without
  terminal punctuation, orange-outlined last character). Capitalization is
  auto-fixable; punctuation is highlight-only.
- Undo-preserving edits: new `applyFixes(textarea)` and all panel actions go
  through `execCommand("insertText")` (fallback `setRangeText`), fixing an
  earlier prototype's bug where `.value` writes wiped the native undo stack.
- `attachPanel({ textarea, container, controller })`: live issues panel with
  replace-all suggestion buttons, add-to-dictionary, capitalize, and
  collapse-double-spaces actions plus a personal-dictionary word count.
- `guardForm(form, { blockOn, watch, allowOverride, onBlock })`: blocks form
  submission while blocking issues exist; `watch: true` live-disables submit
  buttons; unchanged-text resubmit within 6s overrides (escape hatch).
- `importWords(words)`: union-merge for storage-key migration and future
  remote dictionary sync.
- `version` and `profiles` exposed on the global.

## 1.0.0 — 2026-07-28

First packaged drop-in: overlay highlighting (misspelled/unknown/
doublespace), `localFix`, `analyze`, localStorage personal dictionary,
`extraWords`, `autofixMap`. Grown from two earlier private prototypes.
