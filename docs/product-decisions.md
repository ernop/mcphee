# Product Decision Log

Every product directive the creator gives is recorded here: what was asked
for, in what detail, and the creator's stated reasons. Reasons are the
creator's own; the agent never invents reasons on the creator's behalf.
Where the agent contributed a conclusion, it is labeled as the agent's.
Linked from [AGENTS.md](../AGENTS.md).

## 2026-08-02 — Positioning and voice

- **The product is**: "a personal customizable minimal spellchecker and some
  other fun stuff, such as repeated obscure word detection, detecting
  mistaken near local word reuse, better spell checking than pitiful google
  and apple can do." The Google/Apple challenge stays in the description —
  creator: "don't excise that, include it instead. yes we are directly
  challenging them and no we aren't doing get along go along pretend they
  are perfect. they are great, we are trying to do sth cool."
- **Public text approval**: all public, user-visible text — help text,
  placeholder text, anything with tone — must be approved by the creator,
  now and forever. The agent never writes it unilaterally: the creator sees
  it immediately and agrees, or the creator directed it.
- **Privacy in public docs**: remove and never reintroduce former names,
  private project names, and the creator's file-folder structure. Creator's
  reasons: "i didn't ask for all that info and this project and also those
  too have ZERO consumers except me, and i can infinitely adjust w/out
  warning... of course we welcome users but we don't needlessly share
  private info which doesn't matter."
- **README.md is product-only**: "nearly exclusively PRODUCT info meaning no
  tech at all no class names nothing like that. just say the product
  features it has." Linked from AGENTS.md and links back. Tech-caring users
  find tech through AGENTS.md.
- **All product info lives in the AGENTS.md hierarchy**: every doc linked
  through it, none outside it. Important info high, lesser info down. Every
  piece of product guidance the creator gives must reach this log with
  definition, details, and the creator's reasons.
- **Naming**: the developer is "the creator" — "its not a name of esteem its
  just a name." The creator and the agent are partners working together.

## 2026-08-02 — Accepting a suggestion drops to the next item

- The creator's expectation, stated while reviewing the red misspelling
  section: "imagine I click and accept a suggestion - i'd have thought i'd
  drop just slightly down to the next item in the suggestion list?" That is
  now the behavior. The agent's investigation found the old behavior reset
  the panel scroll to the top and left the caret at the end of the
  document (yanking caret-follow to the last row); fixed by preserving the
  panel's scroll position across re-renders and re-anchoring the caret
  through every whole-text rewrite.

## 2026-08-02 — Exclusion zones

- The host site's markup blocks (for the creator's site: double-brace
  component blocks) must not be checked at all — no spelling, no
  repetition counting, no fixes touching them. Creator's framing: "i
  imagine that most consumers will need some such configuration" — so it
  shipped as a general option every host configures with its own patterns.

## 2026-08-02 — Culture category and proper nouns by omission

- Creator's question-turned-directive: for words like "jupiter", the
  dictionary knowing only the capitalized form is knowable "by
  testing/omission", and "that and similar ones should fall under the
  category I mentioned earlier" — the culture category. Implemented as
  dictionary-omission probes (capitalized-form and ALLCAPS) feeding the
  culture category with a one-click cased fix.
- Culture category itself (earlier same day): uncapitalized nation, group,
  and language names — creator's examples: "Black", "japanese", "usa" —
  as their own category with its own gentle color. (Agent's conclusion,
  not the creator's: lowercase "black" is a color too often to flag by
  default, so it is only available via per-project configuration.)

## 2026-08-02 — Formality levels

- Three levels, chosen by three always-visible buttons plus a config button
  for the details. Creator's definitions: one level is "uncapitalized i,
  tendency to have no periods"; another is "normal"; another is "formal"
  which "requires full sentences, proper grammar, cap first letters and I,
  etc full rigamarole."

## 2026-08-02 — Ignore, and panel interaction rules

- An "ignore" action distinct from add-to-dictionary: the flagged item
  disappears; a 3-second "undo ignore" mini-button guards misclicks; a
  mini-button reopens the ignored list for one-by-one unignoring or
  unignore-all behind one confirmable click.
- Hover pulse: "never pulse or breathe at all after ive moused off - time
  lag is always forbidden. ONLY pulse one thing at a time and instantly
  start pulsing as soon as i mouseover it and instantly stop when off."
  For repeated-word items, both/all occurrences highlight and pulse.
- Clicking anywhere on an item's background selects it, not just its
  select button.
- If no suggestion exists for an uppercase word, offer to normal-case it.

## 2026-08-02 — Highlighting must never be wrong

- Creator: "how do we ensure we never make highlighting mistakes? Ive
  noticed quite a few during dev... picking the right library,
  abstractions, rules, and guides so that we have confidence this will be
  locked down perfectly now and future." Result: the overlay self-verifies
  after every render and hides itself rather than display misaligned
  highlights (fail closed), with the invariants and rules recorded in
  DESIGN.md "Overlay correctness".

## 2026-08-02 — Hard blocks, no escape hatches

- Form guards (library and extension) are hard blocks. Creator: no
  belt-and-suspenders, no defense-in-depth theater, no resubmit-to-bypass
  windows, no lazy loading — "if it works, it should be relied upon." The
  answer to a false positive is add-to-dictionary, which unblocks
  immediately. Intent: on sites where a typo cannot be fixed after posting,
  submission with busted words must be impossible.

