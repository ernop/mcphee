// Hardening regressions for WASM instance ownership, handle lifecycle,
// malformed assets, astral empty-regex safety, core URL exclusions,
// thesaurus stats refresh, and mid-GET remote sync races.
// Run: node test/node/wasm-hardening.js  (from the repo root)
"use strict";
const fs = require("fs");
const path = require("path");
const H = require("./harness");

const sandbox = H.makeSandbox();
const wasmBuf = fs.readFileSync(path.join(H.root, "mcphee_core.wasm"));

async function main() {
  const McPhee = sandbox.McPhee;
  const baseFetch = sandbox.fetch;

  const customMap = {
    "dictA.aff": "SET UTF-8\n",
    "dictA.dic": "1\nalphaonly\n",
    "dictB.aff": "SET UTF-8\n",
    "dictB.dic": "1\nbetaonly\n",
    "empty.aff": "SET UTF-8\n",
    "empty.dic": "0\n",
  };
  let remoteGetResolve = null;
  const remoteLog = [];

  sandbox.fetch = (url, opts) => {
    const s = String(url);
    if (s.startsWith("mcphee_core.wasm?")) {
      return Promise.resolve({
        ok: true,
        status: 200,
        arrayBuffer: () => Promise.resolve(wasmBuf.buffer.slice(wasmBuf.byteOffset, wasmBuf.byteOffset + wasmBuf.byteLength)),
      });
    }
    if (Object.prototype.hasOwnProperty.call(customMap, s)) {
      const txt = customMap[s];
      const buf = Buffer.from(txt, "utf8");
      return Promise.resolve({
        ok: true,
        status: 200,
        text: () => Promise.resolve(txt),
        arrayBuffer: () => Promise.resolve(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength)),
      });
    }
    if (s === "https://sync.test/dict") {
      const method = (opts && opts.method) || "GET";
      const body = opts && opts.body ? JSON.parse(opts.body) : null;
      remoteLog.push({ method, body });
      if (method === "GET") {
        return new Promise((resolve) => {
          remoteGetResolve = () => resolve({
            ok: true,
            status: 200,
            json: () => Promise.resolve({ words: [], ignored: [], notRare: [] }),
          });
        });
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        json: () => Promise.resolve({
          words: (body && body.add) || [],
          ignored: [],
          notRare: [],
        }),
      });
    }
    return baseFetch(url, opts);
  };

  // 1. Two overlapping create() calls with distinct wasmUrl values keep isolated instances & handles.
  const [cA, cB] = await Promise.all([
    McPhee.create({ wasmUrl: "mcphee_core.wasm?inst=A", affUrl: "dictA.aff", dicUrl: "dictA.dic", customDictStorageKey: "wh_a" }),
    McPhee.create({ wasmUrl: "mcphee_core.wasm?inst=B", affUrl: "dictB.aff", dicUrl: "dictB.dic", customDictStorageKey: "wh_b" }),
  ]);
  H.eq(cA.classify("alphaonly"), "ok", "checker A knows alphaonly");
  H.eq(cA.classify("betaonly"), "misspelled", "checker A does not see checker B dictionary");
  H.eq(cB.classify("betaonly"), "ok", "checker B knows betaonly");
  H.eq(cB.classify("alphaonly"), "misspelled", "checker B does not see checker A dictionary");

  // Destroying checker A must not break checker B, and destroyed checker A must throw on every call.
  cA.destroy();
  H.eq(cB.classify("betaonly"), "ok", "destroying checker A leaves checker B intact");
  let destroyedThrew = false;
  try { cA.classify("alphaonly"); } catch (e) { destroyedThrew = /destroyed/i.test(e.message); }
  H.ok(destroyedThrew, "destroyed checker rejects classify() instead of using handle 0");
  let destroyedMutThrew = false;
  try { cA.addCustomWord("leakword"); } catch (e) { destroyedMutThrew = /destroyed/i.test(e.message); }
  H.ok(destroyedMutThrew, "destroyed checker rejects addCustomWord()");
  cB.destroy();

  // 2. Conflicting wasmUrl + wasmBytes rejected.
  let conflictErr = null;
  try {
    await McPhee.initWasm({ wasmUrl: "mcphee_core.wasm", wasmBytes: new Uint8Array(wasmBuf) });
  } catch (e) {
    conflictErr = e;
  }
  H.ok(!!conflictErr, "conflicting wasmUrl and wasmBytes rejects loudly");

  // 3. Partial 2026 dict options rejected.
  let partial2026Err = null;
  try {
    await McPhee.create({ affUrl: "dictA.aff", dicUrl: "dictA.dic", affUrl2026: "vendor/typo/en_US_2026.aff" });
  } catch (e) {
    partial2026Err = e;
  }
  H.ok(!!partial2026Err, "partial affUrl2026 without dicUrl2026 rejects loudly");

  // 4. Empty dictionary (0 words) rejected loudly during create().
  let emptyDictErr = null;
  try {
    await McPhee.create({ affUrl: "empty.aff", dicUrl: "empty.dic", customDictStorageKey: "wh_empty" });
  } catch (e) {
    emptyDictErr = e;
  }
  H.ok(emptyDictErr && /0 words/i.test(emptyDictErr.message), "empty dictionary fails create() loudly");

  // 5. Failed configure during create() rejects cleanly without leaving stale engine handle.
  let badStyleErr = null;
  try {
    await McPhee.create({
      affUrl: "dictA.aff",
      dicUrl: "dictA.dic",
      customDictStorageKey: "wh_badstyle",
      personalStyle: { schemaVersion: 99 },
    });
  } catch (e) {
    badStyleErr = e;
  }
  H.ok(!!badStyleErr, "invalid personalStyle rejects create()");

  // 6. Empty-match astral regex /(?:)/gu on emoji must not hang; default core exclusions protect URLs.
  const cMain = await McPhee.create({
    affUrl: "vendor/typo/en_US.aff",
    dicUrl: "vendor/typo/en_US.dic",
    affUrl2026: "vendor/typo/en_US_2026.aff",
    dicUrl2026: "vendor/typo/en_US_2026.dic",
    freqUrl: "vendor/wordfreq/en-30k.txt",
    thesaurusUrl: "vendor/etymology/en-thesaurus.txt",
    customDictStorageKey: "wh_main",
  });
  const astralIssues = cMain.analyze("👍 teh", { exclude: [/(?:)/gu] });
  H.ok(astralIssues.some((i) => i.value === "teh"), "astral empty-match regex completes without hanging");
  H.eq(cMain.localFix("Visit https://example.com/teh now.").text, "Visit https://example.com/teh now.",
    "default core exclusions protect URLs in localFix");
  H.eq(
    cMain.localFix("```photo\nimage: 42\n\nteh `adn`\n```", {
      exclude: () => [[0, 20], [24, 29], [30, 33]],
    }).text,
    "```photo\nimage: 42\n\nthe `adn`\n```",
    "custom exclude replaces default core exclusions so prose inside custom fences is checked"
  );
  H.eq(cMain.suggestionCache, undefined, "dead suggestionCache shim removed");
  H.eq(cMain.edit1Cache, undefined, "dead edit1Cache shim removed");

  // 7. loadThesaurus updates checker.stats.
  H.eq(cMain.stats.thesaurusRoots, 0, "thesaurusRoots starts at 0 before lazy load");
  await cMain.loadThesaurus();
  H.ok(cMain.stats.thesaurusRoots > 1000, "loadThesaurus updates checker.stats.thesaurusRoots");
  H.ok(typeof cMain.stats.specDigest === "string" && cMain.stats.specDigest.length === 64,
    "stats exposes 64-char SHA-256 specDigest");
  cMain.destroy();

  // 8. Remote sync mid-GET race preserves words added while GET was in flight and flushes POST.
  const cSync = await McPhee.create({
    affUrl: "dictA.aff",
    dicUrl: "dictA.dic",
    customDictStorageKey: "wh_sync",
    autoSync: false,
    remote: { url: "https://sync.test/dict" },
  });
  const getPromise = cSync.syncRemote();
  H.ok(typeof remoteGetResolve === "function", "GET sync request started");
  cSync.addCustomWord("midflightword");
  remoteGetResolve();
  await getPromise;
  H.ok(cSync.customWords.has("midflightword"), "word added during in-flight GET survives incoming empty snapshot");
  H.eq(cSync.classify("midflightword"), "ok", "Rust engine retains word added during in-flight GET");
  H.ok(remoteLog.some((r) => r.method === "POST" && r.body && r.body.add.includes("midflightword")),
    "follow-up POST flushes mutation queued during in-flight GET");
  cSync.destroy();

  H.finish();
}

main().catch((e) => { console.error(e); process.exit(1); });
