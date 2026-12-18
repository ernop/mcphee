// Word-origin lookup, Anglo-Saxon living Germanic equivalents, originReport,
// non-clobbering origin overlay marks, family filtering, and morphological rank backoff.
// Run: node test/node/origins.js  (from the repo root)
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
    originsUrl: "vendor/etymology/en-origins.txt",
    customDictStorageKey: "origins_test_dict",
  });

  H.ok(sw.origins && sw.origins.wordToOrigin.size > 50000,
    "en-origins.txt loads over 50k words");
  H.ok(sw.availableCheckers().some(c => c.id === "origin"),
    "origin checker is available when originsUrl is loaded");
  H.ok(!sw.resolveRules().origin,
    "origin overlay is off by default in standard profile");

  // Core linguistic spot checks across families.
  H.eq(sw.wordOrigin("house").code, "oe", "house -> Old English");
  H.eq(sw.wordOrigin("freedom").code, "oe", "freedom -> Old English");
  H.eq(sw.wordOrigin("understand").code, "oe", "understand -> Old English");
  H.eq(sw.wordOrigin("walked").code, "oe", "walked -> Old English");
  H.eq(sw.wordOrigin("sky").code, "on", "sky -> Old Norse");
  H.eq(sw.wordOrigin("window").code, "on", "window -> Old Norse");
  H.eq(sw.wordOrigin("beef").code, "fr", "beef -> French");
  H.eq(sw.wordOrigin("government").code, "fr", "government -> French");
  H.eq(sw.wordOrigin("beautiful").code, "fr", "beautiful -> French");
  H.eq(sw.wordOrigin("interrogate").code, "la", "interrogate -> Latin");
  H.eq(sw.wordOrigin("comprehend").code, "la", "comprehend -> Latin");
  H.eq(sw.wordOrigin("democracy").code, "gr", "democracy -> Greek");
  H.eq(sw.wordOrigin("philosophy").code, "gr", "philosophy -> Greek");
  H.eq(sw.wordOrigin("photo").code, "gr", "photo -> Greek");
  H.eq(sw.wordOrigin("algebra").code, "ar", "algebra -> Arabic");
  H.eq(sw.wordOrigin("coffee").code, "ar", "coffee -> Arabic");
  H.eq(sw.wordOrigin("tsunami").code, "ja", "tsunami -> Japanese");
  H.eq(sw.wordOrigin("piano").code, "it", "piano -> Italian");
  H.eq(sw.wordOrigin("canyon").code, "es", "canyon -> Spanish");
  H.eq(sw.wordOrigin("sketch").code, "gm", "sketch -> Dutch / German");
  H.eq(sw.wordOrigin("narrative").code, "fr", "narrative -> French (not Old English via Middle Scots)");
  H.eq(sw.wordOrigin("subject").code, "fr", "subject -> French (calque of Greek does not reclassify as Greek)");
  H.eq(sw.wordOrigin("subjected").code, "fr", "subjected -> French");
  H.eq(sw.wordOrigin("object").code, "fr", "object -> French");
  H.eq(sw.wordOrigin("zero").code, "ar", "zero -> Arabic");

  // Living Germanic equivalents preserve casing and never suggest obsolete/slang/misclassified words.
  H.ok(sw.angloSuggestions("commence").includes("begin"), "commence -> begin");
  H.ok(sw.angloSuggestions("Commence").includes("Begin"), "Commence preserves title case");
  H.ok(sw.angloSuggestions("liberty").includes("freedom"), "liberty -> freedom");
  H.ok(sw.angloSuggestions("interrogate").includes("ask"), "interrogate -> ask");
  H.ok(sw.angloSuggestions("royal").includes("kingly"), "royal -> kingly");
  H.ok(sw.angloSuggestions("conquer").includes("overrun"), "conquer -> overrun");
  H.ok(!sw.angloSuggestions("defeat").includes("licking"), "defeat never suggests informal noun 'licking'");
  H.ok(!sw.angloSuggestions("story").includes("narrative"), "story never suggests Romance 'narrative' as Anglo-Saxon");
  H.eq(sw.angloSuggestions("house").length, 0, "native Old English words get no Anglo-Saxon swap");

  // originReport computes composition and collects suggestions.
  const prose = "The house will commence democracy to protect liberty.";
  const report = sw.originReport(prose);
  H.ok(report.knownWords >= 7, "originReport classifies prose words");
  H.ok(report.germanicPercent > 0 && report.germanicPercent < 100,
    "mixed prose reports non-trivial Germanic share");
  H.ok(report.suggestions.some(s => s.key === "commence"), "originReport lists commence");
  H.ok(report.suggestions.some(s => s.key === "liberty"), "originReport lists liberty");

  // Session dismissal hides a word from originReport suggestions.
  sw.ignoreOriginSuggestion("liberty");
  H.ok(!sw.originReport(prose).suggestions.some(s => s.key === "liberty"),
    "ignoreOriginSuggestion dismisses word for the session");

  // Overlay marks live in originMarks() separately from error issues[] and never overwrite misspellings.
  const withTypo = "The teh house will commence democracy.";
  H.eq(sw.originMarks(withTypo).length, 0,
    "origin marks stay off when origin checker is disabled");
  H.ok(!sw.analyze(withTypo, { checkers: { origin: { enabled: true } } }).some(i => i.kind === "origin"),
    "analyze() never injects non-error origin visualization tags into error issues[]");
  const withOrigin = sw.originMarks(withTypo, { checkers: { origin: { enabled: true } } });
  H.ok(withOrigin.some(i => i.kind === "origin" && i.value === "house" && i.originGroup === "oe"),
    "origin marks tag 'house' as Old English");
  H.ok(withOrigin.some(i => i.kind === "origin" && i.value === "commence" && i.originGroup === "fr"),
    "origin marks tag 'commence' as French");
  H.ok(withOrigin.some(i => i.kind === "origin" && i.value === "democracy" && i.originGroup === "gr"),
    "origin marks tag 'democracy' as Greek");
  H.ok(!withOrigin.some(i => i.kind === "origin" && i.value === "teh"),
    "origin marks never overwrite a misspelled word");

  const html = sw.renderHtml(withTypo, { checkers: { origin: { enabled: true } } });
  H.ok(html.includes('class="mcphee-mark-misspelled"') && html.includes('mcphee-mark-origin-oe')
    && html.includes('mcphee-mark-origin-fr') && html.includes('mcphee-mark-origin-gr'),
    "renderHtml emits both spelling marks and origin family marks");

  // Family filter restricts overlay marks to selected families only.
  const frOnly = sw.originMarks(withTypo, {
    checkers: { origin: { enabled: true } },
    originGroups: ["fr"],
  });
  H.eq(frOnly.map(i => i.value).join(","), "commence",
    "originGroups filter restricts overlay marks to selected families");

  // Undo-preserving origin replacement preserves case across occurrences.
  const s = H.fromNotation("Commence now. Let us commence today.|");
  const ta = sandbox.fakeTextarea(s.text, s.caret);
  H.ok(sw.applyOriginReplacement(ta, "commence", "begin"),
    "applyOriginReplacement applies through native undoable edit");
  H.eq(ta.value, "Begin now. Let us begin today.",
    "applyOriginReplacement preserves case on every occurrence");

  // Morphological rank backoff prevents everyday inflections of common words
  // from firing obscureRepeat while genuinely rare words stay flagged.
  H.ok(sw.rankOf("softened") < sw.obscureRank,
    "everyday inflection 'softened' inherits stem frequency below obscureRank");
  H.ok(sw.rankOf("obstreperously") > sw.obscureRank,
    "genuinely rare word 'obstreperously' remains obscure");

  // Failed originsUrl rejects loudly.
  const origFetch = sandbox.fetch;
  sandbox.fetch = (url) => {
    if (String(url).includes("does-not-exist.txt")) {
      return Promise.resolve({ ok: false, status: 404, text: () => Promise.resolve("") });
    }
    return origFetch(url);
  };
  let originErr = null;
  try {
    await McPhee.create({
      affUrl: "vendor/typo/en_US.aff",
      dicUrl: "vendor/typo/en_US.dic",
      originsUrl: "vendor/etymology/does-not-exist.txt",
    });
  } catch (e) {
    originErr = e;
  }
  sandbox.fetch = origFetch;
  H.ok(originErr && /404/.test(originErr.message),
    "failed originsUrl rejects loudly instead of degrading silently");

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