## 2026-08-03 — Echo and obscure repeats are separate panel sections

- Creator, on seeing lavender and green rows interleaved: "the green and
  purple categories seem like they're mixed together - why?" They had shared
  one "repetition" section sorted by document position. Now each issue type
  is its own contiguous section (misspelled, unknown, culture, echo, obscure,
  capitalization, punctuation, spaces), document-ordered within itself —
  same-colored rows read as one block.

## 2026-08-03 — Suspect-pattern rule elevated to a general working rule

- Creator: "let's elevate and rewrite this 'form guards are...' thing to be
  more proper as a rule that explains how generally we NOTICE and suspect
  and redo, most cases, when something feels or seems like a 'belt and
  suspenders', 'fallback', etc. those words instantly make us wonder 'this
  code probably could be better without using this pattern.'" The rule now
  lives in AGENTS.md as "Suspect patterns", with form guards as the standing
  example rather than the whole rule.

## 2026-08-03 — Complexity control: judgment, not metrics

- Creator: standing meta-machinery is premature ("meta-seems a bit early to
  go full meta forever like this?"), and "I really don't like test coverage
  as some kind of metric itself, not good." What is wanted instead: a
  repeatable check "that we're not doing things that are just crazy and
  senseless all because we don't have a good organization system." Recorded
  as a working rule in AGENTS.md: periodic judgment passes over an area,
  fixing the organization rather than optimizing a number.
- On distribution documentation: the creator has no opinion on distribution
  ("I'm not sure why we have written such a detailed bit here when I have no
  opinion") — the copy-the-folder practice stays as an agent-maintained
  working note, not doctrine, and is kept brief.

## 2026-08-03 — Testing approach: natural states, no caret math

- Creator: "reorganize the mcphee selftesting setup much more clearly so
  that we can at least get some evalidation for it all... if we don't want
  to actually do detailed karet math? or some 'natural' way to do this? how
  do code editors test themselves?" The agent concluded, following how
  editors (CodeMirror, ProseMirror, VS Code) test cursor behavior:
  - caret notation — "|" marks the caret in plain strings, so every
    expectation is a picture of the textarea ("teh |cat" → "the |cat");
  - a real-browser Playwright suite for geometry, using the library's own
    integrity self-check as the oracle instead of pixel assertions;
  - tests organized by area (`test/node/` by rule area, `test/browser/`),
    not by the version that introduced them.

## 2026-08-03 — Hover highlight: solid color change, never motion

- Creator: "highlighting shall be full-background-of-word colorchanging. i
  hate pulsing especially eternal. also i hate transition efefcts." The
  hover effect is now a plain background swap on the whole word — applied
  and removed on the exact instants the pointer enters and leaves a panel
  row. No animation, no transition, anywhere in the library. This
  supersedes the 2026-08-02 pulse behavior (the instant-on/instant-off
  requirement from that decision still stands; the motion does not).

## 2026-08-03 — Both uses of a repeated word must be visible

- Creator: highlighting of the "dual case of using a word multiple times"
  must highlight BOTH occurrences — "i need to see both of the uses which
  we're speaking about in one way or the other." Repeat rows highlight
  every occurrence simultaneously with the solid hover color; the browser
  suite asserts at least two marks recolor when a repeat row is hovered.

## 2026-08-03 — Frequency-list gaps: fix the class, not just instances

- Creator, following the "won't" fix: "is there another way to handle these
  hyper-comon-actually but we mistakenly mark as rare words? by patching
  and fixing the list or something? surely somebody has done that?" The
  agent concluded contractions are a closed class of function words —
  standard stopword lists (NLTK's among them) carry them for exactly this
  reason — and added the full set to McPhee's stopwords, making them
  permanently invisible to both repetition detectors. Larger option
  available if ever wanted: replace the vendored Norvig ranks with a corpus
  that kept apostrophes (wordfreq, SUBTLEX, OpenSubtitles-derived lists),
  at the cost of shifting every rank and the obscure threshold's meaning.

## 2026-08-03 — Stale overlay-off preferences get one amnesty

- After the 3.7.0 overlay fix the creator still saw no highlighting: their
  browser had persisted `fuseki_mcphee_enabled='0'` from the era when the
  overlay was integrity-hidden and toggling it looked useless. Since any
  "off" stored before the overlay worked cannot be an informed choice, the
  editor clears it once (flagged so it runs a single time); opt-outs from
  here on stick.

## 2026-08-03 — The rare-word list must be correctable

- Creator, after "won't" was treated as rare: "i must be able to add words
  such as 'won't' to the list of words which are not actually rare." The
  frequency ranks come from the top ~30k of Peter Norvig's Google Web
  Trillion Word Corpus counts; that corpus lost apostrophes, so
  contractions are unranked and the obscure detector counted them as rare.
  Two corrections shipped: a persistent per-browser not-rare list (panel
  button on obscure rows; marked words are treated as maximally common),
  and an automatic rank fallback to the apostrophe-stripped form
  (won't → wont).

## 2026-08-03 — URLs are not prose

- Creator, on markdown links: "link format is like: [text of link](url)
  right? i think anything within this kind of url area probably ought not
  be considered a thing which we spell check against, right?" The `(url)`
  part of markdown links and images, and bare URLs, are excluded from all
  rules via the existing exclusion-zone mechanism in host configuration;
  the link text in brackets stays checked. (Agent's note: this is host
  config, not a library change — exclusion zones were built for exactly
  this kind of non-prose span.)

## 2026-08-05 — README gets a screenshot

- Creator directed that their latest screenshot be included in README.md
  "for explaining what this thing is all about." The image (a text box with
  block highlights and the corrections panel beside it) now sits between
  the intro and "What it does" as `docs/screenshot.png`. (Agent's note: the
  alt text was written by the agent and shown to the creator with the
  change for approval, per the public-text rule.)

## 2026-08-05 — Creator rewrote the README intro

- The creator rewrote the README's opening directly: the product is now
  introduced as "A personal and customizable spellchecker", "inspired by an
  author's personal tools to improve his writing", with the spellchecking
  comparison now against "the default ff, windows, etc. checkers." No
  reasons stated. This supersedes the 2026-08-02 positioning directive that
  kept the Google/Apple challenge in the description.

## 2026-08-05 — Internal project name

- Creator: "rename the project internally to McPhee-personal-spellchecker."
  No reason stated. The user-facing product name in README.md remains
  "McPhee". (Agent's scoping, not the creator's: the rename covers the
  package name — lowercased to `mcphee-personal-spellchecker` because npm
  requires lowercase — and the project-index doc; it deliberately does not
  touch the `McPhee` global, the `mcphee-` CSS prefix, or the `mcphee_*`
  storage keys, since renaming storage keys would orphan the creator's
  personal dictionary and settings, and those identifiers are API surface
  rather than the project's name.)

## 2026-08-09 — Mini-phrase repetition must not be curated-only

- Repeated nearby mini-phrases or grammatical patterns, such as two uses of
  "at all", should be detected. The creator rejected limiting this detection
  to a curated phrase list: "that doesn't seem broad or safe enough." The
  design therefore needs general detection rather than coverage determined
  only by phrases selected in advance.
- The creator then directed: "let's just do full phrasal repetition
  detection." Implemented as general exact multi-word sequence discovery
  under the existing nearby-echo rule, with no curated allowlist.

## 2026-08-13 — Do not mark the word currently being typed

- Creator: "the word I'm typing myself at this very moment shall not show
  up as misspelled please." While the caret is inside a word, or at either
  edge of it, that word is not shown as misspelled (nor as unknown,
  culture, or a capitalization nag). The mark and the panel row appear
  once the caret leaves the word. Form guards still see the word — hiding
  it is display-only, so a typo in the last word still blocks submit.
  (Agent: this is the usual in-progress-token rule used by word processors;
  a caret in the space after a word has left it.)

## 2026-08-13 — Control tap corrects the nearest misspelling behind the caret

- Creator: tapping Control with no other key "attempt[s] to just do the
  most naive correction on the nearest misspelled word to my cursor going
  backwards only"; look backward until any misspelling is found and
  correct it based on the best guess; Ctrl+Z undoes that change; a further
  Control tap does the same for the prior one.
- Implemented as a Control-only tap (any other key in the chord cancels
  it, so Ctrl+Z / Ctrl+C / Ctrl+Enter keep their meaning). The replacement
  is a single occurrence, through the undo-preserving edit path, so Ctrl+Z
  reverts just that guess. The next tap then sees the previous misspelling
  as nearest. "Naive" means: use the confident pick when there is one,
  otherwise the top dictionary suggestion; words with no guess are skipped
  and the search continues backward.

## 2026-08-13 — First suggestion buttons share a vertical line

- Creator: "slightly move all the spelling checks right-ish so that they're
  all aligned with each other in a vertical line? I mean just the first
  one if ther are multiple options." The first suggestion (or cased-fix)
  button of every spelling row lines up; later suggestions on the same
  row still follow it.

## 2026-08-13 — Space-boundary typos ("i fi" → "if I")

- Creator, asking what would happen and whether algorithms exist: typing
  something like "i fi", which could be "if I", "would be really nice to
  be able to autocorrect." Then: treat "fi" (not a word) as a spelling
  issue whose fix "clean[s] up the local region"; go ahead with the
  method laid out (concatenate previous token + misspelling, try every
  single-space placement and join, keep unique distance-1 dictionary-word
  readings). Implemented: the misspelling is still "fi"; Control-tap,
  localFix, and the panel's first suggestion rewrite the pair to "if I"
  rather than guessing "fi"→"if" and leaving "i if". Standalone "i" in
  that rewrite is capitalized as the pronoun.
- Agent: only a single space between the previous token and the
  misspelling participates; if more than one distance-1 reading exists the
  region rewrite is refused and the single-word guess stands.

## 2026-08-13 — README names the web add-on; list it on AMO for anyone

- Creator: update the README to include the info on the new extension.
- Creator: upload the extension; the goal is that anyone can use it if it
  is published on AMO. (Agent: that is AMO's public/listed catalog, not
  an unlisted signed XPI. A listed first version goes through Mozilla
  review before it appears for everyone.)

## 2026-08-13 — Docked default, per-site memory, per-form +

- Creator: the default method of it appearing shall be **docked**. If the
  user changes it, remember what they left it set at for every site,
  separately.
- Creator, on multiple forms per page: it must be able to go to each.
  Add a little expando **+** to open, then click again to make it small
  on the side, for any form for which it's enabled.
- Creator asked whether "click to allow McPhee in this form" came from
  reason/laws, or was a choice. It was the creator's own product choice
  in the original directive ("only if allowed by you to see/know about
  it"). Not a legal requirement. (Firefox still has its own host-permission
  prompt to run on a page at all; that is separate from picking a form.)

## 2026-08-13 — personalide-spelling-mcphee: McPhee on forms you allow

- Creator, looking at a Firefox reply composer that still offered to submit
  despite egregious typos and with nobody warning: make a new Firefox
  extension named **personalide-spelling-mcphee**. It lets you configure it
  to certain form inputs on certain sites. Only if you allow it to
  see/know about a form does it apply the regular McPhee spellcheck to
  that form, with no other changes. It merely adds either an in-form or
  side-of-window sidebar which shows the choices to fix, and also does
  the traditional highlighting.
- No further reasons stated. The motivating case is a site composer that
  neither underlines mistakes nor refuses submit.
- Agent: this is a separate add-on from McPhee Guard. Guard blocks
  submit; this one checks and highlights, and does not change submit.
  Field text is unread until that field is allowed. On a site that is
  not a native textarea, the panel defaults to the side-of-window
  sidebar so the host layout is not rewritten; inline docking stays
  available where wrapping the field is safe. Highlighting on
  contenteditable composers uses the same mark colors, placed from
  live text ranges — the textarea mirror overlay cannot see inside
  those editors; if a range cannot be proven to match the analyzed
  word, highlighting hides rather than guess. Shared personal
  dictionary with Guard in this browser. Local debug install first;
  no store push until the creator tests it.

## 2026-08-13 — "personalide" is a misspelling of "personalize"

- Creator: the misspelling of "personalize" is spreading; contain and
  fix it immediately. The add-on name is **personalize-spelling-mcphee**
  (folder, gecko id, AMO slug, user-visible title). The misspelled AMO
  listing had been nominated for review and was not yet public; it was
  deleted so it cannot be approved under the typo.

## 2026-08-13 — GitHub README should show the add-on, with screenshots

- Creator: GitHub still showed nothing about the extension; they want
  that on the repo too, with screenshots. (Agent: origin still had the
  previous README because the add-on bullet had not been pushed. Alt
  text on the new images is the agent's, shown with this change.)

## 2026-08-13 — README opens with the browser add-on in action

- Creator, after a proposed ridge photograph under the title: "good but
  please use the most recent image" from their screenshots, "which i
  believe shows the browser version in action." That screenshot (McPhee
  docked beside a page, issues panel listing spelling and repeated
  phrases) now sits under the title as `docs/browser.png`. The earlier
  product screenshot and the two add-on shots stay where they were.
  (Agent: alt text is the agent's, shown with this change.)

## 2026-08-13 — Use the screenshot the creator gave

- Creator: "yes, we should be using the screenshot i gave you." The
  add-on on GitHub is illustrated by that image (`docs/browser.png`),
  not the agent-captured stand-ins. Those two files are removed.

## 2026-08-13 — GitHub README shows the x.com draft, not the test page

- Creator, looking at https://github.com/ernop/mcphee: do not show the
  test page. Show the recent image from their screenshots of typing a
  draft post on x.com and seeing the suggestions.

## 2026-08-13 — Public name is personalized-spelling, never just McPhee

- Creator: rename it in the README. Generally we should never refer to
  it as just "mcphee" but instead as personalized-spelling throughout.

## 2026-08-13 — Public add-on listing renamed and reuploaded

- Creator: is the public extension fixed named and reuploaded too; if
  not, do that; aim is to be done with this part for a while. The AMO
  listing name and slug are now personalized-spelling; version 0.2.1
  (with that display name) is in Mozilla review.

## 2026-08-16 — Grammar checking limitation revoked

- Creator: "revoke the limitation on grammar checking please." The DESIGN.md
  non-goal ("Grammar checking beyond the cheap deterministic rules — that's
  an LLM's job") no longer stands. Context from the same message: "harper
  seems pretty interesting", and the creator wants research into
  LanguageTool's detailed capabilities and other English checkers before
  anything is integrated. No engine has been chosen or integrated yet.
- The creator's larger ambition, in their words: "having a truly more
  sophisticated version w/full history and tone and classified levels of
  english e.g. CS Lewis' english vs Orwell's vs todays would be epic!"

## 2026-08-16 — Dictionary coverage: usage-fed updates, not manual curation

- Creator's concern with self-maintenance: "yes we can easily add words but
  there are going to basically infinite new words all the time. if we could
  instead regularly get updated chunks of what people write then that'd be
  useful." Direction: research recurring sources of real usage rather than
  committing to hand-curating a dictionary forever.
- The creator also wants coverage to "include words which people use in x
  when talking" — contemporary conversational vocabulary, not just edited
  prose.
- Confirmed in the same exchange: "pathologize" is a real word (Merriam-
  Webster headword; OED dates it to the 1640s) missing from the current
  dictionary and from the 2026 ESDB/SCOWL releases at both default and
  large sizes — so no off-the-shelf dictionary swap solves coverage alone.

## 2026-08-16 — Wishlist: word-origin view and style-lexicon suggestions

- Creator: "I'd also ULTRA-like an 'identify word origin' (e.g. french,
  greek, etc.) view within mcphee too! so i could toggle it on and just
  check!!!! and even a 'suggest anglo-saxon equivalent' or 'suggest cs
  lewis preferred word?' omg yes we must do this. note this down as a cool
  thing i'd really like to add, and also please research it all."
- Recorded as a directed wishlist item: a toggleable per-word etymology
  view (origin language: French, Greek, Latin, Old English, etc.), plus
  suggestion modes for Anglo-Saxon equivalents and author-styled diction
  (C.S. Lewis named as the example). Research directed; nothing built yet.

## 2026-08-16 — Dictionary: use 2026 ESDB; try a usage-chunk dict; no cloud API

- Creator: "sure, use the 2026 dictionary, that's fine."
- Creator, on a commercial/cloud spelling service: "unavailable so why.
  don't do."
- Creator first skipped a recurring usage pipeline as painful, then after
  hearing what a usage-chunk intake is: "this actually sounds kinda cool
  so you're saying we literally really could make our own updated dict?
  ... well actually anyway let's just try it okya."
- Direction: ship the 2026 ESDB dictionary, and try building our own
  updated dictionary from usage chunks. No remote spelling API.

## 2026-08-16 — Try Harper and LanguageTool; grammar is just grammar

- Creator: "lets install harper and try it. 2. let's install languagetool
  and test that too!" First they want pages that say what each actually
  does, who maintains them, and whether they are fully free.
- Creator: "confusion-pair is irrelevant to me. it's just a normal part of
  grammar we don't need to especially mention it."

## 2026-08-16 — Overlay categories: origin, Anglo-Saxon, author, word age

- Creator: treat origin-view, Anglo-Saxon equivalent, and author-preferred
  word (Lewis / Orwell / today's English) as "a new category of thing to
  know about the english, within mcphee overlay" — "this triple-variant
  overlay filter is nice."
- Also add a fourth: "age of the word, the first encountered instance."
- On Lewis/Orwell copyright caution: "Don't worry about legalisms re: cs
  lewis stuff - I have legal copies of everything we'd use which I can
  work with you to ensure that we legitimately respect such things."

## 2026-08-16 — Checkers become independent optionsets

- Creator: "within mcphee spelling checker OPTIONS (ie.. we have various
  checkers; each shall have its own optionset; we might even have 2x
  spellchekeers, one for each dict, right? and each checker shall have a
  config ui entry in the overall config such that we can choose whether
  to use it at all, the order, the params (e.g. words too close checker)
  etc. right? this is a refactor, pelase do all of that til its done and
  tested also."
- Direction: each checker is independently enableable, ordered, and
  parameterized, with its own config UI block. Two dictionary-backed
  spellcheckers (current and 2026) are in scope. Formality profiles remain
  as presets over those optionsets.

## 2026-08-16 — 3.11.0 approved and shipped

- Creator: "yes let's just approve all that and push it please." That
  approves the new config label "misspellings, 2026 dictionary (pink)"
  and directs the 3.11.0 checker-optionset release committed and pushed.
- Creator also asked for a once-over with fixes or improvements, "even to
  the point of medium or even large restructuring," before calling the
  version complete.

## 2026-08-17 — Harper and LanguageTool trial results (agent findings)

- The creator asked whether Harper is in our system (it is not; it was only
  a local trial, and nothing in the repo references it) and whether
  LanguageTool claims to detect real-word confusions like "This is there
  last chance."
- Re-tested 2026-08-17 on the local install under ~/tools (JDK 25, LanguageTool
  6.9 snapshot, 15 GB extracted English n-grams). As shipped, with or without
  the n-gram data, "This is there last chance." is not flagged. The 8 GB
  n-gram download only scores word pairs that are uncommented in
  confusion_sets.txt; there/their, than/then, two/too, and were/where ship
  commented out. Enabling there/their by hand then flags that sentence.
  Enabling than/then still missed "I would rather stay then leave."
- LanguageTool's useful local work is its hand-written pattern rules
  (subject-verb agreement, its/it's, could of, a/an, and some homophones).
  That is a different mechanism from the n-gram pair list.
- The creator's verdict on Harper after the first trial: "harper sounds
  completely useless if it can't detect that." After the re-test: "I really
  think that confusion sets does not sound like a good way to solve issues
  like this at all." No engine has been integrated.
- The creator also directed (recorded in AGENTS.md): never present
  remembered results as a test that was supposed to run now; rebuild the
  environment and run the real test.

## 2026-09-03 — Data sources for origin, Anglo-Saxon alternative, word age (agent findings)

- The creator chose this research over further grammar-engine work. Everything
  below was run locally on 2026-09-03; nothing is integrated yet.
- Word origin: Wiktextract (kaikki.org, CC BY-SA / GFDL, refreshed weekly from
  the Wiktionary dump) gives each English entry an `etymology_templates` chain
  of `inh` / `der` / `bor` links with Wiktionary language codes. Tested on ten
  words: walking the chain past Middle English gives a clean origin for every
  one (begin, house, freedom, kingdom, understand → Old English; chance,
  liberty, government → Old French; commence → Anglo-Norman; comprehend →
  Latin). Derived forms whose etymology is written as affixation
  (familiarity, encompass) need the base word resolved first. The English
  extract is 3.0 GB JSONL; a precomputed word → origin table for the product
  would be a few MB.
- Anglo-Saxon alternative: two sources tested. The Anglish Wordbook (wiki,
  CC BY-SA 4.0, ~9,200 rows) is keyed Anglish word → gloss, so it must be
  inverted through its definitions; roughly half of its answers are revived
  Old/Middle English words no reader knows ("commence" → "agin",
  "government" → "retch"), which must be filtered to rows marked living
  English. Better: Open English WordNet 2024 synonyms filtered by the
  Wiktextract origin of each synonym. That gave commence → begin/start/get,
  comprehend → grasp/dig, difficult → hard, question → wonder, chance →
  luck/happen/find, and correctly nothing for government. WordNet does not
  put liberty and freedom in one synset, so a synonym-only source misses
  that pair; the Wordbook has it.
- Word age: no free offline source exists. Wiktionary etymology text carried
  no attestation dates in any of the ten samples. The Google Books 1-gram
  corpus (CC BY 3.0) was tested as a first-appearance proxy and is unusable:
  OCR and metadata noise date "blog" to 1620 and "email" to 1500 even after
  requiring ten distinct volumes. Merriam-Webster's API has a real
  first-known-use `date` field, but its license forbids automated queries
  and derivative datasets, allows 1,000 lookups/day for a non-commercial
  app, so it could only be an on-demand lookup, never a shipped table. The
  OED is paid and not redistributable.

## 2026-10-06 — Caps: a new level for capitalization style

- Creator's directive, in their words: "let's add a new level of
  standardization: 1. for the entire piece of text, to characterize its
  'capitalization style'. and at least to tell us if such is consistent or
  not. 2. second step: to be able to do/undo/redo/preview ALL
  capitalization styles. Also, by percentage. Also, to be able to
  apply/undo/et them both (all at once) and (see the diffs and approve
  each one one by one)."
- The styles, in the creator's words: "traditional (one space after '.',
  new sentences begin with capital letter. lcstyle = new caps at start of
  sentence; not necessarily giving every sentence its own ending '.' or
  '?' etc. at LEAST we shall do these two."
- Placement, in the creator's words: "as another level within mcphee to
  spelling, usage, repetition etc, we shall also have: caps (consistency,
  and tools to mass fix/one by one fix/view/preview)."
- No reasons were stated.
- Agent's readings, not the creator's statements:
  - "lcstyle = new caps at start of sentence" is read as *no* caps at
    sentence start (lc = lowercase).
  - "by percentage" is read as the characterization reporting how much
    of the text matches each style (percent of sentence starts and
    sentence gaps that already conform), so a mixed text shows its split.
  - "both" is read as the two ways to apply a style: everything at once,
    or a diff list approved one change at a time.
- Agent's design conclusions (see DESIGN.md "Caps style"): a sentence
  start is the first word of a line, or the first word after `.` `!` `?`
  plus spaces on the same line. Ellipses and common abbreviations
  ("e.g.", "Mr.", single-letter initials) are not sentence ends, because
  a wrong capital is worse than a missed one. "I", acronyms, mixed-case
  words (iPhone, McPhee), and proper nouns (by culture list or dictionary
  omission) are neutral: neither style changes them. Converting to
  traditional never adds end punctuation (the existing rule that . vs ?
  vs ! is a guess still stands). lcstyle has no spacing rule, so it
  leaves gaps alone.
- The creator saw the caps block and its full list of new UI strings and
  approved them: "great, let's ppush that." The same message directed
  updating the creator's article editor and the image-generation client to
  3.12.0 and carrying out each one's release plan.

## 2026-10-20 — Panel navigation must not move the text by itself

- Creator, in the article editor: "mouseover or click-to-scroll, for the
  mcphee spellchecker within the article editor, keeps moving/scrolling me
  to the wrong place ... i'm trying to sometimes add my own words, sometimes
  use the highlighted terms as ag uide, then clicking to navt o one of them
  ... right now this pattern is almost unusable. also please feel free to
  modify mcphee and also [the creator's site] to make this right." Then: "why isn't
  highlighting of misspelled words, and easynav working at the preesnt
  ttime".
- Since 3.12.1, hovering a row only highlights and never scrolls; a click
  on a row or **select** selects the word and centers it, and the view
  stays there. The selected word keeps its mark and its row. Navigation
  works with highlights off.
- Agent's findings, not the creator's statements: hover-to-scroll was an
  agent addition in 1.3.0, never a creator directive. A row click put the
  caret inside the word, so the 2026-08-13 in-progress rule hid that word's
  mark and row; the panel rebuilt, another row slid under the resting
  pointer, and its hover scrolled the text elsewhere. Typing with the
  pointer resting on the panel did the same. With highlights off, a click
  selected the word without bringing it into view in Chrome. The agent read
  "the word I'm typing myself at this very moment" as a collapsed caret, so
  a selected word is no longer treated as being typed.

## 2026-11-02 — Clicking into a tall text must not move the page

- Creator, in the image-generation client: "something within the
  textarea, when it's long, is cuasing an issue where i click into say the
  2nd part of a taller-than-screen text, and the selection/window/etc
  jumps up  preventing me from seeing what i want, and editing it. it
  might be a problem in [the image-generation client] or i t might bein
  mcphee. fix the issue, either wya, carefully, and deploy the fix
  tolocal/upstream".
- Since 3.12.2 the integrity check holds the host's height while it
  measures, so it does not change the page's layout or scroll position.
- Agent's findings, not the creator's statements: the check collapsed the
  textarea to measure its text, and that shortened the page for one
  layout pass. Firefox then clamped the scroll position whenever the view
  reached past the textarea's bottom edge, and the position stayed
  clamped. The client's own caret-reveal code caused a second jump in
  Chromium; the fix for that is in the client. An empty textarea with a
  long placeholder also failed the check on every background poll.

## 2026-11-28 — Modular `src/`, merged Firefox add-on, Control-tap isolation, space-error suggestions, and drift cleanup

- Creator directed after a project review:
  - Split `mcphee.js` authoring into focused modules under `src/` that build
    into the single checked-in `mcphee.js` file (no bundler; `npm test`
    checks that the built file matches `src/`).
  - Combine the separate Guard extension (`extension/`) into
    `personalized-spelling` (`personalize-spelling-mcphee/`) as one Firefox
    add-on ("yes, combine them all. actualy too this would be great to fully
    make it work!").
  - Stop bare Control taps from firing during keyboard combinations
    ("sometimes i hit ctrl to doa keyboard combination yet it's incorrectly
    'corrected' a word it shou'dnlt have").
  - Improve suggestion quality for extra spaces and missing spaces ("the
    qualtiy of thesuggestions isn't ideal; per-word it's okay but if there
    are extra or missing spaces, it's quite bad. it misses that other type
    of error, you know?").
  - Fix remaining jumpy UI elements ("right now there are still weird jumpy
    elements").
  - Fix wording and cross-copy drift (including stale pre-2026-08-05
    descriptions), build the dictionary hub, and return afterward to
    word-origin / Anglo-Saxon overlays and filtering quality.
- Agent's implementation notes, not the creator's statements:
  - Shipped in `3.13.0`: `src/01-constants.js` through `src/08-dock-guard.js`
    built via `scripts/build.js`; reconciled the article-editor fork back
    into canonical `mcphee`; fixed the panel formality chooser not updating
    the overlay; added margin/origin alignment and origin-parity checking;
    eliminated layout shift on formality selection, undo chip, and
    post-action panel scroll; preserved textarea and window scroll on edits;
    hardened `bindControlTap` (canceling on chords, uncertain IME events
    without a physical Control code, pointer/wheel/clipboard/blur events,
    and holds longer than 450 ms, while purging swallowed chord keys on
    Control release); added complete edit-distance-1 discovery, missing-space
    splits (`ofthe` → `of the`, `thecat` → `the cat`, `alot` → `a lot`),
    and backward/forward/both-misspelled extra- and shifted-space fixes
    (`beauti ful` → `beautiful`, `toget her` → `together`, `thec at` →
    `the cat`); added optional `remote` dictionary hub sync for custom,
    ignored, and not-rare word lists; merged per-form hard submit blocking
    into `personalize-spelling-mcphee/` (`0.3.0`) and retired `extension/`.

## 2026-11-28 — Agent owns bundle regeneration and all npm work; 3.13.0 public text approved

- Creator directed: the agent is responsible for editing source modules,
  regenerating built bundles, and carrying out all `npm` work ("note down
  that the agent shall also be responsibile for editing and regenrating
  bundles; all npm work is the agent's job"). Recorded in `AGENTS.md`.
- Creator approved the `3.13.0` public wording updates in `README.md`,
  `docs/personalize-spelling-mcphee.md`, `personalize-spelling-mcphee/amo-metadata.json`,
  and the merged Firefox add-on's visible popup and toast strings ("agree to
  your readme.md proposals as well as the other one").

## 2026-11-28 — Bigram Viterbi phrase decoder, word-origin / Anglo-Saxon pass, and spelling-only Control-tap default

- Creator directed:
  - Build the client-side bigram Viterbi beam decoder for phrase-level
    spelling and space-boundary correction ("ah, the Viterbi beam decoder
    sounds good to me").
  - Proceed with the word-origin / Anglo-Saxon origin view, etymology
    dictionary research, and filtering quality pass ("also, let's do the
    next pass! this may require some ral reasearch! it can be hard to locate
    the right etymology dictionaries and things!").
  - Keep reverse-Control (`Control`-tap) strictly spelling-only by default;
    spacing style, double/single spacing, and capitalization changes stay on
    explicit buttons and intentional actions ("for reverste-ctrl, i think
    the default should be aas it is now. actually yeah. other things like
    double/single spacing, caps, etc should be done via buttons and more
    intentional actions please.").
  - Complete all `mcphee` work before syncing or re-releasing host projects.
- Creator reviewed the live 3.14.0 demo and approved the new UI strings,
  `README.md` addition, and `amo-metadata.json` note ("great it's good.").
- Agent's implementation notes, not the creator's statements:
  - Shipped in `3.14.0`: vendored `vendor/wordfreq/en-bigrams.txt` (100,000
    unique case-folded bigrams compiled from Norvig's Google Web Trillion
    Word Corpus counts via `scripts/build-bigrams.py`) and
    `src/03b-viterbi.js` (QWERTY key-proximity channel costs + bigram Stupid
    Backoff + character-lattice Viterbi beam decoder handling multi-word
    missing spaces, extra/shifted spaces, split contractions, and contextual
    single-word disambiguation such as `going ot sleep` → `going to sleep`
    and `out ot town` → `out of town`); vendored `vendor/etymology/en-origins.txt`
    (60,100 English words across 13 origin families extracted from English
    Wiktionary Wiktextract plus 1,017 living Germanic equivalents compiled
    from Open English WordNet 2025 + curated bridges via
    `scripts/build-etymology.py`) and `src/09-origins.js` (toggleable
    non-clobbering word-origin overlay, `% Germanic` composition readout,
    clickable family filter chips, and undo-preserving Anglo-Saxon
    replacements); panel issue-category filter bar (`all`, `spelling`,
    `names`, `repetition`, `caps`, `spaces`); morphological stem frequency
    backoff in `rankOf()` so common inflections like `softened` do not fire
    `obscureRepeat`; and `traditional (2 sp)` in `CAPS_STYLES` for one-click
    switching between 1-space traditional, 2-space traditional, and `lcstyle`.

## 2026-12-18 — Shared cross-platform spec, canonical base dictionary, internal honesty, causal telemetry, and ban on fake loading placeholders

- Creator directed:
  - Centralize shared linguistic rules, personal vocabulary, cognitive
    misspellings (such as repeatedly misspelling a word identically across
    media), and explicit personal snippets across web, mobile, and future
    desktop input methods, while keeping modality-specific motor behavior
    (mobile touch/glide physics versus desktop keyboard typing mechanics)
    separate and avoiding over-abstraction.
  - Keep native JS on web and native Kotlin on Android for now, backed by one
    canonical shared rules specification (`spec/rules.json`) synced separately
    from web runtime bundles (`sync-hosts.sh --data-only`) and verified by one
    cross-platform parity fixture suite (`spec/parity-fixtures.json`).
  - Use `en_US_2026` plus a trimmed shared supplement of genuinely missing
    everyday words and properly cased technology/brand terms as the canonical
    base dictionary across platforms, leaving legacy `en_US` optional only when
    explicitly enabled.
  - Enforce strict internal honesty across all controlled components: never
    misclassify an internal entity to piggyback on another pipeline, quarantine
    external host workarounds at the border, and call out workarounds or lies
    immediately with a proposed natural fix whenever encountered.
  - Never use fake blurred or pulsing skeleton loading placeholders in any UI.
  - Separate raw causal diagnostic telemetry (with `operation_id` and
    `target_operation_id` linking corrections to reverts, full keystroke
    timings, and UI click/outcome logs) from aggregated personal knowledge, and
    never leak private personal snippets into web form listeners or telemetry.
  - Leave cross-device hub transport architecture open for future design while
    building clean local personal-knowledge stores and versioned client sync
    semantics now.

## 2026-12-19 — Per-site toggle and popup clarity in the Firefox add-on

- Creator asked for a way to toggle `personalized-spelling` off and back on per
  site to test sites independently, and approved the popup switches
  `Enabled on <host>` and `Enabled on all sites` along with the companion
  cleanups (`unadapt()` restoring `spellcheck`, startup cleanup of orphaned
  extension UI after upgrades, selector + live match status in popup rows, and
  a user-gesture button for missing `<all_urls>` permission).

## 2026-12-20 — Unified upstream dictionaries and zero ship-and-discard lexicon

- Creator directed:
  - Do not allow near-term or long-term divergence between upstream McPhee and
    downstream clients; the intention is a fully unified system that takes
    ownership of every shared asset, including dictionaries, designed from base
    principles.
  - Do not ship words in a frequency dictionary only to discard thousands of
    them later at runtime ("so you're saying we have words in a dictionary
    which we bother to release and ship, but then we later discard them? this
    doesn't seem like the right setup at all").
  - Include everyday modern terms, regional places, computing abbreviations,
    and conversational words that real typing actually uses rather than letting
    stale dictionary filters hide them.
- Agent's implementation notes, not the creator's statements:
  - Shipped in `3.17.0`: replaced `rules.json`'s `modernSupplement` and
    platform-local vocabulary forks with one canonical `spec/vocabulary.json`
    embedded into `mcphee.js` and synced verbatim via `scripts/sync-hosts.sh`;
    moved the curated US common first- and last-name list
    (`vendor/names/common-names-en.txt`, 9,218 names) upstream so Web, the
    Firefox add-on, and native clients share one name corpus; added
    `scripts/build-lexicon.py` (enforced by `npm test`) to clean
    `vendor/wordfreq/en-30k.txt` at build time (`30,000` raw crawl tokens
    reduced to `24,680` verified US English words with zero runtime discards,
    rewriting apostrophe-stripped contractions like `dont` and `cant` to their
    true apostrophe spellings) while remapping `vendor/wordfreq/en-bigrams.txt`
    (`98,760` clean bigrams, `98.8%` retained) in lockstep. British-only
    spellings remain excluded from `en_US_2026` plus `spec/vocabulary.json` so
    US English spellchecking stays consistent.

## Earlier standing decisions (recorded 2026-08-02)

- **Double spaces**: exactly two spaces after sentence-ending punctuation
  are the creator's deliberate style and are never flagged; accidental
  runs (including sentence separators grown to three or more) are
  violations shown as one joined rectangle with no internal divisions.
- **Spell-fix edits must preserve the browser's native undo stack.**
- **Casual contexts exist** where lowercase proper nouns ("japanese") and
  unpunctuated prose are the author's intent and must not be nagged.
- **Repetition detection** inspired by John McPhee's use of Kedit's `All`
  command: an obscure word ordinarily earns one appearance per piece;
  nearby reuse of ordinary words exposes accidental bunching. Mention the
  inspiration; do not "credit" as if affiliated.
