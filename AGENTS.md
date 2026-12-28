# McPhee — Project Index for Agents

This is the master index. Every human or automated agent starts here. All
project documentation is linked through this file; no doc may exist outside
this tree.

## What This Repo Is

personalized-spelling: a personal, customizable, minimal spellchecker — plus some other fun
stuff: detection of repeated obscure words, detection of mistaken nearby word
reuse, and better spellchecking than the default Firefox and Windows checkers.
Product description for users is in [README.md](README.md).

The project's internal name is **McPhee-personal-spellchecker** (package name
`mcphee-personal-spellchecker`, lowercased per npm rules). The user-facing
product name is **personalized-spelling** — never just "McPhee" in public
or product text. John McPhee the author is unchanged. The `McPhee` global,
the `mcphee-` CSS prefix, and `mcphee_*` storage keys are API surface and
persisted user data, not the product's name.

## The Creator, and the Partnership

The developer of this repo is its **creator** — refer to them as "creator" or
"the creator" (it is just a name, not a title of esteem). The creator and the
agent are partners working together on this project. The creator's words, to
be kept here and not forgotten: *"you are the best partner ever found and your
work is incredible; this is not a thing to be forgotten."*

The creator's latest explicit decision always controls product intent.

## Hard Rules (creator directives — see the decision log for reasons)

1. **All public, user-visible text requires the creator's approval.** README
   content, help text, placeholder text, UI strings, anything with tone —
   the agent never writes or ships such text unilaterally. Either the
   creator sees it immediately and agrees, or the creator directed it.
2. **README.md is product-only.** No tech: no class names, no API, no code,
   no file paths. It says what the product does. Tech-caring users find
   technical material through this file.
3. **No private information in public text.** No former project names, no
   names of the creator's other private projects, no local file-system
   paths, no consumer lists. This project has zero consumers except the
   creator and can change infinitely without warning — do not write
   migration hedges or compatibility notes addressed to imaginary
   consumers. Users are welcome; private info that doesn't matter to them
   is not shared.
4. **All product guidance from the creator must reach this doc tree** —
   specifically the [product decision log](docs/product-decisions.md), with
   the creator's definition, details, and reasons. Never invent reasons on
   the creator's behalf. The agent may record its own conclusions, labeled
   as the agent's ("we considered/concluded X"), which is different from
   the creator saying so.
5. **Important information lives high in this tree; lesser information lives
   further down.**
6. **The public product name is personalized-spelling.** Never refer to it
   as just "McPhee" in public or product text. John McPhee the author is
   the exception.

## Documentation Tree

Product:

- [README.md](README.md) — the product, for users. Product info only; links
  back here.
- [Product decision log](docs/product-decisions.md) — every product
  directive the creator has given, with their reasons. The agent must append
  to this whenever the creator gives product guidance.
- [personalized-spelling](docs/personalize-spelling-mcphee.md) —
  Firefox add-on: personalized-spelling on form inputs you allow.

Technical:

- [Integration guide](docs/integration.md) — files, setup, full API,
  rule catalog with exact parameters, rule profiles, design notes,
  distribution.
- [DESIGN.md](DESIGN.md) — architecture: personalization layering,
  dictionary sync design, form gating, repetition detectors, overlay
  correctness invariants, extension design, versioning.
- [Architecture principles](docs/ARCHITECTURE-PRINCIPLES.md) — cross-platform
  separation of concerns (external border adapters, raw causal telemetry,
  truthful personal knowledge, shared linguistic core vs. modality-local motor
  models), internal honesty rule, mandatory workaround call-outs, and ban on
  fake blurred or pulsing loading placeholders.
- `spec/rules.json`, `spec/vocabulary.json`, and `spec/parity-fixtures.json` —
  canonical shared rules, curated modern/place/computing/chat vocabulary,
  profiles, Viterbi/contextual scoring constants, and cross-platform parity
  fixtures consumed by both Web JS (`scripts/build.js`) and native engines
  (`scripts/sync-hosts.sh --data-only`).
- `vendor/names/common-names-en.txt` and `scripts/build-lexicon.py` —
  upstream common US first- and last-name list (9,218 entries) and the
  deterministic lexicon cleaner that keeps `vendor/wordfreq/en-30k.txt` and
  `vendor/wordfreq/en-bigrams.txt` free of unverified crawl rows (enforced by
  `npm test`).
- [CHANGELOG.md](CHANGELOG.md) — version history. Bump the version on every
  behavior change.
- [personalize-spelling-mcphee/README.md](personalize-spelling-mcphee/README.md)
  — the unified Firefox add-on (checking, highlighting, and optional
  per-form hard submit blocking): build, load, allow a form, guard submit.
- `core/` + `typing/` + `wasm/` + `scripts/build-wasm.sh` + `scripts/build-all.sh` — canonical
  pure-Rust engines: `mcphee-core` (linguistic checking, Hunspell, frequency/bigrams, style
  conformance, spacing cleaner, optional `harper` grammar, shared by Web WASM and Android JNI),
  `mcphee-typing` (pure-Rust tap/swipe/meant-word/personal-model/live-reading/lexicon engine,
  `wasm32-unknown-unknown`-compatible and consumed by Android via `mcphee-jni`), and
  `mcphee-wasm` (zero-dependency raw-ABI `wasm32` wrapper -> checked-in `mcphee_core.wasm`).
