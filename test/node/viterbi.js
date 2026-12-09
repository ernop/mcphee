// Phrase-level bigram Viterbi beam decoder, QWERTY-weighted channel costs,
// context disambiguation, and Control-tap spelling-only boundary.
// Run: node test/node/viterbi.js  (from the repo root)
"use strict";
const H = require("./harness");

const sandbox = H.makeSandbox();

async function main() {
  const McPhee = sandbox.McPhee;
  const sw = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    affUrl2026: "vendor/typo/en_US_2026.aff",
    dicUrl2026: "vendor/typo/en_US_2026.dic",
    freqUrl: "vendor/wordfreq/en-30k.txt",
    bigramUrl: "vendor/wordfreq/en-bigrams.txt",
    customDictStorageKey: "viterbi_test_dict",
  });

  H.ok(sw.bigrams && sw.bigrams.size > 50000, "en-bigrams.txt loads over 50k bigrams");
  H.ok(sw.lmCost("going", "to") < sw.lmCost("going", "of") - 5,
    "bigram LM strongly prefers 'going to' over 'going of'");
  H.ok(sw.lmCost("out", "of") < sw.lmCost("out", "to"),
    "bigram LM prefers 'out of' over 'out to'");

  // Context-disambiguated single-word corrections where unigrams are ambiguous.
  H.eq(sw.localFix("I am going ot sleep.").text, "I am going to sleep.",
    "bigram context disambiguates 'going ot sleep' -> 'going to sleep'");
  H.eq(sw.localFix("She went out ot town.").text, "She went out of town.",
    "bigram context disambiguates 'out ot town' -> 'out of town'");
  H.eq(sw.localFix("He lives ni London.").text, "He lives in London.",
    "bigram context disambiguates 'lives ni London' -> 'lives in London'");

  // Multi-token phrase-level spacing and shifted-space clusters.
  H.eq(sw.localFix("thequick brownfox jumped.").text, "the quick brown fox jumped.",
    "Viterbi splits consecutive multi-word missing-space tokens");
  H.eq(sw.localFix("We met inthemiddle of the road.").text, "We met in the middle of the road.",
    "Viterbi splits 3-word missing-space run 'inthemiddle'");
  H.eq(sw.localFix("Wait in th ehouse now.").text, "Wait in the house now.",
    "Viterbi fixes shifted space 'th ehouse' -> 'the house'");
  H.eq(sw.localFix("I do nt know why.").text, "I don't know why.",
    "Viterbi merges split contraction 'do nt' -> \"don't\"");
  H.eq(sw.localFix("She is goin gto the park.").text, "She is going to the park.",
    "Viterbi fixes shifted space 'goin gto' -> 'going to'");
  H.eq(sw.localFix("What a beauti ful day.").text, "What a beautiful day.",
    "Viterbi joins 'beauti ful' -> 'beautiful'");

  // Direct decodePhraseWindow API checks.
  const decoded = sw.decodePhraseWindow("thequick brownfox");
  H.ok(decoded.length > 0 && decoded[0].text === "the quick brown fox",
    "decodePhraseWindow returns 'the quick brown fox' as top hypothesis");

  // Precision safeguards: never corrupt curated typos or uncertain valid-word joins.
  H.eq(sw.localFix("go to teh house").text, "go to the house",
    "Viterbi never overrides COMMON_TYPOS ('go to teh' -> 'go to the')");
  H.eq(sw.localFix("the rapy").text, "the rapy",
    "Viterbi leaves ambiguous valid-word join 'the rapy' manual");
  H.eq(sw.localFix("happines").text, "happiness",
    "Viterbi single-token pre-gate preserves normal single-word fixes like 'happines'");

  // Typing performance and isolation checks: renderHtml, decodePhraseWindow,
  // _contextualRank, and typing-word caret spans never trigger Hunspell d.suggest().
  let suggestCalls = 0;
  const origSuggest = sw.dict.suggest;
  const orig2026Suggest = sw.dicts.y2026.suggest;
  sw.dict.suggest = function () { suggestCalls++; return origSuggest.apply(this, arguments); };
  sw.dicts.y2026.suggest = function () { suggestCalls++; return orig2026Suggest.apply(this, arguments); };
  try {
    const typingSample = "A highly detailed photograph of a cathedral illuminating cobblestones.";
    for (let i = 1; i <= typingSample.length; i++) {
      sw.renderHtml(typingSample.slice(0, i), { caret: i, profile: "standard" });
    }
    H.eq(suggestCalls, 0, "character-by-character renderHtml never calls Hunspell d.suggest()");

    sw.decodePhraseWindow("illuminatin cobbleston");
    sw._contextualRank("ot", "going", "sleep", sw._dictsFor());
    H.eq(suggestCalls, 0, "decodePhraseWindow and _contextualRank never call Hunspell d.suggest()");

    const partialAtCaret = sw.analyze("I am going ot sleep and illuminatin", { caret: 35, profile: "standard" });
    const earlierFix = partialAtCaret.find((it) => it.value === "ot");
    H.ok(earlierFix && earlierFix.contextFix && earlierFix.contextFix.to === "to",
      "analyze({ caret }) keeps Viterbi fixes for completed earlier words");
    H.ok(!partialAtCaret.some((it) => it.value === "illuminatin"),
      "analyze({ caret }) suppresses the in-progress word at the caret");

    // Panel suggestion lookup uses the fast bitmask edit-distance-2 index and never calls Hunspell d.suggest().
    H.ok(sw.suggest("coronagraph", 5).includes("chronograph"),
      "indexed suggest finds edit-distance-2 match for coronagraph");
    H.ok(sw.suggest("notifieded", 5).includes("notified"),
      "indexed suggest finds edit-distance-2 match for notifieded");
    H.ok(sw.suggest("posssible", 5).includes("possible"),
      "indexed suggest finds edit-distance-1/2 match for posssible");
    sw.suggest("fone", 5);
    H.eq(suggestCalls, 0, "Checker.suggest on real Typo dictionaries never calls Hunspell d.suggest()");
  } finally {
    sw.dict.suggest = origSuggest;
    sw.dicts.y2026.suggest = orig2026Suggest;
  }

  // Control-tap stays spelling-only by default (creator decision 2026-11-28):
  // it fixes context-disambiguated misspellings and space slips, but never
  // alters double spaces, culture words, or caps departures.
  const s1 = H.fromNotation("I am going ot sleep.|");
  const ta1 = sandbox.fakeTextarea(s1.text, s1.caret);
  H.ok(sw.applyNearestBackwardFix(ta1).applied, "Control-tap applies bigram-disambiguated spelling fix");
  H.eq(ta1.value, "I am going to sleep.", "Control-tap turns 'going ot sleep' into 'going to sleep'");

  const s2 = H.fromNotation("He  walked in japanese style.|");
  const ta2 = sandbox.fakeTextarea(s2.text, s2.caret);
  H.ok(!sw.applyNearestBackwardFix(ta2).applied,
    "Control-tap stays spelling-only and skips doublespace and culture issues");
  H.eq(ta2.value, "He  walked in japanese style.",
    "Control-tap leaves non-spelling issues untouched");

  // Failed bigramUrl fails loudly.
  const origFetch = sandbox.fetch;
  sandbox.fetch = (url) => {
    if (String(url).includes("does-not-exist.txt")) {
      return Promise.resolve({ ok: false, status: 404, text: () => Promise.resolve("") });
    }
    return origFetch(url);
  };
  let bigramErr = null;
  try {
    await McPhee.create({
      affUrl: "vendor/typo/en_US.aff",
      dicUrl: "vendor/typo/en_US.dic",
      freqUrl: "vendor/wordfreq/en-30k.txt",
      bigramUrl: "vendor/wordfreq/does-not-exist.txt",
    });
  } catch (e) {
    bigramErr = e;
  }
  sandbox.fetch = origFetch;
  H.ok(bigramErr && /404/.test(bigramErr.message),
    "failed bigramUrl rejects loudly instead of degrading silently");

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
