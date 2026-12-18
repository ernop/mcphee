  // ---------- lazy-loaded bidirectional etymology thesaurus & Ctrl+Space chooser ----------

  var AUX_PARTICIPLE = {
    be: true, am: true, is: true, are: true, was: true, were: true,
    been: true, being: true, have: true, has: true, had: true, having: true,
    get: true, gets: true, got: true, gotten: true,
  };

  var NOUN_DETERMINERS = {
    the: true, a: true, an: true, this: true, that: true, these: true, those: true,
    my: true, your: true, his: true, her: true, its: true, our: true, their: true,
    some: true, many: true, few: true, several: true, all: true, both: true, no: true,
  };

  function matchWordCase(original, replacement) {
    if (/^[A-Z]{2,}(?:['\u2019][A-Z]+)*$/.test(original)) {
      var out = replacement.toUpperCase();
      if (original.indexOf("\u2019") !== -1) out = out.replace(/'/g, "\u2019");
      return out;
    }
    return correctionStyle(original, replacement);
  }

  var THESAURUS_STRATA = [
    { id: "germanic", label: "Germanic", codes: { oe: true, on: true, gm: true } },
    { id: "romance", label: "Latin / French", codes: { fr: true, la: true } },
    { id: "greek", label: "Greek", codes: { gr: true } },
    { id: "other", label: "Other", codes: { it: true, es: true, ar: true, ja: true, ce: true, sa: true, ot: true } },
  ];

  var POS_LABELS = {
    n: "noun",
    v: "verb",
    a: "adj",
    r: "adv",
  };

  var SLOT_LABELS = {
    base: "",
    past: "past tense",
    part: "past participle",
    pres3: "3rd person",
    gerund: "present participle",
    plural: "plural",
    comp: "comparative",
    sup: "superlative",
  };

  function stratumForOriginCode(code) {
    for (var i = 0; i < THESAURUS_STRATA.length; i++) {
      if (THESAURUS_STRATA[i].codes[code]) return THESAURUS_STRATA[i].id;
    }
    return "other";
  }

  function parseThesaurus(text) {
    var roots = new Map();
    var verbs = new Map();
    var nouns = new Map();
    var adjs = new Map();
    var surfaceToSlots = new Map();
    var byWord = new Map();

    function addSurface(surface, entry) {
      if (!surface) return;
      var list = surfaceToSlots.get(surface);
      if (!list) {
        list = [];
        surfaceToSlots.set(surface, list);
      }
      for (var i = 0; i < list.length; i++) {
        if (list[i].lemma === entry.lemma && list[i].pos === entry.pos && list[i].slot === entry.slot) return;
      }
      list.push(entry);
    }

    function addSenseRef(word, sense) {
      var list = byWord.get(word);
      if (!list) {
        list = [];
        byWord.set(word, list);
      }
      list.push(sense);
    }

    if (!text) {
      return {
        roots: roots, verbs: verbs, nouns: nouns, adjs: adjs,
        surfaceToSlots: surfaceToSlots, byWord: byWord,
      };
    }

    var section = "";
    var lines = text.split(/\r?\n/);
    for (var i = 0; i < lines.length; i++) {
      var raw = lines[i];
      if (!raw || raw.charCodeAt(0) === 35) continue;
      if (raw === "[roots]") { section = "roots"; continue; }
      if (raw === "[infl]") { section = "infl"; continue; }
      if (raw === "[senses]") { section = "senses"; continue; }

      var parts = raw.split("\t");
      if (section === "roots") {
        if (parts.length < 3 || !parts[0]) continue;
        roots.set(parts[0], {
          code: parts[1] || "",
          deep: parts[2] || parts[1] || "",
          ancestry: parts[3] || "",
        });
      } else if (section === "infl") {
        var kind = parts[0];
        var lem = parts[1];
        if (!lem) continue;
        if (kind === "v") {
          var vObj = {
            past: parts[2] || "",
            part: parts[3] || "",
            pres3: parts[4] || "",
            gerund: parts[5] || "",
          };
          verbs.set(lem, vObj);
          addSurface(lem, { lemma: lem, pos: "v", slot: "base" });
          if (vObj.past) addSurface(vObj.past, { lemma: lem, pos: "v", slot: "past" });
          if (vObj.part) addSurface(vObj.part, { lemma: lem, pos: "v", slot: "part" });
          if (vObj.pres3) addSurface(vObj.pres3, { lemma: lem, pos: "v", slot: "pres3" });
          if (vObj.gerund) addSurface(vObj.gerund, { lemma: lem, pos: "v", slot: "gerund" });
        } else if (kind === "n") {
          var pl = parts[2] || "";
          if (pl) {
            nouns.set(lem, pl);
            addSurface(lem, { lemma: lem, pos: "n", slot: "base" });
            addSurface(pl, { lemma: lem, pos: "n", slot: "plural" });
          }
        } else if (kind === "a") {
          var aObj = { comp: parts[2] || "", sup: parts[3] || "" };
          adjs.set(lem, aObj);
          addSurface(lem, { lemma: lem, pos: "a", slot: "base" });
          if (aObj.comp) addSurface(aObj.comp, { lemma: lem, pos: "a", slot: "comp" });
          if (aObj.sup) addSurface(aObj.sup, { lemma: lem, pos: "a", slot: "sup" });
        }
      } else if (section === "senses") {
        var stype = parts[0];
        if (stype === "S" && parts.length >= 4) {
          var mems = parts[3].split(",").filter(Boolean);
          if (mems.length < 2) continue;
          var sRec = { kind: "S", pos: parts[1], gloss: parts[2], members: mems };
          for (var mi = 0; mi < mems.length; mi++) addSenseRef(mems[mi], sRec);
        } else if (stype === "D" && parts.length >= 5) {
          var head = parts[1];
          var alts = parts[4].split(",").filter(Boolean);
          if (!head || !alts.length) continue;
          var dRec = { kind: "D", head: head, pos: parts[2], gloss: parts[3], members: alts };
          addSenseRef(head, dRec);
        }
      }
    }

    return {
      roots: roots, verbs: verbs, nouns: nouns, adjs: adjs,
      surfaceToSlots: surfaceToSlots, byWord: byWord,
    };
  }

  function isVowelChar(ch) {
    return ch === "a" || ch === "e" || ch === "i" || ch === "o" || ch === "u";
  }

  function regularInflect(lemma, pos, slot) {
    if (!lemma || slot === "base") return lemma;
    var last = lemma.charAt(lemma.length - 1);
    var prev = lemma.length >= 2 ? lemma.charAt(lemma.length - 2) : "";
    if (pos === "v") {
      if (slot === "past" || slot === "part") {
        if (last === "e") return lemma + "d";
        if (last === "y" && prev && !isVowelChar(prev)) return lemma.slice(0, -1) + "ied";
        return lemma + "ed";
      }
      if (slot === "pres3") {
        if (/(?:s|sh|ch|x|z|o)$/.test(lemma)) return lemma + "es";
        if (last === "y" && prev && !isVowelChar(prev)) return lemma.slice(0, -1) + "ies";
        return lemma + "s";
      }
      if (slot === "gerund") {
        if (lemma.endsWith("ie")) return lemma.slice(0, -2) + "ying";
        if (last === "e" && prev !== "e" && prev !== "y" && prev !== "o") return lemma.slice(0, -1) + "ing";
        return lemma + "ing";
      }
    } else if (pos === "n" && slot === "plural") {
      if (/(?:s|sh|ch|x|z)$/.test(lemma)) return lemma + "es";
      if (last === "y" && prev && !isVowelChar(prev)) return lemma.slice(0, -1) + "ies";
      return lemma + "s";
    } else if (pos === "a") {
      if (slot === "comp") {
        if (last === "e") return lemma + "r";
        if (last === "y" && prev && !isVowelChar(prev)) return lemma.slice(0, -1) + "ier";
        return lemma + "er";
      }
      if (slot === "sup") {
        if (last === "e") return lemma + "st";
        if (last === "y" && prev && !isVowelChar(prev)) return lemma.slice(0, -1) + "iest";
        return lemma + "est";
      }
    }
    return lemma;
  }

  function inflectLemma(thes, lemma, pos, slot) {
    if (!lemma || slot === "base") return lemma;
    if (pos === "v") {
      var v = thes.verbs.get(lemma);
      if (v) {
        if (slot === "past" && v.past) return v.past;
        if (slot === "part" && v.part) return v.part;
        if (slot === "pres3" && v.pres3) return v.pres3;
        if (slot === "gerund" && v.gerund) return v.gerund;
      }
    } else if (pos === "n" && slot === "plural") {
      var pl = thes.nouns.get(lemma);
      if (pl) return pl;
    } else if (pos === "a") {
      var a = thes.adjs.get(lemma);
      if (a) {
        if (slot === "comp" && a.comp) return a.comp;
        if (slot === "sup" && a.sup) return a.sup;
        // Multi-syllable adjectives without synthetic -er/-est forms stay base when
        // no analytic "more/most" rewrite is appropriate inside a single-word swap.
        return lemma;
      }
    }
    return regularInflect(lemma, pos, slot);
  }

  function resolveSurfaceCandidates(thes, lower, prevWordLower) {
    var preferPart = !!(prevWordLower && AUX_PARTICIPLE[prevWordLower]);
    var raw = thes.surfaceToSlots.get(lower) ? thes.surfaceToSlots.get(lower).slice() : [];
    var out = [];

    // Deduplicate verb past vs part on the same lemma using preceding auxiliary context.
    var byLemmaPos = new Map();
    for (var i = 0; i < raw.length; i++) {
      var item = raw[i];
      var key = item.lemma + "|" + item.pos;
      var existing = byLemmaPos.get(key);
      if (!existing) {
        byLemmaPos.set(key, item);
      } else if (item.pos === "v" && ((existing.slot === "past" && item.slot === "part")
        || (existing.slot === "part" && item.slot === "past"))) {
        byLemmaPos.set(key, { lemma: item.lemma, pos: "v", slot: preferPart ? "part" : "past" });
      }
    }
    byLemmaPos.forEach(function (v) { out.push(v); });

    // If the exact surface string itself has thesaurus senses (e.g. adjective "subdued"
    // or noun "beat"), include a base candidate; when preceded by a passive/perfect
    // auxiliary (e.g. "was beaten"), keep the verb participle ahead of the base form.
    if (thes.byWord.has(lower)) {
      var hasBase = out.some(function (c) { return c.lemma === lower && c.slot === "base"; });
      if (!hasBase) {
        var hasPart = preferPart && out.some(function (c) { return c.pos === "v" && c.slot === "part"; });
        if (hasPart) out.push({ lemma: lower, pos: "*", slot: "base" });
        else out.unshift({ lemma: lower, pos: "*", slot: "base" });
      }
    }

    if (!out.length) {
      // Deterministic morphological fallback only when [infl] has no entry for `lower`.
      var fallbacks = [];
      if (lower.endsWith("ied") && lower.length > 4) fallbacks.push({ stem: lower.slice(0, -3) + "y", pos: "v", slot: preferPart ? "part" : "past" });
      if (lower.endsWith("ed") && lower.length > 4) {
        fallbacks.push({ stem: lower.slice(0, -2), pos: "v", slot: preferPart ? "part" : "past" });
        fallbacks.push({ stem: lower.slice(0, -1), pos: "v", slot: preferPart ? "part" : "past" });
      }
      if (lower.endsWith("ing") && lower.length > 5) {
        fallbacks.push({ stem: lower.slice(0, -3), pos: "v", slot: "gerund" });
        fallbacks.push({ stem: lower.slice(0, -3) + "e", pos: "v", slot: "gerund" });
      }
      if (lower.endsWith("ies") && lower.length > 4) {
        fallbacks.push({ stem: lower.slice(0, -3) + "y", pos: "n", slot: "plural" });
        fallbacks.push({ stem: lower.slice(0, -3) + "y", pos: "v", slot: "pres3" });
      }
      if (lower.endsWith("es") && lower.length > 4) {
        fallbacks.push({ stem: lower.slice(0, -2), pos: "n", slot: "plural" });
        fallbacks.push({ stem: lower.slice(0, -2), pos: "v", slot: "pres3" });
      }
      if (lower.endsWith("s") && lower.length > 3 && !lower.endsWith("ss")) {
        fallbacks.push({ stem: lower.slice(0, -1), pos: "n", slot: "plural" });
        fallbacks.push({ stem: lower.slice(0, -1), pos: "v", slot: "pres3" });
      }
      for (var fi = 0; fi < fallbacks.length; fi++) {
        var fb = fallbacks[fi];
        if (thes.byWord.has(fb.stem) || thes.roots.has(fb.stem)) {
          out.push({ lemma: fb.stem, pos: fb.pos, slot: fb.slot });
          break;
        }
      }
    }

    if (!out.length) {
      out.push({ lemma: lower, pos: "*", slot: "base" });
    }
    return out;
  }

  function extractSentenceAround(text, start, end) {
    if (!text) return "";
    var lo = start;
    while (lo > 0 && !/[.!?\n]/.test(text.charAt(lo - 1))) lo--;
    var hi = end;
    while (hi < text.length && !/[.!?\n]/.test(text.charAt(hi))) hi++;
    if (hi < text.length && /[.!?]/.test(text.charAt(hi))) hi++;
    return text.slice(lo, hi).trim();
  }

  function extractPrevWord(text, start) {
    if (!text || start <= 0) return "";
    var left = text.slice(Math.max(0, start - 32), start).trimEnd();
    var m = /([A-Za-z]+)$/.exec(left);
    return m ? m[1].toLowerCase() : "";
  }

  function wordSpanAtCaretOrSelection(text, selStart, selEnd) {
    if (!text) return null;
    if (typeof selStart !== "number" || typeof selEnd !== "number") return null;
    if (selStart !== selEnd) {
      var s = Math.min(selStart, selEnd);
      var e = Math.max(selStart, selEnd);
      while (s < e && /\s/.test(text.charAt(s))) s++;
      while (e > s && /\s/.test(text.charAt(e - 1))) e--;
      var slice = text.slice(s, e);
      if (/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(slice)) {
        return { word: slice, start: s, end: e };
      }
      return null;
    }
    var span = wordAtCaret(text, selStart);
    if (!span || !span.value || !/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(span.value)) return null;
    return { word: span.value, start: span.start, end: span.end };
  }

  Checker.prototype.loadThesaurus = function () {
    var self = this;
    if (self.thesaurus) return Promise.resolve(self.thesaurus);
    if (self._thesaurusPromise) return self._thesaurusPromise;
    if (!self.thesaurusUrl) {
      return Promise.reject(new Error("McPhee: thesaurusUrl is not configured"));
    }
    self._thesaurusPromise = fetch(self.thesaurusUrl).then(function (r) {
      if (!r.ok) {
        throw new Error("McPhee: failed to load thesaurus " + self.thesaurusUrl + " (HTTP " + r.status + ")");
      }
      return r.text();
    }).then(function (txt) {
      self.thesaurus = parseThesaurus(txt);
      return self.thesaurus;
    }).catch(function (err) {
      self._thesaurusPromise = null;
      throw err;
    });
    return self._thesaurusPromise;
  };

  Checker.prototype.wordAncestry = function (word) {
    if (!word) return null;
    var lower = spellingKey(word);
    if (!lower) return null;
    var rootEntry = this.thesaurus ? this.thesaurus.roots.get(lower) : null;
    if (!rootEntry && this.thesaurus) {
      var slots = this.thesaurus.surfaceToSlots.get(lower);
      if (slots && slots.length) {
        for (var i = 0; i < slots.length; i++) {
          rootEntry = this.thesaurus.roots.get(slots[i].lemma);
          if (rootEntry) break;
        }
      }
    }
    var baseInfo = this.wordOrigin(word);
    var code = (rootEntry && rootEntry.code) || (baseInfo && baseInfo.code) || "";
    var meta = code ? ORIGIN_META[code] : null;
    if (!meta && !rootEntry) return null;
    var deepCode = (rootEntry && rootEntry.deep) || code;
    var deepMeta = deepCode ? ORIGIN_META[deepCode] : null;
    return {
      code: code,
      label: meta ? meta.label : code,
      group: meta ? meta.group : "ot",
      germanic: meta ? !!meta.germanic : false,
      deepCode: deepCode,
      deepLabel: deepMeta ? deepMeta.label : deepCode,
      ancestry: rootEntry ? rootEntry.ancestry : "",
    };
  };

  Checker.prototype.lookupSynonyms = function (word, opts) {
    opts = opts || {};
    if (!this.thesaurus) {
      throw new Error("McPhee: thesaurus is not loaded yet; call loadThesaurus() first");
    }
    var self = this;
    var thes = this.thesaurus;
    var lower = spellingKey(word);
    if (!lower) return null;
    var prevLower = opts.prevWord ? String(opts.prevWord).toLowerCase() : "";
    var candidates = resolveSurfaceCandidates(thes, lower, prevLower);

    // Choose the primary candidate with matching senses for its (lemma, pos),
    // breaking ties using context cues (auxiliary -> verb participle, determiner -> noun).
    var preferPart = !!(prevLower && AUX_PARTICIPLE[prevLower]);
    var preferNoun = !!(prevLower && NOUN_DETERMINERS[prevLower]);
    var primary = candidates[0];
    var bestPrimaryScore = -1;
    for (var ci = 0; ci < candidates.length; ci++) {
      var c = candidates[ci];
      var cSenses = thes.byWord.get(c.lemma) || [];
      var matchCount = 0;
      for (var si0 = 0; si0 < cSenses.length; si0++) {
        if (c.pos === "*" || cSenses[si0].pos === c.pos) matchCount++;
      }
      if (matchCount === 0) continue;
      var score = matchCount * 10;
      if (preferPart && c.pos === "v" && c.slot === "part") score += 100;
      if (preferNoun && c.pos === "n") score += 50;
      if (!preferPart && c.lemma === lower && c.slot === "base") score += 15;
      if (score > bestPrimaryScore) {
        bestPrimaryScore = score;
        primary = c;
      }
    }

    var rawSenses = [];
    for (var i = 0; i < candidates.length; i++) {
      var cand = candidates[i];
      var list = thes.byWord.get(cand.lemma);
      if (!list) continue;
      for (var j = 0; j < list.length; j++) {
        var sRec = list[j];
        if (cand.pos !== "*" && sRec.pos !== cand.pos) continue;
        var alts = [];
        for (var k = 0; k < sRec.members.length; k++) {
          var m = sRec.members[k];
          if (m !== cand.lemma && m !== lower) alts.push(m);
        }
        if (!alts.length) continue;
        rawSenses.push({
          pos: sRec.pos,
          gloss: sRec.gloss,
          slot: cand.slot,
          lemma: cand.lemma,
          kind: sRec.kind,
          members: alts,
        });
      }
    }

    // Merge heavily overlapping senses of the same POS so the popup stays scannable.
    var merged = [];
    for (var r = 0; r < rawSenses.length; r++) {
      var cur = rawSenses[r];
      var curSet = new Set(cur.members);
      var target = null;
      for (var mi = 0; mi < merged.length; mi++) {
        var ex = merged[mi];
        if (ex.pos !== cur.pos || ex.slot !== cur.slot) continue;
        var overlap = 0;
        curSet.forEach(function (w) { if (ex.memberSet.has(w)) overlap++; });
        var minSize = Math.min(curSet.size, ex.memberSet.size);
        if (minSize > 0 && (overlap / minSize >= 0.45 || cur.gloss === ex.gloss)) {
          target = ex;
          break;
        }
      }
      if (target) {
        cur.members.forEach(function (w) {
          if (!target.memberSet.has(w)) {
            target.memberSet.add(w);
            target.members.push(w);
          }
        });
        if ((!target.gloss || target.gloss === "plain-English Germanic alternative") && cur.gloss) {
          target.gloss = cur.gloss;
        }
      } else {
        merged.push({
          pos: cur.pos,
          gloss: cur.gloss,
          slot: cur.slot,
          lemma: cur.lemma,
          members: cur.members.slice(),
          memberSet: curSet,
        });
      }
    }

    function rankScore(w) {
      var rk = self.rankOf(w);
      return rk === null ? 999999 : rk;
    }

    var outSenses = [];
    for (var si = 0; si < merged.length; si++) {
      var ms = merged[si];
      var buckets = { germanic: [], romance: [], greek: [], other: [] };
      var seenSurface = new Set([lower]);
      var sortedMems = ms.members.slice().sort(function (a, b) {
        return rankScore(a) - rankScore(b) || (a < b ? -1 : a > b ? 1 : 0);
      });
      for (var mIdx = 0; mIdx < sortedMems.length; mIdx++) {
        var lem = sortedMems[mIdx];
        var inflected = inflectLemma(thes, lem, ms.pos, ms.slot);
        if (!inflected || seenSurface.has(inflected)) continue;
        seenSurface.add(inflected);
        var styled = matchWordCase(word, inflected);
        var anc = self.wordAncestry(lem);
        var code = anc ? anc.code : "ot";
        var stratum = stratumForOriginCode(code);
        buckets[stratum].push({
          text: styled,
          lemma: lem,
          code: code,
          label: anc ? anc.label : "Other",
          deepCode: anc ? anc.deepCode : code,
          ancestry: anc ? anc.ancestry : "",
        });
      }
      var groups = [];
      for (var gIdx = 0; gIdx < THESAURUS_STRATA.length; gIdx++) {
        var st = THESAURUS_STRATA[gIdx];
        if (buckets[st.id].length) {
          groups.push({ id: st.id, label: st.label, items: buckets[st.id] });
        }
      }
      if (groups.length) {
        outSenses.push({
          pos: ms.pos,
          posLabel: POS_LABELS[ms.pos] || ms.pos,
          gloss: ms.gloss,
          slot: ms.slot,
          groups: groups,
        });
      }
    }

    // Order senses with richest cross-origin diversity first, keeping POS consistency.
    outSenses.sort(function (a, b) {
      var divDiff = b.groups.length - a.groups.length;
      if (divDiff !== 0) return divDiff;
      var cntA = 0, cntB = 0;
      a.groups.forEach(function (g) { cntA += g.items.length; });
      b.groups.forEach(function (g) { cntB += g.items.length; });
      return cntB - cntA;
    });

    var origin = self.wordAncestry(primary.lemma) || self.wordAncestry(word);
    return {
      word: word,
      lemma: primary.lemma,
      slot: primary.slot,
      slotLabel: SLOT_LABELS[primary.slot] || "",
      origin: origin,
      senses: outSenses,
    };
  };

  // Re-classifies LLM-suggested contextual synonyms through McPhee's verified
  // Wiktionary origin table so model etymology errors never mislabel chips.
  function normalizeContextualResponse(checker, targetWord, rawPayload) {
    var rawWords = [];
    if (Array.isArray(rawPayload)) {
      rawWords = rawPayload;
    } else if (rawPayload && typeof rawPayload === "object") {
      ["germanic", "romance", "latin", "french", "greek", "other", "synonyms"].forEach(function (k) {
        if (Array.isArray(rawPayload[k])) {
          rawPayload[k].forEach(function (w) { rawWords.push(w); });
        }
      });
    }
    var lowerTarget = spellingKey(targetWord);
    var buckets = { germanic: [], romance: [], greek: [], other: [] };
    var seen = new Set([lowerTarget]);
    for (var i = 0; i < rawWords.length; i++) {
      var item = typeof rawWords[i] === "string" ? rawWords[i] : (rawWords[i] && rawWords[i].text);
      if (typeof item !== "string") continue;
      var cleaned = item.trim();
      if (!cleaned || !/^[A-Za-z]+(?:[ -][A-Za-z]+)?$/.test(cleaned)) continue;
      var key = cleaned.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      var firstWord = key.split(/[ -]/)[0];
      var anc = checker.wordAncestry(firstWord);
      var code = anc ? anc.code : "ot";
      var stratum = stratumForOriginCode(code);
      buckets[stratum].push({
        text: matchWordCase(targetWord, cleaned),
        lemma: firstWord,
        code: code,
        label: anc ? anc.label : "Unknown",
        deepCode: anc ? anc.deepCode : code,
        ancestry: anc ? anc.ancestry : "",
      });
    }
    var groups = [];
    for (var g = 0; g < THESAURUS_STRATA.length; g++) {
      var st = THESAURUS_STRATA[g];
      if (buckets[st.id].length) {
        groups.push({ id: st.id, label: st.label, items: buckets[st.id] });
      }
    }
    return groups;
  }

  function parseJsonBlockFromLlmText(rawText) {
    var trimmed = String(rawText || "").trim();
    if (!trimmed) return null;
    var fenced = /```(?:json)?\s*([\s\S]*?)```/i.exec(trimmed);
    var candidate = fenced ? fenced[1].trim() : trimmed;
    var firstBrace = candidate.indexOf("{");
    var lastBrace = candidate.lastIndexOf("}");
    if (firstBrace >= 0 && lastBrace > firstBrace) {
      candidate = candidate.slice(firstBrace, lastBrace + 1);
    }
    try {
      return JSON.parse(candidate);
    } catch (e) {
      return null;
    }
  }

  Checker.prototype.lookupContextualSynonyms = function (params) {
    var self = this;
    if (!params || !params.word) {
      return Promise.reject(new Error("McPhee: contextual synonym lookup requires a target word"));
    }
    if (typeof self.contextualSynonyms !== "function") {
      return Promise.reject(new Error("Contextual AI synonyms are not configured."));
    }
    return Promise.resolve(self.contextualSynonyms({
      word: params.word,
      sentence: params.sentence || "",
      slot: params.slot || "base",
      slotLabel: params.slotLabel || "",
      origin: params.origin || null,
    })).then(function (raw) {
      var parsed = typeof raw === "string" ? parseJsonBlockFromLlmText(raw) : raw;
      if (!parsed) {
        throw new Error("Model returned non-JSON contextual synonyms.");
      }
      var groups = normalizeContextualResponse(self, params.word, parsed);
      return {
        word: params.word,
        model: (parsed && typeof parsed.model === "string") ? parsed.model : "",
        groups: groups,
      };
    });
  };

  // ---------- Ctrl+Space floating word-origin synonym chooser ----------

  function computeCaretAnchorRect(textarea, start, end) {
    var taRect = textarea.getBoundingClientRect();
    // For contenteditable adapters, use live DOM selection range rects directly.
    if (textarea.tagName !== "TEXTAREA" && textarea.tagName !== "INPUT" && typeof window !== "undefined" && window.getSelection) {
      var sel = window.getSelection();
      if (sel && sel.rangeCount > 0) {
        var r = sel.getRangeAt(0).getBoundingClientRect();
        if (r && (r.width > 0 || r.height > 0)) return r;
      }
    }
    return {
      left: taRect.left + 12,
      right: taRect.left + 120,
      top: taRect.top + 8,
      bottom: Math.min(taRect.bottom, taRect.top + 38),
    };
  }

  Checker.prototype.openWordChooser = function (textarea, opts) {
    var self = this;
    opts = opts || {};
    if (!textarea || textarea.readOnly || textarea.disabled) return null;
    var text = textarea.value || "";
    var span = wordSpanAtCaretOrSelection(text, textarea.selectionStart, textarea.selectionEnd);
    if (!span) return null;

    // Close any already-open chooser on the page before opening a new one.
    if (typeof document !== "undefined" && document.__mcpheeCloseChooser) {
      document.__mcpheeCloseChooser();
    }

    var prevWord = extractPrevWord(text, span.start);
    var sentence = extractSentenceAround(text, span.start, span.end);
    var anchorRect = typeof opts.getAnchorRect === "function"
      ? (opts.getAnchorRect(span.start, span.end) || computeCaretAnchorRect(textarea, span.start, span.end))
      : computeCaretAnchorRect(textarea, span.start, span.end);

    var pop = document.createElement("div");
    pop.className = "mcphee-chooser";
    pop.setAttribute("role", "dialog");
    pop.setAttribute("aria-label", "Word origin synonyms for " + span.word);

    var header = document.createElement("div");
    header.className = "mcphee-chooser-head";
    var titleWrap = document.createElement("div");
    titleWrap.className = "mcphee-chooser-title-wrap";
    var titleEl = document.createElement("span");
    titleEl.className = "mcphee-chooser-word";
    titleEl.textContent = span.word;
    var metaEl = document.createElement("span");
    metaEl.className = "mcphee-chooser-meta";
    metaEl.textContent = "Loading thesaurus\u2026";
    titleWrap.append(titleEl, metaEl);

    var actions = document.createElement("div");
    actions.className = "mcphee-chooser-actions";

    var aiBtn = document.createElement("button");
    aiBtn.type = "button";
    aiBtn.className = "mcphee-panel-btn mcphee-chooser-ai-btn";
    aiBtn.textContent = "Context (AI)";
    aiBtn.title = typeof self.contextualSynonyms === "function"
      ? "Ask configured model for context-matched synonyms grouped by origin"
      : "Configure a local or API AI endpoint in extension settings to enable contextual synonyms";
    if (typeof self.contextualSynonyms !== "function") {
      aiBtn.disabled = true;
    }

    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "mcphee-panel-btn mcphee-chooser-close";
    closeBtn.textContent = "\u00d7";
    closeBtn.title = "Close (Escape)";

    actions.append(aiBtn, closeBtn);
    header.append(titleWrap, actions);

    var body = document.createElement("div");
    body.className = "mcphee-chooser-body";

    var aiSection = document.createElement("div");
    aiSection.className = "mcphee-chooser-ai-section";
    aiSection.style.display = "none";

    pop.append(header, aiSection, body);
    document.body.appendChild(pop);

    function positionPopover() {
      var vw = window.innerWidth || document.documentElement.clientWidth || 1024;
      var vh = window.innerHeight || document.documentElement.clientHeight || 768;
      var popW = Math.min(460, vw - 16);
      pop.style.width = popW + "px";
      var left = Math.max(8, Math.min(anchorRect.left, vw - popW - 8));
      var spaceBelow = vh - anchorRect.bottom - 12;
      var top;
      if (spaceBelow >= 180 || spaceBelow >= anchorRect.top) {
        top = Math.min(vh - 60, anchorRect.bottom + 6);
      } else {
        var h = pop.offsetHeight || 220;
        top = Math.max(8, anchorRect.top - h - 6);
      }
      pop.style.left = left + "px";
      pop.style.top = top + "px";
    }
    positionPopover();

    var closed = false;
    function close(restoreFocus) {
      if (closed) return;
      closed = true;
      document.removeEventListener("mousedown", onDocMouseDown, true);
      document.removeEventListener("keydown", onDocKeyDown, true);
      window.removeEventListener("scroll", onWinScroll, true);
      if (document.__mcpheeCloseChooser === closeRef) document.__mcpheeCloseChooser = null;
      pop.remove();
      if (restoreFocus !== false) focusNoScroll(textarea);
    }
    var closeRef = function () { close(false); };
    document.__mcpheeCloseChooser = closeRef;

    function onDocMouseDown(ev) {
      if (!pop.contains(ev.target)) close(false);
    }
    function onWinScroll(ev) {
      if (ev.target && pop.contains(ev.target)) return;
      positionPopover();
    }
    function onDocKeyDown(ev) {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        close(true);
      }
    }
    closeBtn.addEventListener("click", function () { close(true); });
    document.addEventListener("mousedown", onDocMouseDown, true);
    document.addEventListener("keydown", onDocKeyDown, true);
    window.addEventListener("scroll", onWinScroll, true);

    function applyChoice(chosenText, stratumId, sourceTag, chosenItem) {
      var currentText = textarea.value || "";
      if (currentText.slice(span.start, span.end) !== span.word) {
        metaEl.textContent = "Text changed; re-open Ctrl+Space.";
        return;
      }
      var opId = createOperationId("syn");
      var applied = applyEdits(textarea, [{ start: span.start, end: span.end, to: chosenText }]);
      if (applied) {
        self._emitTelemetry({
          kind: sourceTag === "ai" ? "synonym_ai_chosen" : "synonym_chosen",
          before_word: span.word,
          after_word: chosenText,
          operation_id: opId,
          outcome: "applied",
          stratum: stratumId,
          origin_code: chosenItem && chosenItem.code ? chosenItem.code : "",
        });
        if (typeof opts.onApplied === "function") opts.onApplied(chosenText);
      }
      close(true);
    }

    function renderGroupRows(container, groups, sourceTag) {
      for (var g = 0; g < groups.length; g++) {
        var grp = groups[g];
        var row = document.createElement("div");
        row.className = "mcphee-chooser-group";
        var lbl = document.createElement("span");
        lbl.className = "mcphee-chooser-group-label mcphee-chooser-group-" + grp.id;
        lbl.textContent = grp.label;
        var chips = document.createElement("div");
        chips.className = "mcphee-chooser-chips";
        for (var j = 0; j < grp.items.length; j++) {
          (function (item, stratumId) {
            var btn = document.createElement("button");
            btn.type = "button";
            btn.className = "mcphee-panel-btn mcphee-chooser-chip mcphee-chooser-chip-" + stratumId;
            btn.textContent = item.text;
            btn.title = item.ancestry
              ? item.label + " (" + item.ancestry + ")"
              : item.label;
            btn.addEventListener("click", function () {
              applyChoice(item.text, stratumId, sourceTag, item);
            });
            chips.appendChild(btn);
          })(grp.items[j], grp.id);
        }
        row.append(lbl, chips);
        container.appendChild(row);
      }
    }

    var loadedResult = null;
    aiBtn.addEventListener("click", function () {
      if (typeof self.contextualSynonyms !== "function") return;
      aiBtn.disabled = true;
      aiSection.style.display = "";
      aiSection.innerHTML = "";
      var status = document.createElement("div");
      status.className = "mcphee-chooser-status";
      status.textContent = "Querying configured model for context-matched synonyms\u2026";
      aiSection.appendChild(status);
      positionPopover();

      self.lookupContextualSynonyms({
        word: span.word,
        sentence: sentence,
        slot: loadedResult ? loadedResult.slot : "base",
        slotLabel: loadedResult ? loadedResult.slotLabel : "",
        origin: loadedResult ? loadedResult.origin : null,
      }).then(function (res) {
        if (closed) return;
        aiBtn.disabled = false;
        aiSection.innerHTML = "";
        var aiHead = document.createElement("div");
        aiHead.className = "mcphee-chooser-sense-head";
        aiHead.textContent = res.model
          ? "In context (" + res.model + ")"
          : "In context (AI)";
        aiSection.appendChild(aiHead);
        if (!res.groups.length) {
          var empty = document.createElement("div");
          empty.className = "mcphee-chooser-status";
          empty.textContent = "No contextual synonyms returned.";
          aiSection.appendChild(empty);
        } else {
          renderGroupRows(aiSection, res.groups, "ai");
        }
        positionPopover();
      }).catch(function (err) {
        if (closed) return;
        aiBtn.disabled = false;
        aiSection.innerHTML = "";
        var errEl = document.createElement("div");
        errEl.className = "mcphee-chooser-error";
        errEl.textContent = err && err.message ? err.message : String(err);
        aiSection.appendChild(errEl);
        positionPopover();
      });
    });

    self.loadThesaurus().then(function () {
      if (closed) return;
      var res = self.lookupSynonyms(span.word, { prevWord: prevWord, sentence: sentence });
      loadedResult = res;
      body.innerHTML = "";
      if (!res) {
        metaEl.textContent = "No entry found.";
        return;
      }
      var metaParts = [];
      if (res.origin) {
        if (res.origin.ancestry) {
          metaParts.push(res.origin.label + " (" + res.origin.ancestry + ")");
        } else {
          metaParts.push(res.origin.label);
        }
      }
      if (res.slotLabel) metaParts.push(res.slotLabel);
      metaEl.textContent = metaParts.join(" \u00b7 ") || "Origin unknown";

      if (!res.senses.length) {
        var none = document.createElement("div");
        none.className = "mcphee-chooser-status";
        none.textContent = "No offline synonym clusters for \"" + span.word + "\".";
        body.appendChild(none);
      } else {
        for (var si = 0; si < res.senses.length; si++) {
          var s = res.senses[si];
          var block = document.createElement("div");
          block.className = "mcphee-chooser-sense";
          var sh = document.createElement("div");
          sh.className = "mcphee-chooser-sense-head";
          sh.textContent = s.gloss ? (s.posLabel + " \u00b7 " + s.gloss) : s.posLabel;
          block.appendChild(sh);
          renderGroupRows(block, s.groups, "offline");
          body.appendChild(block);
        }
      }
      positionPopover();
      var firstChip = pop.querySelector(".mcphee-chooser-chip");
      if (firstChip) firstChip.focus({ preventScroll: true });
    }).catch(function (err) {
      if (closed) return;
      metaEl.textContent = "Thesaurus load failed";
      body.innerHTML = "";
      var errEl = document.createElement("div");
      errEl.className = "mcphee-chooser-error";
      errEl.textContent = err && err.message ? err.message : String(err);
      body.appendChild(errEl);
      positionPopover();
    });

    return { close: close, element: pop };
  };

  function bindWordChooser(textarea, checker, opts) {
    opts = opts || {};
    function onKeyDown(e) {
      if (!e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || e.isComposing) return;
      if (e.code !== "Space" && e.key !== " ") return;
      if (typeof opts.isEnabled === "function" && !opts.isEnabled()) return;
      if (!checker.thesaurus && !checker.thesaurusUrl) return;
      var opened = checker.openWordChooser(textarea, opts);
      if (opened) {
        e.preventDefault();
        e.stopPropagation();
      }
    }
    textarea.addEventListener("keydown", onKeyDown, true);
    return function () {
      textarea.removeEventListener("keydown", onKeyDown, true);
    };
  }