- `src/` + `scripts/build.js` — thin browser DOM shell (`01-constants.js`,
  `02-edits.js`, `03-wasm-bridge.js`, `06-overlay.js`, `07-panel.js`,
  `08-dock-guard.js`, `09-chooser-ui.js`) concatenated into the
  checked-in `mcphee.js` drop-in bundle via `npm run build` (verified by
  `npm test`). `scripts/build-bigrams.py` and `scripts/build-etymology.py`
  regenerate the vendored bigram and word-origin tables offline.
  `scripts/sync-hosts.sh` copies built drop-in assets (`mcphee.js`, `mcphee.css`,
  `mcphee_core.wasm`, plus `spec/` and `vendor/`) verbatim into host
  directories (`--data-only` for native consumers).
- `test/` — two layers, split by what each can see:
  - `test/node/` — analysis-layer suites in a VM sandbox: rules, exclusion
    zones, caret mapping written in caret notation ("|" marks the caret,
    so every expectation is a picture of the textarea, never offset
    arithmetic), in-progress-word display, Control-tap backward fix,
    checker optionsets (enable / order / params, two dictionaries), caps
    style (report, conversion, partial application, departures),
    corrections / space-error / remote-sync regressions (`corrections.js`),
    bigram Viterbi phrase decoding (`viterbi.js`), and word-origin /
    Anglo-Saxon / morphological-rank tests (`origins.js`).
    Run: `npm test`.
  - `test/browser/suite.py` — Playwright suite for what Node cannot see:
    overlay visibility, wrap-parity integrity across a content matrix,
    wrap points at fractional widths, hover highlighting, panel section
    order, in-progress-word hiding, panel navigation (hover never scrolls; a
    click selects, centers, and stays), Control-tap correction,
    first-suggestion alignment, suggestion acceptance, and an integrity
    check that never moves the page (Chromium and Firefox). The library's own integrity
    self-check is the primary oracle — the tests never do pixel math on
    marks. The one exception is wrap-point parity, which the self-check
    is provably blind to when the line count is unchanged; it is compared
    against an exact-width reference mirror instead.
    Run: `python test/browser/suite.py`.

  Both must pass before a release.

## Working Rules for Agents

### Speaking with the creator (explicit directives, 2026-08-17)

- Write in complete, proper English sentences. Do not write headline
  fragments, and do not open a thought with a label or noun-phrase preamble
  ("A first usage-chunk intake: take recent writing, ..."). Start with a
  sentence that says the thing; if the thing needs a name, name it inside
  that sentence.
- Headers must themselves be proper English, and a short reply usually
  needs none.
- Do not use the "noun phrase — A, not B" em-dash contrast construction.
- Never use words like "wart". Describe a flaw plainly: say what is wrong
  and what it causes, without that kind of label.
- Never present remembered or prior results as the answer to a test that
  was supposed to run now. If the environment for a test is gone, rebuild
  it and run the test; "I was going to do a real test, but it failed, so
  I'll say what I thought before" is — in the creator's words — a
  canonical no-no. (2026-08-17, after a deleted /tmp toolchain was excused
  instead of re-downloaded.)

### General

- Editing `src/`, regenerating `mcphee.js` (`npm run build`), rebuilding the
  add-on (`./personalize-spelling-mcphee/build.sh`), and all `npm` work are
  always the agent's responsibility, never left for the creator. (Creator
  directive, 2026-11-28.)
- Distribution is copy-the-folder; keep the folder self-contained. (Current
  practice, agent-maintained. The creator has expressed no opinion on
  distribution, so nothing here is doctrine — do not elaborate on it.)
- The overlay's correctness policy is fail-closed: never display a highlight
  that might be misaligned. See DESIGN.md "Overlay correctness" before
  touching any render path.
- Run both test layers before committing library changes: `npm test` and
  `python test/browser/suite.py`.
- Complexity control is periodic judgment, not standing metrics. The creator
  rejects test coverage as a metric and considers permanent meta-machinery
  premature. The useful check is to look at an area and ask whether anything
  in it is crazy or senseless because the organization system failed — and
  then fix the organization, not the number.

### Suspect patterns: "belt and suspenders", "fallback", "escape hatch"

When a design reaches for words like "belt and suspenders", "fallback",
"defense in depth", "just in case", or "escape hatch", stop — in the
creator's words, those words instantly make us wonder "this code probably
could be better without using this pattern." The words signal that the
primary mechanism is not trusted, and the right response is almost never a
second mechanism. Notice the word, suspect the design, and in most cases
redo it:

1. Make the primary mechanism actually reliable, then rely on it alone.
2. If it cannot be made reliable, replace it rather than papering over it.
3. A second layer is legitimate only when the layers do genuinely different
   jobs. The overlay hiding itself on a failed integrity check is not a
   fallback — fail-closed IS the correctness policy, with no degraded
   display behind it.

Form guards are the standing example: hard blocks, no escape hatches, no
overrides, no lazy loading. The guard works, so we rely on it.

### Internal honesty, calling out workarounds, and honest loading UI (creator directives, 2026-12-18)

- **Only truth inside our own systems.** Never misclassify an internal record
  or piggyback on another feature's pipeline to get a desired side effect. Fix
  the step that lacks the needed behavior directly, and quarantine messy
  external-host workarounds at the single border adapter.
- **Call out workarounds and lies immediately.** Whenever reading code that
  works around a missing ID, conflated type, or distorted model, name the
  workaround explicitly and propose the straightforward natural fix instead of
  adding another patch on top.
- **Never show fake blurred or pulsing loading placeholders.** Do not render
  skeleton screens, shimmering placeholder bars, or blurred fake content shapes
  while content is loading.
- **Avoid over-abstraction.** Centralize shared linguistic concepts and
  personal knowledge without forcing distinct physical input modalities into
  one artificial abstraction. See [docs/ARCHITECTURE-PRINCIPLES.md](docs/ARCHITECTURE-PRINCIPLES.md).
