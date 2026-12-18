# Shared Architecture Principles and Separation of Concerns

This document defines the architectural boundaries and engineering rules shared across the web library (`mcphee`), the Firefox add-on (`personalize-spelling-mcphee`), the Android keyboard (`mcphee-keyboard`), and future desktop input methods.

## Core Principles

1. **Maintain strict honesty inside controlled systems.** Every internal interface, data structure, event log, and storage table must describe what an entity actually is. Never misclassify an internal record to piggyback on another feature's pipeline (for example, never put optional word-origin visualization marks into the error-issue array, never stamp `viterbi = true` on non-Viterbi fixes, never invent synthetic frequency ranks such as `1` or `32000` to bypass a rank check, never store synthetic English labels in a text column for binary images, and never claim cross-platform version parity when rules differ). When an internal component does not support a needed behavior cleanly, extend that component directly instead of working around it downstream.
2. **Quarantine external host workarounds at the border.** Browser elements (`<textarea>`, `contenteditable`), extension sandboxes, Android `InputConnection`, `SpellCheckerService`, `ClipboardManager`, `SpeechRecognizer`, and third-party host apps (such as Gmail injecting compose prompts into editable buffers) have fixed limitations we do not control. Every host workaround must live inside a dedicated border adapter that translates messy host quirks into honest internal data once. Internal analyzers, personal stores, and telemetry logs must never inspect host-app placeholder strings or untagged host callbacks.
3. **Call out workarounds and lies immediately and propose the natural fix.** Whenever reading or modifying code that works around a missing ID, conflated type, or distorted model, name the flaw explicitly and propose the straightforward structural fix instead of layering another workaround on top.
4. **Never display fake blurred or pulsing loading placeholders.** Do not render skeleton screens, shimmering placeholder boxes, or blurred fake content shapes while data is loading. Show nothing, a plain honest status label, or real content once available.
5. **Centralize shared linguistic and personal knowledge without over-abstracting input physics.** Vocabulary, proper nouns, domain terminology, cognitive misspelling habits, style rules, and explicit personal snippets belong to the author across every medium and should flow from one canonical specification and personal knowledge layer. Physical motor characteristics that genuinely differ by medium (such as mobile thumb Voronoi geometry and glide paths versus desktop key hold, flight, and rollover timing) stay isolated inside each modality's own input layer rather than being forced into one artificial shape.

## Four-Layer Separation of Concerns

### Layer 0: External Border Adapters

Each platform owns one narrow border layer responsible for reading, scrubbing, and writing host text and host events safely:

- **Web and Firefox add-on:** Mirror-div overlay parity checks, `execCommand` undo-preserving edits, `contenteditable` DOM-Range projection, and MV3 messaging live strictly at the host DOM boundary.
- **Android IME:** One `InputBufferBorder` adapter wraps `InputConnection` reads, strips known host-injected ghost placeholders (such as Gmail compose hints and bare zero-width markers) once at read time, and verifies fail-closed edit snapshots before mutation.

### Layer A: Raw Modality-Tagged Diagnostic Telemetry

Raw telemetry is an append-only diagnostic log across Android, Web, and desktop collectors using one shared versioned event schema:

- Every correction, edit, undo, or revert carries a unique `operation_id`, and every undo or revert carries `target_operation_id` pointing directly to the specific operation reversed. No model builder may guess causality by banning word pairs bidirectionally.
- Every event records its exact `modality` (`android_tap`, `android_swipe`, `android_voice`, `android_panel`, `web_editor`, `web_extension`, `pc_keyboard`).
- Mobile keystroke logs record full press and release timing (`down_ts_ms`, `up_ts_ms`, `duration_ms`), raw press and release coordinates, canonical coordinates, and active keyboard geometry (`qwerty_design`, `height_preset`, `touch_adapt_mode`) so calibration never pools incompatible layouts.
- UI interaction events record button clicks, chip taps, drawer toggles, what was shown on screen, and the actual outcome (`applied`, `no_op`, `aborted_stale`, `aborted_mismatch`, or structured error code).
- Clean, border-scrubbed draft commits are recorded separately per submitted or cleared message so multi-message chat sessions do not overwrite earlier messages.
- Turning raw diagnostic telemetry off must never erase or break learned personal knowledge.

### Layer B: Truthful Personal Knowledge Store

Personal knowledge applies globally across writing media and separates distinct user intentions into distinct records rather than conflating them in one list:

- **Personal vocabulary (`words`):** Valid words, names, and domain terms with optional canonical casing (so proper names retain their capitalization rather than being flattened to lowercase). Adding a valid word never silently marks it exempt from repetition checks.
- **Cognitive misspelling pairs (`personal_typos`):** Modality-independent spelling habits (for example, repeatedly typing one spelling when another word is intended) entered explicitly or promoted from verified, causally non-reverted corrections.
- **Style and rule preferences (`not_rare`, `repeat_exempt`, `ignored_rules`):** Explicitly separated from lexical validity so accepting a word or silencing one style prompt does not suppress unrelated rules.
- **Personal snippets and expansions (`snippets`):** User-authored trigger-to-expansion entries (such as reusable phrases, names, or contact details) marked with an explicit privacy flag. Snippets are rendered only inside our own trusted UI surfaces, inserted only after explicit user confirmation, excluded from telemetry and cloud backups when private, and never leaked into third-party page DOM attributes or form listeners.

### Layer C: Shared Linguistic Core and Modality-Local Motor Models

- **Shared linguistic core:** One canonical specification ([spec/rules.json](../spec/rules.json)) and cross-platform fixture suite ([spec/parity-fixtures.json](../spec/parity-fixtures.json)) govern the canonical base dictionary policy (`en_US_2026` plus the trimmed shared supplement, with legacy `en_US` optional only when explicitly enabled), contraction frequency ranks, common typos, culture lists, stopwords, morphological stem rules, non-prose exclusions, Viterbi and contextual bigram scoring, and sentence-boundary rules. Linguistic data and specs sync independently of web JS and CSS bundles (`scripts/sync-hosts.sh --data-only`).
- **Modality-local motor models:** Mobile per-geometry touch calibration, 2D spatial tap decoding, and glide-path decoding remain local to Android. Desktop key hold, flight, and rollover confusion models remain local to desktop input tooling.
