  // ---------- bigram LM, QWERTY channel model, and Viterbi phrase decoder ----------

  // Parses vendor/wordfreq/en-bigrams.txt into a flat SMI-keyed Map:
  //   key = (id1 << 15) | id2   (0 <= id1, id2 < 30000)
  //   val = conditional -log2 P(w2 | w1) in bits (half-bit steps, 0.5..15.5)
  function parseBigrams(text) {
    var map = new Map();
    if (!text) return map;
    var lines = text.split(/\r?\n/);
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i].trim();
      if (!line || line.charCodeAt(0) === 35) continue; // '#'
      var parts = line.split(" ");
      if (parts.length < 2) continue;
      var id1 = parseInt(parts[0], 36);
      if (!(id1 >= 0 && id1 < 32768)) continue;
      var hi = id1 << 15;
      for (var j = 1; j < parts.length; j++) {
        var pair = parts[j];
        var sep = pair.indexOf(":");
        if (sep <= 0) continue;
        var id2 = parseInt(pair.slice(0, sep), 36);
        var q = parseInt(pair.slice(sep + 1), 36);
        if (id2 >= 0 && id2 < 32768 && q > 0) {
          map.set(hi | id2, q * 0.5);
        }
      }
    }
    return map;
  }

  // QWERTY key coordinates (row, staggered column) from canonical spec.
  var QWERTY_POS = (function () {
    var rows = VITERBI_SCORING.qwertyRows;
    var pos = {};
    for (var r = 0; r < rows.length; r++) {
      var s = rows[r].keys;
      for (var c = 0; c < s.length; c++) {
        pos[s.charAt(c)] = [r, c + rows[r].offset];
      }
    }
    return pos;
  })();

  function qwertyDist(a, b) {
    if (a === b) return 0;
    var pa = QWERTY_POS[a], pb = QWERTY_POS[b];
    if (!pa || !pb) return 3.0;
    var dr = pa[0] - pb[0];
    var dc = pa[1] - pb[1];
    return Math.sqrt(dr * dr + dc * dc);
  }

  function isVowel(ch) {
    return ch === "a" || ch === "e" || ch === "i" || ch === "o" || ch === "u";
  }

  // Noisy-channel edit cost in bits for observed -> candidate (lower = more likely typo).
  function channelCost(observed, candidate) {
    if (observed === candidate) return 0;
    var cc = VITERBI_SCORING.channelCosts;
    var a = observed, b = candidate;
    var la = a.length, lb = b.length;
    if (Math.abs(la - lb) > 2) return cc.fallback;

    // Missing or extra apostrophe in contractions ("dont" -> "don't", "im" -> "i'm").
    if (a.replace(/'/g, "") === b.replace(/'/g, "")) return cc.apostrophe;

    var d = editDistance(a, b);
    if (d === 1) {
      var p = 0;
      while (p < la && p < lb && a.charCodeAt(p) === b.charCodeAt(p)) p++;
      if (la === lb) {
        // Adjacent transposition ("teh" -> "the").
        if (p + 1 < la && a.charCodeAt(p) === b.charCodeAt(p + 1)
          && a.charCodeAt(p + 1) === b.charCodeAt(p)) {
          return cc.transposition;
        }
        // Substitution weighted by QWERTY proximity and vowel confusion.
        var ca = a.charAt(p), cb = b.charAt(p);
        var kd = qwertyDist(ca, cb);
        if (kd <= VITERBI_SCORING.nearKeyDist) return cc.nearSub;
        if (isVowel(ca) && isVowel(cb)) return cc.vowelSub;
        if (kd <= VITERBI_SCORING.medKeyDist) return cc.medSub;
        return cc.farSub;
      }
      // Insertion or deletion: doubled/dropped repeated letters and fat-finger neighbors are cheaper.
      var longer = la > lb ? a : b;
      var extraCh = longer.charAt(p);
      var prevCh = p > 0 ? longer.charAt(p - 1) : "";
      var nextCh = p + 1 < longer.length ? longer.charAt(p + 1) : "";
      if (extraCh === prevCh || extraCh === nextCh) return cc.doubledLetter;
      if (extraCh === "'") return cc.apostrophe;
      if ((prevCh && qwertyDist(extraCh, prevCh) <= VITERBI_SCORING.nearKeyDist)
        || (nextCh && qwertyDist(extraCh, nextCh) <= VITERBI_SCORING.nearKeyDist)) {
        return cc.nearInsDel;
      }
      return cc.otherInsDel;
    }
    if (d === 2) return cc.edit2;
    return cc.fallback;
  }

  Checker.prototype._freqId = function (lower) {
    if (!this.freqRank) return -1;
    var r = this.freqRank.get(lower);
    if (r === undefined && lower.indexOf("'") !== -1) {
      r = this.freqRank.get(lower.replace(/'/g, ""));
    }
    return (typeof r === "number" && r >= 1 && r <= 30000) ? r - 1 : -1;
  };

  // Unigram surprisal in bits (higher = rarer).
  Checker.prototype._unigramBits = function (lower) {
    if (lower === "a" || lower === "i") return VITERBI_SCORING.pronounABits;
    var r = null;
    if (this.freqRank) {
      r = this.freqRank.get(lower);
      if (lower.indexOf("'") !== -1 && Object.prototype.hasOwnProperty.call(CONTRACTION_FREQ_RANK, lower)) {
        var cr = CONTRACTION_FREQ_RANK[lower];
        if (typeof r !== "number" || cr < r) r = cr;
      }
      if (r === undefined && lower.indexOf("'") !== -1) {
        r = this.freqRank.get(lower.replace(/'/g, ""));
      }
    } else if (lower.indexOf("'") !== -1 && Object.prototype.hasOwnProperty.call(CONTRACTION_FREQ_RANK, lower)) {
      r = CONTRACTION_FREQ_RANK[lower];
    }
    if (typeof r === "number" && r > 0) {
      return Math.log2(r + VITERBI_SCORING.unigramOffset) + VITERBI_SCORING.unigramFloorBits;
    }
    if (STOPWORDS.has(lower)) return VITERBI_SCORING.stopwordBits;
    return VITERBI_SCORING.oovBits;
  };

  // Bigram conditional cost -log2 P(word | prevWord) with Stupid Backoff.
  Checker.prototype.lmCost = function (prevLower, lower) {
    if (prevLower && this.bigrams && this.bigrams.size) {
      var id1 = this._freqId(prevLower);
      var id2 = this._freqId(lower);
      if (id1 >= 0 && id2 >= 0) {
        var bg = this.bigrams.get((id1 << 15) | id2);
        if (bg !== undefined) return bg;
      }
    }
    return (prevLower ? VITERBI_SCORING.backoffPenaltyBits : 0) + this._unigramBits(lower);
  };

  Checker.prototype._hasBigram = function (prevLower, lower) {
    if (!prevLower || !this.bigrams || !this.bigrams.size) return false;
    var id1 = this._freqId(prevLower);
    var id2 = this._freqId(lower);
    return id1 >= 0 && id2 >= 0 && this.bigrams.has((id1 << 15) | id2);
  };

  // Context-aware single-word ranking when bigrams are loaded: scores
  // distance-1 candidates by channelCost + P(w | prev) + P(next | w).
  Checker.prototype._contextualRank = function (word, prevLower, nextLower, dicts) {
    if (!this.bigrams || !this.bigrams.size) return null;
    if (!prevLower && !nextLower) return null;
    var lower = spellingKey(word);
    if (this._lookupAutofix(lower)) return null;
    var raw = this._editDistance1Words(lower, dicts);
    if (raw.length < 2) return null;

    var cands = [];
    var anyBigramHit = false;
    for (var i = 0; i < raw.length; i++) {
      var cand = raw[i];
      var norm = spellingKey(cand);
      if (!this._tokenOk(norm, dicts)) continue;
      var hitL = prevLower ? this._hasBigram(prevLower, norm) : false;
      var hitR = nextLower ? this._hasBigram(norm, nextLower) : false;
      if (hitL || hitR) anyBigramHit = true;
      var ch = channelCost(lower, norm);
      var lm = this.lmCost(prevLower, norm) + (nextLower ? this.lmCost(norm, nextLower) : 0);
      cands.push({ text: polishPronounI(correctionStyle(word, cand)), norm: norm, dist: 1, score: ch + lm, hitL: hitL, hitR: hitR, hit: hitL || hitR });
    }
    if (!anyBigramHit || cands.length < 2) return null;
    cands.sort(function (a, b) { return a.score - b.score || a.norm.localeCompare(b.norm); });
    var best = cands[0];
    var second = cands[1];
    var margin = second.score - best.score;
    return {
      suggestions: cands.slice(0, 3).map(function (c) { return c.text; }),
      best: best.text,
      margin: margin,
      confident: best.dist === 1 && (
        (best.hitL && best.hitR && margin >= VITERBI_SCORING.bothSidesMarginBits)
        || (best.hit && margin >= VITERBI_SCORING.oneSideMarginBits)
      ),
    };
  };

  // Character-lattice Viterbi beam decoder for a short phrase window (1..4 tokens,
  // <= 44 letters). Jointly solves missing spaces, extra spaces, shifted spaces,
  // missing apostrophes, and QWERTY character slips using bigram probabilities.
  Checker.prototype.decodePhraseWindow = function (rawPhrase, opts) {
    opts = opts || {};
    var dicts = opts.dicts || this._dictsFor(opts);
    var leftCtx = opts.leftContext ? spellingKey(opts.leftContext) : null;
    var rightCtx = opts.rightContext ? spellingKey(opts.rightContext) : null;
    var maxCharEdits = typeof opts.maxCharEdits === "number" ? opts.maxCharEdits : 1;
    var beamWidth = opts.beamWidth || VITERBI_SCORING.beamWidth;

    var trimmed = rawPhrase.trim();
    if (!trimmed) return [];
    var tokens = trimmed.split(" ");
    var chars = "";
    var spaceBefore = []; // boolean per char index: original had a space right before this char
    for (var t = 0; t < tokens.length; t++) {
      var tok = spellingKey(tokens[t]);
      if (!tok || !/^[a-z']+$/.test(tok)) return [];
      for (var c = 0; c < tok.length; c++) {
        spaceBefore.push(t > 0 && c === 0);
        chars += tok.charAt(c);
      }
    }
    var L = chars.length;
    if (L < 2 || L > 44) return [];

    // Precompute how many original spaces sit strictly inside [pos, end).
    var spacePrefix = new Array(L + 1);
    spacePrefix[0] = 0;
    for (var k = 0; k < L; k++) {
      spacePrefix[k + 1] = spacePrefix[k] + (spaceBefore[k] ? 1 : 0);
    }

    var self = this;
    var SPACE_INS = VITERBI_SCORING.spaceInsertBits;
    var SPACE_DEL = VITERBI_SCORING.spaceDeleteBits;
    var SPACE_SHIFT = VITERBI_SCORING.spaceShiftBits;

    // Cache chunk -> [{ word, editCost, charEdits }] so beam states reuse lookups.
    var chunkCache = new Map();
    function candidatesForChunk(chunk, allowCharEdit) {
      var key = chunk + (allowCharEdit ? "\u0001" : "\u0000");
      var cached = chunkCache.get(key);
      if (cached) return cached;
      var out = [];
      var seen = new Set();
      function add(w, cost, ce) {
        if (!w || seen.has(w)) return;
        seen.add(w);
        out.push({ word: w, editCost: cost, charEdits: ce });
      }
      if (self._tokenOk(chunk, dicts)) {
        add(chunk, 0, 0);
      }
      if (Object.prototype.hasOwnProperty.call(self.autofixMap, chunk)) {
        var mapped = spellingKey(self.autofixMap[chunk]);
        if (mapped && mapped.indexOf(" ") === -1 && self._tokenOk(mapped, dicts)) {
          add(mapped, Math.min(3.6, channelCost(chunk, mapped)), 1);
        }
      }
      // Contraction apostrophe recovery ("dont" -> "don't", "cant" -> "can't", "im" -> "i'm").
      if (chunk.length >= 2 && chunk.length <= 10 && chunk.indexOf("'") === -1) {
        for (var ap = 1; ap < chunk.length; ap++) {
          var withAp = chunk.slice(0, ap) + "'" + chunk.slice(ap);
          if (self._tokenOk(withAp, dicts)) add(withAp, 2.6, 1);
        }
      }
      if (allowCharEdit && chunk.length >= 2 && chunk.length <= 12 && !self._tokenOk(chunk, dicts)) {
        var ed1 = self._editDistance1Words(chunk, dicts);
        if (ed1.length) {
          var ranked = [];
          for (var si = 0; si < ed1.length; si++) {
            var s = spellingKey(ed1[si]);
            if (!self._tokenOk(s, dicts)) continue;
            var ec = channelCost(chunk, s);
            ranked.push({ word: s, editCost: ec, rank: ec + self._unigramBits(s) });
          }
          ranked.sort(function (a, b) { return a.rank - b.rank || a.word.localeCompare(b.word); });
          var cap = Math.min(ranked.length, 8);
          for (var ri = 0; ri < cap; ri++) {
            add(ranked[ri].word, ranked[ri].editCost, 1);
          }
        }
      }
      chunkCache.set(key, out);
      return out;
    }

    // Beam table: beams[pos] = array of hypotheses ending at char index pos.
    var beams = new Array(L + 1);
    for (var b = 0; b <= L; b++) beams[b] = [];
    beams[0].push({
      score: 0,
      lastWord: leftCtx,
      words: [],
      charEdits: 0,
      spaceEdits: 0,
    });

    for (var pos = 0; pos < L; pos++) {
      var states = beams[pos];
      if (!states.length) continue;

      // Viterbi recombination: keep best hypothesis per (lastWord, charEdits).
      if (states.length > 1) {
        var bestByKey = new Map();
        for (var si = 0; si < states.length; si++) {
          var st = states[si];
          var rkey = (st.lastWord || "") + "\u0000" + st.charEdits;
          var prevBest = bestByKey.get(rkey);
          if (!prevBest || st.score < prevBest.score) bestByKey.set(rkey, st);
        }
        states = Array.from(bestByKey.values());
        states.sort(function (x, y) { return x.score - y.score; });
        if (states.length > beamWidth) states.length = beamWidth;
        beams[pos] = states;
      }

      var maxEnd = Math.min(L, pos + 18);
      for (var end = pos + 1; end <= maxEnd; end++) {
        var chunk = chars.slice(pos, end);
        var internalSpaces = spacePrefix[end] - spacePrefix[pos + 1];
        var missingBoundary = pos > 0 && !spaceBefore[pos];
        // A boundary inserted right next to an original space that was just
        // absorbed counts as a single 1-char space shift rather than insert + delete.
        var shiftedAtStart = missingBoundary && (
          (pos > 1 && spaceBefore[pos - 1]) || (pos + 1 < L && spaceBefore[pos + 1])
        );
        var boundaryCost = !missingBoundary ? 0 : (shiftedAtStart ? (SPACE_SHIFT - SPACE_DEL) : SPACE_INS);
        var stepSpaceCost = boundaryCost + internalSpaces * SPACE_DEL;
        var stepSpaceEdits = (missingBoundary ? 1 : 0) + internalSpaces;

        var candsNoEdit = candidatesForChunk(chunk, false);
        var candsWithEdit = null;

        for (var sIdx = 0; sIdx < states.length; sIdx++) {
          var cur = states[sIdx];
          var allowCE = cur.charEdits < maxCharEdits && stepSpaceEdits <= 2;
          var list = allowCE
            ? (candsWithEdit || (candsWithEdit = candidatesForChunk(chunk, true)))
            : candsNoEdit;
          if (!list.length) continue;

          for (var ci = 0; ci < list.length; ci++) {
            var cand = list[ci];
            if (cur.charEdits + cand.charEdits > maxCharEdits) continue;
            var lm = self.lmCost(cur.lastWord, cand.word);
            var nextScore = cur.score + lm + cand.editCost + stepSpaceCost;
            var nextWords = cur.words.concat([cand.word]);
            beams[end].push({
              score: nextScore,
              lastWord: cand.word,
              words: nextWords,
              charEdits: cur.charEdits + cand.charEdits,
              spaceEdits: cur.spaceEdits + stepSpaceEdits,
            });
          }
        }
      }
    }

    var finals = beams[L];
    if (!finals.length) return [];

    // Score right-context transition and deduplicate identical word sequences.
    var byText = new Map();
    for (var fi = 0; fi < finals.length; fi++) {
      var f = finals[fi];
      var total = f.score + (rightCtx ? this.lmCost(f.lastWord, rightCtx) : 0);
      var phrase = f.words.join(" ");
      var existing = byText.get(phrase);
      if (!existing || total < existing.score) {
        byText.set(phrase, {
          text: phrase,
          words: f.words,
          score: total,
          charEdits: f.charEdits,
          spaceEdits: f.spaceEdits,
        });
      }
    }

    var ranked = Array.from(byText.values());
    ranked.sort(function (a, b) { return a.score - b.score || a.text.localeCompare(b.text); });
    return ranked.slice(0, 5);
  };

  function stylePhraseRewrite(originalText, phraseLower) {
    var out = phraseLower;
    if (/^[A-Z][a-z'\u2019]*/.test(originalText)) {
      out = out.charAt(0).toUpperCase() + out.slice(1);
    }
    if (originalText.indexOf("\u2019") !== -1) {
      out = out.replace(/'/g, "\u2019");
    }
    return polishPronounI(out);
  }

  // Runs phrase-level Viterbi decoding over multi-token misspelling clusters
  // and context-disambiguated single misspellings after pair region fixes.
  Checker.prototype.attachViterbiFixes = function (text, words, issues, dicts, typingSpan) {
    var byStart = new Map();
    for (var i = 0; i < issues.length; i++) {
      if (issues[i].kind === "word" && issues[i].classification === "misspelled") {
        if (typingSpan && issues[i].start >= typingSpan.start && issues[i].end <= typingSpan.end) continue;
        byStart.set(issues[i].start, issues[i]);
      }
    }
    if (!byStart.size) return;

    // 1. Multi-token contiguous misspelling clusters (length 2..4, single spaces)
    //    plus single long run-on tokens (e.g. "thequick", "inthemiddle", "aswellas")
    //    and 3-token split contractions ("i do nt know" -> "do nt" -> "don't").
    var visited = new Set();
    for (i = 0; i < words.length; i++) {
      if (visited.has(i) || words[i].cls !== "misspelled" || !byStart.has(words[i].start)) continue;
      if (this.ignoredWords.has(spellingKey(words[i].value))) continue;

      // Expand contiguous single-space cluster of misspellings (up to 4 tokens).
      var cStart = i;
      var cEnd = i;
      while (cEnd + 1 < words.length
        && cEnd - cStart < 3
        && words[cEnd + 1].start === words[cEnd].end + 1
        && text.charAt(words[cEnd].end) === " "
        && words[cEnd + 1].cls === "misspelled"
        && byStart.has(words[cEnd + 1].start)
        && !this.ignoredWords.has(spellingKey(words[cEnd + 1].value))) {
        cEnd++;
      }
      for (var v = cStart; v <= cEnd; v++) visited.add(v);

      // Skip clusters that are a single curated COMMON_TYPOS or personalTypo word (e.g. "teh").
      if (cStart === cEnd && this._lookupAutofix(spellingKey(words[cStart].value))) {
        continue;
      }

      var leftCtx = (cStart > 0 && words[cStart - 1].cls === "ok"
        && words[cStart].start === words[cStart - 1].end + 1
        && text.charAt(words[cStart - 1].end) === " ")
        ? words[cStart - 1].value : null;
      var rightCtx = (cEnd + 1 < words.length && words[cEnd + 1].cls === "ok"
        && words[cEnd + 1].start === words[cEnd].end + 1
        && text.charAt(words[cEnd].end) === " ")
        ? words[cEnd + 1].value : null;

      var spanStart = words[cStart].start;
      var spanEnd = words[cEnd].end;
      var rawSpan = text.slice(spanStart, spanEnd);
      var rawLower = spellingKey(rawSpan);

      // Multi-token misspelling cluster (e.g. "thequick brownfox", "in th ehouse" -> "th ehouse",
      // "goin gto", "beauti ful"): decode with 0 char edits first (pure space segmentation),
      // then allow 1 char edit if needed.
      if (cEnd > cStart) {
        var anyAutofix = false;
        for (var a = cStart; a <= cEnd; a++) {
          if (this._lookupAutofix(spellingKey(words[a].value))) {
            anyAutofix = true;
            break;
          }
        }
        if (anyAutofix) continue;

        var hyps = this.decodePhraseWindow(rawSpan, {
          dicts: dicts,
          leftContext: leftCtx,
          rightContext: rightCtx,
          maxCharEdits: 0,
        });
        if (!hyps.length) {
          hyps = this.decodePhraseWindow(rawSpan, {
            dicts: dicts,
            leftContext: leftCtx,
            rightContext: rightCtx,
            maxCharEdits: 1,
          });
        }
        if (hyps.length && hyps[0].text !== rawLower) {
          var best = hyps[0];
          var margin = hyps.length > 1 ? (hyps[1].score - best.score) : 10.0;
          var autoOk = best.charEdits === 0 && margin >= 3.0;
          var styled = stylePhraseRewrite(rawSpan, best.text);
          var clusterFix = { start: spanStart, end: spanEnd, to: styled, automatic: autoOk, source: "viterbi_phrase", viterbi: true };
          for (var ci = cStart; ci <= cEnd; ci++) {
            var iss = byStart.get(words[ci].start);
            if (!iss) continue;
            if (!iss.regionFix || (cEnd - cStart >= 1 && (iss.regionFix.end - iss.regionFix.start) < (spanEnd - spanStart))) {
              iss.regionFix = clusterFix;
            }
          }
        }
        continue;
      }

      // Single misspelled token: check 2-token contraction split with an adjacent
      // valid word (e.g. "do nt" -> "don't", "ca nt" -> "can't", "wo nt" -> "won't")
      // or multi-word pure missing-space split ("thequick" -> "the quick",
      // "inthemiddle" -> "in the middle", "alotof" -> "a lot of") when no regionFix exists.
      var singleIssue = byStart.get(spanStart);
      if (!singleIssue) continue;

      if (!singleIssue.regionFix && leftCtx && words[cStart - 1].value.length >= 2) {
        var pairSpan = words[cStart - 1].value + " " + words[cStart].value;
        var pairConcat = spellingKey(words[cStart - 1].value + words[cStart].value);
        // Check split contraction ("do nt" -> "don't", "did nt" -> "didn't", "is nt" -> "isn't").
        if (/^[a-z]+nt$/.test(pairConcat) && pairConcat.length <= 10) {
          var contracted = pairConcat.slice(0, -2) + "n't";
          if (this._tokenOk(contracted, dicts) && !this.ignoredWords.has(spellingKey(words[cStart - 1].value))) {
            singleIssue.regionFix = {
              start: words[cStart - 1].start,
              end: spanEnd,
              to: stylePhraseRewrite(pairSpan, contracted),
              automatic: true,
              source: "region_pair",
              viterbi: false,
            };
            continue;
          }
        }
      }

      // Single long run-on token ("inthemiddle" -> "in the middle", "alotof" -> "a lot of",
      // "thequick" -> "the quick") decoded jointly against 1-char-edit single words so
      // normal misspellings like "happines" -> "happiness" still win decisively.
      if (!singleIssue.regionFix && rawLower.length >= 6 && /^[a-z']+$/.test(rawLower)) {
        var zeroHyps = this.decodePhraseWindow(rawSpan, {
          dicts: dicts,
          leftContext: leftCtx,
          rightContext: rightCtx,
          maxCharEdits: 0,
        });
        if (zeroHyps.length && zeroHyps[0].words.length >= 2) {
          var singleHyps = this.decodePhraseWindow(rawSpan, {
            dicts: dicts,
            leftContext: leftCtx,
            rightContext: rightCtx,
            maxCharEdits: 1,
          });
          if (singleHyps.length && singleHyps[0].words.length >= 2 && singleHyps[0].charEdits === 0) {
            var sBest = singleHyps[0];
            var sMargin = singleHyps.length > 1 ? (singleHyps[1].score - sBest.score) : 10.0;
            var allCommon = sBest.words.every(function (w) {
              return w === "a" || w === "i" || (w.length >= 2 && (!this.freqRank || this.rankOf(w) <= 20000));
            }, this);
            if (allCommon && sMargin >= 3.5) {
              singleIssue.regionFix = {
                start: spanStart,
                end: spanEnd,
                to: stylePhraseRewrite(rawSpan, sBest.text),
                automatic: true,
                source: "viterbi_phrase",
                viterbi: true,
              };
              continue;
            }
          }
        }
      }

      // Context-aware disambiguation for single misspellings when bigrams are loaded
      // (e.g. "going ot sleep" -> "to", "out ot town" -> "of", "lives ni London" -> "in").
      if (!singleIssue.regionFix && this.bigrams && this.bigrams.size) {
        var ctxRank = this._contextualRank(singleIssue.value, leftCtx, rightCtx, dicts);
        if (ctxRank) {
          singleIssue.contextSuggestions = ctxRank.suggestions;
          if (ctxRank.confident) {
            singleIssue.contextFix = {
              start: spanStart,
              end: spanEnd,
              to: ctxRank.best,
              automatic: true,
              source: "contextual_bigram",
              viterbi: false,
            };
          }
        }
      }
    }
  };
