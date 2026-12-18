// Lazy-loaded bidirectional etymology thesaurus, inflection handling, ancestry
// chains, contextual LLM response normalization, and fail-loud loading.
// Run: node test/node/thesaurus.js  (from the repo root)
"use strict";
const H = require("./harness");

const sandbox = H.makeSandbox();

function collectStratumTexts(res, stratumId) {
  const out = new Set();
  for (const s of (res && res.senses) || []) {
    for (const g of s.groups || []) {
      if (g.id === stratumId) {
        for (const it of g.items) out.add(it.text);
      }
    }
  }
  return out;
}

async function main() {
  const McPhee = sandbox.McPhee;
  const sw = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    affUrl2026: "vendor/typo/en_US_2026.aff",
    dicUrl2026: "vendor/typo/en_US_2026.dic",
    freqUrl: "vendor/wordfreq/en-30k.txt",
    originsUrl: "vendor/etymology/en-origins.txt",
    thesaurusUrl: "vendor/etymology/en-thesaurus.txt",
    customDictStorageKey: "thesaurus_test_dict",
  });

  // Lazy-loading guarantee: thesaurus is NOT loaded at McPhee.create() time.
  H.eq(sw.thesaurus, null, "thesaurus stays null until loadThesaurus() is called");

  await sw.loadThesaurus();
  H.ok(sw.thesaurus && sw.thesaurus.roots.size > 20000, "en-thesaurus.txt loads >20k root chains");
  H.ok(sw.thesaurus.verbs.size > 5000, "en-thesaurus.txt loads >5k verb inflection tables");

  // Past participle ("Britain was conquered") -> irregular participles overrun/overcome/overthrown.
  const part = sw.lookupSynonyms("conquered", { prevWord: "was" });
  H.eq(part.lemma, "conquer", "conquered lemmatizes to conquer");
  H.eq(part.slot, "part", "preceding auxiliary 'was' selects past participle slot");
  H.eq(part.origin.code, "fr", "conquer entry origin is French");
  H.eq(part.origin.deepCode, "la", "conquer deep origin is Latin");
  H.ok(part.origin.ancestry.includes("Old French") && part.origin.ancestry.includes("Latin"),
    "conquer ancestry chain shows Old French and Latin (" + part.origin.ancestry + ")");
  const partGerm = collectStratumTexts(part, "germanic");
  const partRom = collectStratumTexts(part, "romance");
  H.ok(partGerm.has("overrun") && partGerm.has("overcome") && partGerm.has("overthrown"),
    "past participle 'conquered' offers Germanic participles (got " + Array.from(partGerm).join(",") + ")");
  H.ok(partRom.has("subdued") && partRom.has("captured"),
    "past participle 'conquered' offers Romance participles (got " + Array.from(partRom).join(",") + ")");

  // Simple past ("Rome conquered Britain") -> irregular past forms overran/overcame/overthrew.
  const past = sw.lookupSynonyms("conquered", { prevWord: "rome" });
  H.eq(past.slot, "past", "non-auxiliary context selects simple past slot");
  const pastGerm = collectStratumTexts(past, "germanic");
  H.ok(pastGerm.has("overran") && pastGerm.has("overcame") && pastGerm.has("overthrew"),
    "simple past 'conquered' offers irregular past tenses (got " + Array.from(pastGerm).join(",") + ")");

  // Bidirectional: Germanic headword ("beaten") surfaces Romance alternatives.
  const beaten = sw.lookupSynonyms("beaten", { prevWord: "was" });
  H.eq(beaten.lemma, "beat", "beaten lemmatizes to beat");
  H.eq(beaten.origin.code, "oe", "beat origin is Old English");
  H.ok(collectStratumTexts(beaten, "romance").has("vanquished"),
    "Germanic 'beaten' bidirectionally offers Romance 'vanquished'");

  // Noun plural inflection ("stories" -> "tales", "narratives", "accounts").
  const stories = sw.lookupSynonyms("stories", { prevWord: "the" });
  H.eq(stories.lemma, "story", "stories lemmatizes to story");
  H.eq(stories.slot, "plural", "stories resolves to plural slot");
  H.ok(collectStratumTexts(stories, "germanic").has("tales"),
    "plural 'stories' inflects Germanic 'tale' -> 'tales'");
  H.ok(collectStratumTexts(stories, "romance").has("narratives"),
    "plural 'stories' inflects Romance 'narrative' -> 'narratives'");

  // Comparative adjective inflection ("happier" -> "gladder" / "merrier").
  const happier = sw.lookupSynonyms("happier", { prevWord: "felt" });
  H.eq(happier.lemma, "happy", "happier lemmatizes to happy");
  H.eq(happier.slot, "comp", "happier resolves to comparative slot");
  H.ok(collectStratumTexts(happier, "germanic").has("merrier") || collectStratumTexts(happier, "germanic").has("gladder"),
    "comparative 'happier' inflects Germanic alternatives");

  // Casing preservation ("CONQUERED" -> ALL CAPS).
  const caps = sw.lookupSynonyms("CONQUERED", { prevWord: "WAS" });
  H.ok(collectStratumTexts(caps, "germanic").has("OVERRUN"), "ALL CAPS input preserves ALL CAPS output");

  // Contextual LLM normalization re-verifies origins against Wiktionary (correcting model mislabels).
  sw.setContextualSynonymsHandler(async () => JSON.stringify({
    germanic: ["subjugated", "overrun"],
    romance: ["beaten", "vanquished"],
    greek: [],
    other: [],
  }));
  const ctxRes = await sw.lookupContextualSynonyms({
    word: "conquered",
    sentence: "Britain was conquered.",
    slot: "part",
    slotLabel: "past participle",
  });
  const ctxGerm = new Set((ctxRes.groups.find(g => g.id === "germanic") || { items: [] }).items.map(i => i.text));
  const ctxRom = new Set((ctxRes.groups.find(g => g.id === "romance") || { items: [] }).items.map(i => i.text));
  H.ok(ctxGerm.has("overrun") && ctxGerm.has("beaten") && !ctxGerm.has("subjugated"),
    "contextual AI re-classifies 'beaten' into Germanic and removes Romance 'subjugated' from Germanic");
  H.ok(ctxRom.has("subjugated") && ctxRom.has("vanquished") && !ctxRom.has("beaten"),
    "contextual AI re-classifies 'subjugated' into Romance");

  // Unconfigured contextual AI fails loudly instead of silently returning empty.
  sw.setContextualSynonymsHandler(null);
  let aiErr = null;
  try {
    await sw.lookupContextualSynonyms({ word: "conquered", sentence: "Britain was conquered." });
  } catch (e) {
    aiErr = e;
  }
  H.ok(aiErr && /not configured/i.test(aiErr.message),
    "unconfigured contextual AI fails loudly");

  // Failed thesaurusUrl rejects loudly and clears the failed promise so retry works.
  const origFetch = sandbox.fetch;
  sandbox.fetch = (url) => {
    if (String(url).includes("missing-thesaurus.txt")) {
      return Promise.resolve({ ok: false, status: 404, text: () => Promise.resolve("") });
    }
    return origFetch(url);
  };
  const swBad = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    thesaurusUrl: "vendor/etymology/missing-thesaurus.txt",
  });
  let loadErr = null;
  try {
    await swBad.loadThesaurus();
  } catch (e) {
    loadErr = e;
  }
  sandbox.fetch = origFetch;
  H.ok(loadErr && /404/.test(loadErr.message),
    "failed thesaurusUrl rejects loudly instead of returning empty");

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
