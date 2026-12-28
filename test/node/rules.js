// Analysis rules: culture (curated list + dictionary-omission probes),
// ignore list, formality profiles, custom-dictionary precedence, and the
// base misspelling/space rules.
// Run: node test/node/rules.js  (from the repo root)
"use strict";
const H = require("./harness");

const sandbox = H.makeSandbox();

async function main() {
  const McPhee = sandbox.McPhee;
  const checker = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    freqUrl: "vendor/wordfreq/en-30k.txt",
    customDictStorageKey: "test_dict",
  });
  const kinds = (text, opts) => checker.analyze(text, opts).map(i => i.kind + ":" + i.value);

  // --- culture rule (curated list) ---
  const t1 = checker.analyze("the japanese visited usa last year.");
  H.ok(t1.some(i => i.kind === "culture" && i.value === "japanese" && i.expected === "Japanese"), "culture flags 'japanese' -> Japanese");
  H.ok(t1.some(i => i.kind === "culture" && i.value === "usa" && i.expected === "USA"), "culture flags 'usa' -> USA");
  H.ok(!checker.analyze("The Japanese visited the USA.").some(i => i.kind === "culture"), "properly cased forms not flagged");
  H.ok(!checker.analyze("the turkey and china plates were polished.").some(i => i.kind === "culture"), "ambiguous words (turkey/china) excluded");
  H.ok(!checker.analyze("the japanese visited.", { profile: "casual" }).some(i => i.kind === "culture"), "casual profile disables culture");
  H.ok(!checker.analyze("english people dont mind.").some(i => i.kind === "word" && i.value === "english"), "'english' is culture, not unknown-word");

  // --- culture by dictionary omission ---
  // The dictionary rejecting the lowercase form while knowing the cased
  // form IS the proof the word is a proper noun written lowercase.
  const c1 = checker.analyze("jupiter is bright on friday.");
  H.ok(c1.some(i => i.kind === "culture" && i.value === "jupiter" && i.expected === "Jupiter"), "omission probe: jupiter -> Jupiter");
  H.ok(c1.some(i => i.kind === "culture" && i.value === "friday" && i.expected === "Friday"), "omission probe: friday -> Friday");
  H.ok(!c1.some(i => i.kind === "word" && i.value === "jupiter"), "probed word is culture, not blue unknown");
  const c2 = checker.analyze("virginians eat turkey and polish china.");
  H.ok(c2.some(i => i.kind === "culture" && i.value === "virginians" && i.expected === "Virginians"), "omission probe: virginians -> Virginians");
  H.ok(c2.filter(i => i.kind === "culture").length === 1, "turkey/polish/china stay unflagged (lowercase forms are words)");
  const c3 = checker.analyze("that is ok with nasa.");
  H.ok(!c3.some(i => i.kind === "culture" && i.value === "ok"), "ok too short for the ALLCAPS probe");
  H.ok(c3.some(i => i.kind === "culture" && i.value === "nasa" && i.expected === "NASA"), "ALLCAPS probe: nasa -> NASA");
  H.ok(!checker.analyze("jupiter rises.", { profile: "casual" }).some(i => i.kind === "culture"), "casual profile still exempts probed culture");
  checker.ignoreWord("jupiter");
  H.ok(!checker.analyze("jupiter rises.").some(i => i.kind === "culture"), "ignore list silences probed culture");
  checker.unignoreWord("jupiter");

  // --- ignore list ---
  checker.ignoreWord("Helbro");
  H.ok(!checker.analyze("Helbro is here.").some(i => i.value === "Helbro"), "ignored word not flagged");
  H.ok(checker.listIgnoredWords().includes("helbro"), "ignore list stores lowercase");
  checker.unignoreWord("helbro");
  H.ok(checker.analyze("Helbro is here.").some(i => i.value === "Helbro"), "unignored word flagged again");
  checker.ignoreWord("a1"); checker.ignoreWord("b2");
  checker.unignoreAll();
  H.ok(checker.listIgnoredWords().length === 0, "unignoreAll clears the list");

  // --- ignore also silences culture ---
  checker.ignoreWord("japanese");
  H.ok(!checker.analyze("the japanese visited.").some(i => i.kind === "culture"), "ignored word skips culture flag too");
  checker.unignoreWord("japanese");

  // --- formality profiles map ---
  H.ok(sandbox.McPhee.profiles.standard.culture === true, "standard profile includes culture");
  H.ok(sandbox.McPhee.profiles.casual.culture === false, "casual profile excludes culture");
  H.ok(sandbox.McPhee.profiles.strict.sentenceCapitalization === true, "strict includes sentenceCapitalization");

  // --- custom dictionary beats culture, but does NOT silently exempt repetition ---
  checker.addCustomWord("usa");
  H.ok(!checker.analyze("usa is big.").some(i => i.kind === "culture"), "+dict word exempt from culture");
  checker.removeCustomWord("usa");

  checker.addCustomWord("quuxology");
  const customRep = "We studied quuxology yesterday and quuxology again today.";
  const customRepIssues = checker.analyze(customRep);
  H.ok(!customRepIssues.some(i => i.kind === "word"), "+dict custom word is accepted as valid spelling");
  H.ok(customRepIssues.some(i => (i.kind === "echo" || i.kind === "obscure") && i.value === "quuxology"),
    "+dict custom word is still flagged when repeated unless explicitly approved");
  checker.ignoreRepeat("quuxology");
  H.ok(!checker.analyze(customRep).some(i => i.kind === "echo" || i.kind === "obscure"),
    "explicit session ignoreRepeat approves repeating custom word for this writing");
  checker.unignoreRepeat("quuxology");
  H.ok(checker.analyze(customRep).some(i => (i.kind === "echo" || i.kind === "obscure") && i.value === "quuxology"),
    "unignoreRepeat restores repetition flagging for custom word");
  checker.markRepeatExempt("quuxology");
  H.ok(!checker.analyze(customRep).some(i => i.kind === "echo" || i.kind === "obscure"),
    "explicit markRepeatExempt approves repeating custom word across sessions");
  checker.unmarkRepeatExempt("quuxology");
  checker.removeCustomWord("quuxology");

  // --- contractions are stopwords for single-word repetition only ---
  const contractions = checker.analyze("We won't stay here and we won't go there.");
  H.ok(!contractions.some(i => i.kind === "obscure"
      || (i.kind === "echo" && !i.phraseWords)),
    "repeated contraction is never singled out as rare or echo");
  H.eq(contractions.filter(i => i.kind === "echo" && i.norm === "we won't").length, 2,
    "contraction still participates in an exact repeated phrase");

  // --- not-rare list: permanent exemption from the repetition detectors ---
  const rep = "The obstreperous crowd roared for hours. Some filler prose sits between the two uses here. An obstreperous mood returned.";
  H.ok(checker.analyze(rep).some(i => i.kind === "obscure" || i.kind === "echo"),
    "repeated rare word flagged before not-rare");
  checker.markNotRare("obstreperous");
  H.ok(!checker.analyze(rep).some(i => i.kind === "obscure" || i.kind === "echo"),
    "not-rare word exempt from obscure and echo");
  H.ok(checker.listNotRareWords().includes("obstreperou") || checker.listNotRareWords().includes("obstreperous"),
    "not-rare list keeps the word");
  checker.unmarkNotRare("obstreperous");
  H.ok(checker.listNotRareWords().length === 0, "unmarkNotRare removes it");
  // Apostrophe-stripped rank fallback: contractions resolve through their
  // stripped form (won't -> wont) before counting as unranked.
  H.ok(checker.rankOf("won't") !== null, "rankOf returns a value for contractions");

  // --- base rules still fire ---
  const t2 = kinds("teh cat   sat wierd.");
  H.ok(t2.some(k => k === "word:teh"), "misspelled still flagged");
  H.ok(t2.some(k => k.startsWith("doublespace:")), "triple space still flagged");

  H.finish();
}

main().catch(e => { console.error(e); process.exit(1); });
