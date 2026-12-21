// Executes the shared cross-platform parity fixture suite (spec/parity-fixtures.json)
// against Web McPhee. Android Kotlin executes the exact same JSON file via
// CrossPlatformParityTest.kt so Web and Android rules cannot drift silently.
// Run: node test/node/parity.js  (from the repo root)
"use strict";
const fs = require("fs");
const path = require("path");
const H = require("./harness");

const sandbox = H.makeSandbox();
const fixturesPath = path.join(__dirname, "..", "..", "spec", "parity-fixtures.json");
const fixtures = JSON.parse(fs.readFileSync(fixturesPath, "utf8"));

async function main() {
  const McPhee = sandbox.McPhee;
  const sw = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    affUrl2026: "vendor/typo/en_US_2026.aff",
    dicUrl2026: "vendor/typo/en_US_2026.dic",
    freqUrl: "vendor/wordfreq/en-30k.txt",
    bigramUrl: "vendor/wordfreq/en-bigrams.txt",
    namesUrl: "vendor/names/common-names-en.txt",
    originsUrl: "vendor/etymology/en-origins.txt",
    thesaurusUrl: "vendor/etymology/en-thesaurus.txt",
    customDictStorageKey: "parity_test_dict",
  });

  // 1. localFix cases
  for (const tc of fixtures.localFixCases) {
    const res = sw.localFix(tc.text, { profile: tc.profile || "standard" });
    H.eq(res.text, tc.expected, `parity localFix [${tc.id}]`);
  }

  // 2. Dictionary and classification cases
  for (const tc of fixtures.dictionaryAndClassificationCases) {
    const opts = { profile: tc.profile || "standard" };
    if (tc.useCoreExclusions) opts.exclude = McPhee.coreExclusions();
    const issues = sw.analyze(tc.text, opts);
    for (const forbidden of tc.mustNotContainKinds || []) {
      H.ok(!issues.some((i) => i.kind === forbidden),
        `parity dict [${tc.id}] must not contain kind=${forbidden} (got ${JSON.stringify(issues.map((i) => i.kind + ":" + i.value))})`);
    }
    for (const want of tc.expectedIssueValues || []) {
      const match = issues.find((i) => i.kind === want.kind && i.value === want.value
        && (!want.expected || i.expected === want.expected));
      H.ok(!!match, `parity dict [${tc.id}] expects ${want.kind}:${want.value}${want.expected ? "->" + want.expected : ""}`);
    }
  }

  // 3. Sentence boundary and caps cases
  for (const tc of fixtures.sentenceBoundaryAndCapsCases) {
    const issues = sw.analyze(tc.text, { profile: tc.profile || "standard" });
    for (const forbidden of tc.mustNotContainKinds || []) {
      H.ok(!issues.some((i) => i.kind === forbidden),
        `parity sentence [${tc.id}] must not contain kind=${forbidden}`);
    }
    for (const want of tc.expectedIssueValues || []) {
      H.ok(issues.some((i) => i.kind === want.kind && i.value === want.value),
        `parity sentence [${tc.id}] expects ${want.kind}:${want.value}`);
    }
    if (typeof tc.expectedDoubleSpaceCount === "number") {
      const ds = issues.filter((i) => i.kind === "doublespace");
      H.eq(ds.length, tc.expectedDoubleSpaceCount, `parity sentence [${tc.id}] doublespace count`);
    }
  }

  // 4. Morphology and repetition cases
  for (const tc of fixtures.morphologyAndRepetitionCases) {
    const issues = sw.analyze(tc.text, { profile: tc.profile || "standard" });
    for (const forbidden of tc.mustNotContainKinds || []) {
      H.ok(!issues.some((i) => i.kind === forbidden),
        `parity morph [${tc.id}] must not contain kind=${forbidden}`);
    }
    for (const want of tc.expectedIssueValues || []) {
      H.ok(issues.some((i) => i.kind === want.kind && i.value === want.value),
        `parity morph [${tc.id}] expects ${want.kind}:${want.value}`);
    }
  }

  // 5. Word origin cases
  for (const tc of fixtures.wordOriginCases) {
    const info = sw.wordOrigin(tc.word);
    H.ok(info && info.code === tc.expectedCode && info.germanic === tc.expectedGermanic,
      `parity origin [${tc.word}] -> ${tc.expectedCode} (germanic=${tc.expectedGermanic})`);
  }

  // 6. Personal cognitive typo cases
  for (const tc of fixtures.personalTypoCases) {
    const entries = Object.entries(tc.personalTypos || {});
    entries.forEach(([w, r]) => sw.setPersonalTypo(w, r));
    const res = sw.localFix(tc.text, { profile: tc.profile || "standard" });
    entries.forEach(([w]) => sw.removePersonalTypo(w));
    H.eq(res.text, tc.expected, `parity personalTypo [${tc.id}]`);
  }

  // 7. Lazy-loaded bidirectional etymology thesaurus cases
  await sw.loadThesaurus();
  for (const tc of fixtures.thesaurusCases || []) {
    const res = sw.lookupSynonyms(tc.word, { prevWord: tc.prevWord || "" });
    H.ok(!!res, `parity thesaurus [${tc.id}] returned result`);
    H.eq(res.lemma, tc.expectedLemma, `parity thesaurus [${tc.id}] lemma`);
    H.eq(res.slot, tc.expectedSlot, `parity thesaurus [${tc.id}] slot`);
    H.ok(res.origin && res.origin.code === tc.expectedOriginCode,
      `parity thesaurus [${tc.id}] origin code=${tc.expectedOriginCode} (got ${res.origin && res.origin.code})`);
    if (tc.expectedDeepCode) {
      H.eq(res.origin.deepCode, tc.expectedDeepCode, `parity thesaurus [${tc.id}] deepCode`);
    }
    const byStratum = {};
    for (const s of res.senses) {
      for (const g of s.groups) {
        if (!byStratum[g.id]) byStratum[g.id] = new Set();
        for (const it of g.items) byStratum[g.id].add(it.text);
      }
    }
    for (const [stratum, wantedList] of Object.entries(tc.expectInStratum || {})) {
      const gotSet = byStratum[stratum] || new Set();
      for (const wanted of wantedList) {
        H.ok(gotSet.has(wanted),
          `parity thesaurus [${tc.id}] stratum=${stratum} contains '${wanted}' (got ${Array.from(gotSet).slice(0, 12).join(",")})`);
      }
    }
  }

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
