// Corrections, space-boundary suggestions, Control-tap isolation, Unicode
// tokenization, sectionRank, fail-loud freqUrl, and remote dictionary sync.
// Run: node test/node/corrections.js  (from the repo root)
"use strict";
const H = require("./harness");

const sandbox = H.makeSandbox();

function makeEventHost() {
  const map = new Map();
  return {
    addEventListener(type, fn) {
      if (!map.has(type)) map.set(type, new Set());
      map.get(type).add(fn);
    },
    removeEventListener(type, fn) {
      if (map.has(type)) map.get(type).delete(fn);
    },
    dispatchEvent(ev) {
      if (map.has(ev.type)) map.get(ev.type).forEach((fn) => fn(ev));
    },
  };
}

async function main() {
  const McPhee = sandbox.McPhee;
  const sw = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    affUrl2026: "vendor/typo/en_US_2026.aff",
    dicUrl2026: "vendor/typo/en_US_2026.dic",
    freqUrl: "vendor/wordfreq/en-30k.txt",
    customDictStorageKey: "test_dict_corr",
  });

  // --- Unicode accented words and identifiers stay whole ---
  const unicodeIssues = sw.analyze("The naïve café résumé teh_var v2.");
  H.ok(!unicodeIssues.some((i) => i.value === "caf" || i.value === "na" || i.value === "ve"),
    "accented words are not split into ASCII fragments");
  H.ok(!unicodeIssues.some((i) => i.value === "teh_var" || i.value === "v2"),
    "identifiers with underscores or digits are not flagged");

  // --- Common typos never overridden by space-shifts ---
  H.eq(sw.localFix("go to teh café").text, "go to the café", "go to teh café fixes to go to the café");
  H.eq(sw.localFix("a teh cat").text, "a the cat", "a teh cat fixes to a the cat");
  H.eq(sw.localFix("no teh cat").text, "no the cat", "no teh cat fixes to no the cat");
  H.eq(sw.localFix("in teh cat").text, "in the cat", "in teh cat fixes to in the cat");

  // --- Missing-space suggestions and unambiguous splits ---
  H.eq(sw.suggest("ofthe", 3)[0], "of the", "ofthe suggests 'of the' first");
  H.eq(sw.pickCorrection("ofthe"), "of the", "ofthe auto-picks 'of the'");
  H.eq(sw.suggest("thecat", 3)[0], "the cat", "thecat suggests 'the cat' first");
  H.eq(sw.pickCorrection("thecat"), "the cat", "thecat auto-picks 'the cat'");
  H.eq(sw.suggest("alot", 3)[0], "a lot", "alot suggests 'a lot' first");
  H.eq(sw.pickCorrection("alot"), "a lot", "alot auto-picks 'a lot'");
  H.eq(sw.suggest("infront", 3)[0], "in front", "infront suggests 'in front' first");
  H.eq(sw.pickCorrection("infront"), "in front", "infront auto-picks 'in front'");
  H.eq(sw.pickCorrection("iam"), "I am", "iam auto-picks 'I am'");
  H.eq(sw.suggest("thisis", 3)[0], "this is", "thisis suggests 'this is' first");
  H.eq(sw.pickCorrection("thisis"), null, "thisis does not auto-mangle to thesis");
  H.eq(sw.suggest("aswell", 3)[0], "as well", "aswell suggests 'as well' first");
  H.eq(sw.pickCorrection("aswell"), null, "aswell does not auto-mangle to swell");

  // --- Extra-space and shifted-space pairs (backward, forward, both-misspelled) ---
  H.eq(sw.localFix("beauti ful").text, "beautiful", "both-misspelled extra space 'beauti ful' joins to beautiful");
  H.eq(sw.localFix("wi th").text, "with", "both-misspelled 'wi th' joins to with");
  H.eq(sw.localFix("th ecat").text, "the cat", "both-misspelled shifted space 'th ecat' fixes to the cat");
  H.eq(sw.localFix("abou t").text, "about", "stray trailing single letter 'abou t' joins to about");
  H.eq(sw.localFix("w ith").text, "with", "stray leading single letter 'w ith' joins to with");
  H.eq(sw.localFix("th e").text, "the", "stray trailing letter 'th e' joins to the");
  H.eq(sw.localFix("o fthe").text, "of the", "stray leading letter 'o fthe' shifts to of the");

  const togetIssue = sw.analyze("toget her").find((i) => i.value === "toget");
  H.ok(togetIssue && togetIssue.regionFix && togetIssue.regionFix.to === "together" && !togetIssue.regionFix.automatic,
    "forward pair 'toget her' attaches manual 'together' suggestion");
  H.eq(sw.localFix("toget her").text, "toget her", "localFix does not mangle 'toget her' into 'to get her'");

  const tomorIssue = sw.analyze("tomor row").find((i) => i.value === "tomor");
  H.ok(tomorIssue && tomorIssue.regionFix && tomorIssue.regionFix.to === "tomorrow" && !tomorIssue.regionFix.automatic,
    "forward pair 'tomor row' attaches manual 'tomorrow' suggestion");
  H.eq(sw.localFix("tomor row").text, "tomor row", "localFix does not mangle 'tomor row' into 'tumor row'");

  const thecIssue = sw.analyze("thec at").find((i) => i.value === "thec");
  H.ok(thecIssue && thecIssue.regionFix && thecIssue.regionFix.to === "the cat",
    "forward shifted space 'thec at' suggests 'the cat'");

  const rapyIssue = sw.analyze("the rapy").find((i) => i.value === "rapy");
  H.ok(rapyIssue && rapyIssue.regionFix && rapyIssue.regionFix.to === "therapy" && !rapyIssue.regionFix.automatic,
    "backward pair 'the rapy' stays a manual suggestion");
  H.eq(sw.localFix("the rapy").text, "the rapy", "localFix leaves 'the rapy' untouched");

  // --- 2-letter lowercase typos are not classified as chemical element proper nouns ---
  const thIssue = sw.analyze("on th table").find((i) => i.value === "th");
  H.ok(thIssue && thIssue.kind === "word" && thIssue.classification === "misspelled",
    "'th' is flagged misspelled rather than culture 'Th'");
  H.eq(sw.suggest("th", 3)[0], "the", "'th' suggests 'the' first");

  // --- ignoredWords honored by localFix and applyWordReplacement ---
  sw.ignoreWord("teh");
  H.eq(sw.localFix("teh adn").text, "teh and", "localFix honors ignoredWords");
  const taIgn = sandbox.fakeTextarea("teh", 3);
  H.eq(sw.applyWordReplacement(taIgn, "teh", "the"), false, "applyWordReplacement honors ignoredWords");
  sw.unignoreWord("teh");

  // --- Title case, curly apostrophe, and strict formal grammar ---
  H.eq(sw.localFix("Teh recieve").text, "The receive", "title-case curated typos preserve capitalization");
  H.eq(sw.localFix("Dr. hello", { profile: "strict" }).text, "Dr. hello",
    "strict sentence capitalization respects abbreviations");
  H.eq(sw.localFix("“hello.” “hello.”\n\nhello and i go.", { profile: "strict" }).text,
    "“Hello.” “Hello.”\n\nHello and I go.",
    "strict formal mode handles opening quotes, paragraphs, and pronoun I");

  // --- Apostrophe-dropped contractions and I' contractions ---
  for (const [typo, want] of [
    ["im", "I'm"], ["Im", "I'm"], ["ive", "I've"], ["Ive", "I've"],
    ["thats", "that's"], ["Thats", "That's"], ["youre", "you're"],
    ["havent", "haven't"], ["arent", "aren't"], ["hes", "he's"],
    ["shes", "she's"], ["theres", "there's"],
  ]) {
    H.eq(sw.classify(typo), "misspelled", `${typo} classifies as misspelled`);
    H.eq(sw.pickCorrection(typo), want, `${typo} auto-picks ${want}`);
    H.eq(sw.suggest(typo, 3)[0], want, `${typo} suggests ${want} first`);
  }
  H.eq(sw.classify("IM"), "unknown", "ALLCAPS IM stays unknown rather than misspelled");
  H.eq(sw.localFix("im late and Im tired but ive tried thats why youre right").text,
    "I'm late and I'm tired but I've tried that's why you're right",
    "localFix rewrites apostrophe-dropped contractions in standard mode");
  H.eq(sw.localFix("im glad ive got it", { profile: "casual" }).text,
    "I'm glad I've got it",
    "casual profile still fixes im -> I'm and ive -> I've");
  H.ok(sw.tokenOk("i'm") && sw.tokenOk("I'm"), "tokenOk accepts both i'm and I'm");
  H.eq(sw.localFix("Im home and im glad ive tried.").text, "I'm home and I'm glad I've tried.",
    "Title-case Im and Ive rewrite cleanly alongside lowercase im and ive");
  H.eq(sw.localFix("yes i'll go", { profile: "standard" }).text, "yes i'll go",
    "standard keeps valid lowercase dictionary tokens unchanged");
  const imHome = sw.decodePhraseWindow("imhome");
  H.ok(imHome.some((h) => h.text === "i'm home"),
    "decodePhraseWindow recovers missing space + apostrophe in i'm home");
  const twoMiss = sw.localFix("goin gto im").text;
  H.eq(twoMiss, "going to I'm", "multi-token cluster rewrite preserves I'm capitalization");

  // --- sectionRank skips disabled spell2026 when spell is reordered ---
  const ranks = sw.sectionRank({ checkers: { spell2026: { enabled: false, order: 0 }, spell: { enabled: true, order: 5 } } });
  H.eq(ranks.misspelled, 5, "sectionRank ignores disabled spell2026 when ordering misspelled");

  // --- bindControlTap isolation (chords, swallowed keyup, long hold, pointer/wheel) ---
  const winHost = makeEventHost();
  const docHost = makeEventHost();
  docHost.activeElement = null;
  docHost.hidden = false;
  sandbox.window.addEventListener = winHost.addEventListener;
  sandbox.window.removeEventListener = winHost.removeEventListener;
  sandbox.window.dispatchEvent = winHost.dispatchEvent;
  sandbox.document.addEventListener = docHost.addEventListener;
  sandbox.document.removeEventListener = docHost.removeEventListener;
  sandbox.document.dispatchEvent = docHost.dispatchEvent;

  let clock = 1000;
  function runTapScenario(steps, opts) {
    const area = sandbox.fakeTextarea("teh", 3);
    sandbox.document.activeElement = area;
    let fired = 0;
    const unbind = McPhee.bindControlTap(area, () => { fired++; }, { now: () => clock, ...(opts || {}) });
    const down = (p) => winHost.dispatchEvent(Object.assign(new sandbox.Event("keydown"), p));
    const up = (p) => winHost.dispatchEvent(Object.assign(new sandbox.Event("keyup"), p));
    steps({ area, down, up, winHost, docHost });
    unbind();
    return fired;
  }

  H.eq(runTapScenario(({ down, up }) => {
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    clock += 80;
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
  }), 1, "brief bare Control tap triggers once");

  H.eq(runTapScenario(({ down, up }) => {
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    clock += 600;
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
  }), 0, "holding Control past maxTapMs cancels (aborted shortcut)");

  H.eq(runTapScenario(({ down, up }) => {
    down({ key: "Control", code: "ControlRight", ctrlKey: true });
    down({ key: "Process", code: "ControlRight", ctrlKey: true });
    clock += 50;
    up({ key: "Control", code: "ControlRight", ctrlKey: false });
  }), 1, "IME Process with proven physical ControlRight code still applies");

  H.eq(runTapScenario(({ down, up }) => {
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    down({ key: "Process", code: "", ctrlKey: true });
    clock += 50;
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
  }), 0, "IME Process with empty physical code cancels to protect chords");

  H.eq(runTapScenario(({ down, up }) => {
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    down({ key: "x", code: "KeyX", ctrlKey: true });
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
    // No KeyX keyup (swallowed by browser shortcut); next bare tap must still work.
    clock += 100;
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    clock += 60;
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
  }), 1, "swallowed chord keyup does not poison subsequent bare Control taps");

  H.eq(runTapScenario(({ down, up, winHost }) => {
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    winHost.dispatchEvent(new sandbox.Event("wheel"));
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
  }), 0, "Ctrl+wheel zoom cancels tap");

  H.eq(runTapScenario(({ down, up, area }) => {
    down({ key: "Control", code: "ControlLeft", ctrlKey: true });
    area.dispatchEvent(new sandbox.Event("copy"));
    up({ key: "Control", code: "ControlLeft", ctrlKey: false });
  }), 0, "copy event cancels tap");

  // --- Fail-loud freqUrl ---
  const origFetch = sandbox.fetch;
  sandbox.fetch = (url) => {
    if (String(url).includes("missing-freq.txt")) {
      return Promise.resolve({ ok: false, status: 404, text: () => Promise.resolve("") });
    }
    return origFetch(url);
  };
  let freqRejected = false;
  try {
    await McPhee.create({
      affUrl: "vendor/typo/en_US.aff",
      dicUrl: "vendor/typo/en_US.dic",
      freqUrl: "vendor/wordfreq/missing-freq.txt",
    });
  } catch (err) {
    freqRejected = String(err.message).includes("404");
  }
  H.ok(freqRejected, "a failed freqUrl rejects loudly instead of degrading silently");

  // --- Remote dictionary hub sync (GET seed, POST delta, offline retry) ---
  const serverState = {
    words: ["anaphora"],
    ignored: ["helbro"],
    notRare: ["deliberate"],
  };
  let online = true;
  sandbox.fetch = (url, init) => {
    if (String(url) === "/api/mcphee/dict/") {
      if (!online) return Promise.reject(new Error("offline"));
      if (init && init.method === "POST") {
        const body = JSON.parse(init.body);
        const w = new Set(serverState.words);
        (body.add || []).forEach((x) => w.add(x));
        (body.remove || []).forEach((x) => w.delete(x));
        serverState.words = Array.from(w).sort();
        const ig = new Set(serverState.ignored);
        (body.ignoreAdd || []).forEach((x) => ig.add(x));
        (body.ignoreRemove || []).forEach((x) => ig.delete(x));
        serverState.ignored = Array.from(ig).sort();
        const nr = new Set(serverState.notRare);
        (body.notRareAdd || []).forEach((x) => nr.add(x));
        (body.notRareRemove || []).forEach((x) => nr.delete(x));
        serverState.notRare = Array.from(nr).sort();
      }
      return Promise.resolve({
        ok: true,
        json: () => Promise.resolve({
          updated: "2026-11-28T00:00:00Z",
          words: serverState.words.slice(),
          ignored: serverState.ignored.slice(),
          notRare: serverState.notRare.slice(),
        }),
      });
    }
    return origFetch(url, init);
  };

  const synced = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    customDictStorageKey: "test_remote_dict",
    autoSync: false,
    remote: { url: "/api/mcphee/dict/" },
  });
  synced.addCustomWord("localword");
  const r1 = await synced.syncRemote();
  H.ok(r1.ok, "initial remote sync succeeds");
  H.eq(r1.changed, true, "initial remote sync reports changed=true when pulling server additions");
  H.ok(synced.listCustomWords().includes("anaphora") && synced.listCustomWords().includes("localword"),
    "remote sync unions server and local custom words");
  H.ok(synced.listIgnoredWords().includes("helbro"), "remote sync pulls ignored words");
  H.ok(synced.listNotRareWords().includes("deliberate"), "remote sync pulls not-rare words");

  const r1Repeat = await synced.syncRemote();
  H.ok(r1Repeat.ok && r1Repeat.changed === false,
    "repeat remote sync reports changed=false when local state already matches server");

  online = false;
  synced.addCustomWord("offlineword");
  await new Promise((r) => setTimeout(r, 10));
  H.ok(!serverState.words.includes("offlineword"), "offline add stays local until reconnect");
  online = true;
  const r2 = await synced.syncRemote();
  H.ok(r2.ok && serverState.words.includes("offlineword"),
    "queued offline word flushes cleanly on next syncRemote");

  // Remote deletion by another device must NOT be resurrected by localSeed on next GET.
  serverState.words = serverState.words.filter((w) => w !== "localword");
  const r3 = await synced.syncRemote();
  H.ok(r3.ok && !synced.listCustomWords().includes("localword") && !serverState.words.includes("localword"),
    "subsequent GET honors remote deletion without resurrecting deleted words");

  // Mid-flight local edit queued while a POST is still in flight must NOT be wiped.
  let releasePost;
  const heldPost = new Promise((res) => { releasePost = res; });
  const prevFetch = sandbox.fetch;
  let postCount = 0;
  sandbox.fetch = (url, init) => {
    if (String(url) === "/api/mcphee/dict/" && init && init.method === "POST") {
      postCount++;
      if (postCount === 1) {
        return heldPost.then(() => prevFetch(url, init));
      }
    }
    return prevFetch(url, init);
  };
  synced.addCustomWord("inflight_first");
  const firstPostPromise = synced._syncInFlight;
  synced.addCustomWord("inflight_second");
  releasePost();
  await firstPostPromise;
  await synced.syncRemote();
  H.ok(serverState.words.includes("inflight_first") && serverState.words.includes("inflight_second"),
    "mid-flight mutations queued during POST are preserved and flushed");

  sandbox.fetch = origFetch;

  // Honest rankOf: marking a word not-rare never fabricates fake rank 1.
  const honestRankBefore = sw.rankOf("obstreperously");
  sw.markNotRare("obstreperously");
  H.eq(sw.rankOf("obstreperously"), honestRankBefore,
    "rankOf returns truthful corpus rank even after markNotRare");
  H.ok(sw.isNotRare("obstreperously"), "isNotRare reports explicit user exemption");
  sw.unmarkNotRare("obstreperously");

  // Personal cognitive typos and explicit private snippets (no telemetry leak).
  sw.setPersonalTypo("privelege", "privilege");
  H.eq(sw.localFix("That privelege matters.").text, "That privilege matters.",
    "personalTypos fixes user-specific cognitive misspelling");
  sw.removePersonalTypo("privelege");

  sw.setSnippet("myemail", "user@example.org", { isPrivate: true });
  sw.setSnippet("sig", "Best regards,", { isPrivate: false });
  H.eq(sw.matchSnippets("mye").length, 1, "matchSnippets finds private snippet when allowed");
  H.eq(sw.matchSnippets("mye", { allowPrivate: false }).length, 0,
    "matchSnippets excludes private snippets when allowPrivate=false");
  H.eq(sw.matchSnippets("si", { allowPrivate: false })[0].expansion, "Best regards,",
    "matchSnippets keeps non-private snippets when allowPrivate=false");
  sw.removeSnippet("myemail");
  sw.removeSnippet("sig");

  // --- onTelemetry callback for backward fix and word-list actions ---
  const telemEvents = [];
  sw.setTelemetryHandler((ev) => telemEvents.push(ev));
  const ta = sandbox.fakeTextarea("go to teh store ", 16);
  const fixRes = sw.applyNearestBackwardFix(ta);
  H.ok(fixRes.applied && ta.value === "go to the store ", "applyNearestBackwardFix still fixes teh -> the");
  sw.addCustomWord("telemword");
  sw.ignoreWord("telemign");
  sw.unignoreWord("telemign");
  sw.markNotRare("telemrare");
  sw.setTelemetryHandler(null);
  const kinds = telemEvents.map((e) => e.kind);
  H.ok(kinds.includes("backward_fix_accepted"), "onTelemetry emits backward_fix_accepted");
  const bf = telemEvents.find((e) => e.kind === "backward_fix_accepted");
  H.ok(bf && bf.before_word === "teh" && bf.after_word === "the" && bf.chosen_rank === 0,
    "backward_fix_accepted carries before_word, after_word, and chosen_rank");
  H.ok(bf && typeof bf.operation_id === "string" && bf.operation_id.startsWith("op_") && bf.modality === "web_editor",
    "telemetry events carry causal operation_id and modality");
  H.ok(kinds.includes("dict_add") && kinds.includes("dict_ignore")
    && kinds.includes("dict_unignore") && kinds.includes("dict_not_rare"),
    "onTelemetry emits dict_add, dict_ignore, dict_unignore, and dict_not_rare");

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
