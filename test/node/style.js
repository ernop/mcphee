// Executes the shared personal-style conformance suite (spec/style-conformance-tests.json)
// against Web McPhee. Android Kotlin executes the exact same JSON file via
// PersonalStyleConformanceTest.kt so Web and Android style rules stay in lockstep.
"use strict";
const fs = require("fs");
const path = require("path");
const H = require("./harness");

const sandbox = H.makeSandbox();
const fixturesPath = path.join(__dirname, "..", "..", "spec", "style-conformance-tests.json");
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
    customDictStorageKey: "style_conformance_test_dict",
  });

  // 1. Save-time conflict & cycle validation
  for (const tc of fixtures.validationCases) {
    const res = McPhee.PersonalStyle.validate(tc.bundle);
    H.eq(res.valid, tc.expectValid, `style validation [${tc.id}] valid`);
    if (!tc.expectValid && tc.expectedErrorCode) {
      H.ok(
        res.errors.some((e) => e.code === tc.expectedErrorCode),
        `style validation [${tc.id}] expects error=${tc.expectedErrorCode}, got ${JSON.stringify(res.errors)}`
      );
    }
  }

  // 2. Protected punctuated forms
  for (const tc of fixtures.protectedFormCases) {
    sw.setPersonalStyle(tc.bundle, { persist: false });
    const opts = { profile: tc.profile || "standard" };
    if (tc.useCoreExclusions) opts.exclude = McPhee.coreExclusions();
    const spans = sw.findProtectedSpans(tc.text, opts);
    H.eq(
      JSON.stringify(spans.map((s) => ({ start: s.start, end: s.end, text: s.text }))),
      JSON.stringify(tc.expectedProtectedSpans),
      `style protected spans [${tc.id}]`
    );
    const issues = sw.analyze(tc.text, opts);
    for (const forbidden of tc.mustNotContainKinds || []) {
      H.ok(
        !issues.some((i) => i.kind === forbidden || i.classification === forbidden),
        `style protected [${tc.id}] must not contain ${forbidden}, got ${JSON.stringify(issues)}`
      );
    }
  }

  // 3. Profile-scoped preferred form rules
  for (const tc of fixtures.preferredFormCases) {
    sw.setPersonalStyle(tc.bundle, { persist: false });
    const opts = { profile: tc.profile || "standard" };
    const issues = sw.analyze(tc.text, opts).filter((i) => i.kind === "style_preference");
    H.eq(
      JSON.stringify(issues.map((i) => ({ kind: i.kind, value: i.value, expected: i.expected, automatic: !!i.automatic }))),
      JSON.stringify(tc.expectedIssues),
      `style preferred issues [${tc.id}]`
    );
    if (typeof tc.expectedLocalFix === "string") {
      const fixed = sw.localFix(tc.text, opts);
      H.eq(fixed.text, tc.expectedLocalFix, `style preferred localFix [${tc.id}]`);
    }
  }

  // 4. Document-level consistency checks
  for (const tc of fixtures.consistencyCases) {
    sw.setPersonalStyle(tc.bundle, { persist: false });
    const opts = { profile: tc.profile || "standard" };
    const issues = sw.analyze(tc.text, opts).filter((i) => i.kind === "style_consistency");
    H.eq(
      JSON.stringify(issues.map((i) => ({ kind: i.kind, value: i.value, expected: i.expected, automatic: !!i.automatic }))),
      JSON.stringify(tc.expectedIssues),
      `style consistency issues [${tc.id}]`
    );
  }

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
