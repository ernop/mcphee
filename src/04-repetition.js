  // ---------- repetition detectors, concordance, and repetition report ----------

  // Finds every exact repeated multi-word sequence without a phrase list.
  // Candidate starts within echoWindowWords are extended to their maximal
  // identical sequence and collapsed so nested subphrases do not duplicate rows.
  Checker.prototype.addPhraseRepetitionIssues = function (text, words, excludedList, issues, echoWindowWords) {
    var covered = new Set();
    if (words.length < 4) return covered;

    var norms = new Array(words.length);
    var valid = new Array(words.length);
    for (var i = 0; i < words.length; i++) {
      var norm = phraseTokenNorm(words[i].value);
      norms[i] = norm;
      valid[i] = words[i].cls === "ok"
        && !this.customWords.has(norm) && !this.extraWords.has(norm);
    }

    var segments = new Array(words.length);
    var segment = 0;
    var rangeIndex = 0;
    segments[0] = segment;
    for (i = 1; i < words.length; i++) {
      var gapStart = words[i - 1].end;
      var gapEnd = words[i].start;
      while (rangeIndex < excludedList.length && excludedList[rangeIndex][1] <= gapStart) {
        rangeIndex++;
      }
      var crossesExcluded = rangeIndex < excludedList.length
        && excludedList[rangeIndex][0] < gapEnd
        && excludedList[rangeIndex][1] > gapStart;
      if (crossesExcluded || !/^\s+$/.test(text.slice(gapStart, gapEnd))) segment++;
      segments[i] = segment;
    }

    var candidates = new Map();
    for (i = 0; i < words.length; i++) {
      if (!valid[i]) continue;
      for (var j = i + 2; j < words.length && j - i <= echoWindowWords; j++) {
        if (!valid[j] || norms[i] !== norms[j]) continue;

        if (i > 0 && j > 0
          && valid[i - 1] && valid[j - 1]
          && segments[i - 1] === segments[i]
          && segments[j - 1] === segments[j]
          && norms[i - 1] === norms[j - 1]) {
          continue;
        }

        var length = 0;
        var maxLength = j - i;
        while (length < maxLength
          && i + length < words.length && j + length < words.length
          && valid[i + length] && valid[j + length]
          && segments[i + length] === segments[i]
          && segments[j + length] === segments[j]
          && norms[i + length] === norms[j + length]) {
          length++;
        }
        if (length < 2) continue;

        var key = norms.slice(i, i + length).join(" ");
        var entry = candidates.get(key);
        if (!entry) {
          entry = { key: key, wordCount: length, indexes: new Set(), minDistance: j - i };
          candidates.set(key, entry);
        }
        entry.indexes.add(i);
        entry.indexes.add(j);
        entry.minDistance = Math.min(entry.minDistance, j - i);
      }
    }

    // Sorted merged occupied spans enable O(log m) binary search instead of an
    // O(m) linear scan for every candidate occurrence.
    var occupied = [];
    if (issues.length) {
      var rawOcc = issues
        .map(function (issue) { return [issue.start, issue.end]; })
        .sort(function (a, b) { return a[0] - b[0] || a[1] - b[1]; });
      rawOcc.forEach(function (r) {
        var last = occupied[occupied.length - 1];
        if (last && r[0] <= last[1]) {
          if (r[1] > last[1]) last[1] = r[1];
        } else {
          occupied.push(r);
        }
      });
    }

    function overlapsOccupied(start, end) {
      var lo = 0, hi = occupied.length - 1;
      while (lo <= hi) {
        var mid = (lo + hi) >> 1;
        if (occupied[mid][1] <= start) lo = mid + 1;
        else if (occupied[mid][0] >= end) hi = mid - 1;
        else return true;
      }
      return false;
    }

    var groups = [];
    candidates.forEach(function (entry) {
      var indexes = Array.from(entry.indexes).sort(function (a, b) { return a - b; });
      var usable = [];
      var lastEndIndex = -1;
      indexes.forEach(function (index) {
        var endIndex = index + entry.wordCount - 1;
        if (index < lastEndIndex) return;
        var start = words[index].start;
        var end = words[endIndex].end;
        if (overlapsOccupied(start, end)) return;
        usable.push(index);
        lastEndIndex = index + entry.wordCount;
      });
      if (usable.length >= 2) {
        entry.indexes = usable;
        entry.coverage = usable.length * entry.wordCount;
        groups.push(entry);
      }
    });

    groups.sort(function (a, b) {
      return b.coverage - a.coverage
        || b.indexes.length - a.indexes.length
        || b.wordCount - a.wordCount
        || a.minDistance - b.minDistance
        || a.indexes[0] - b.indexes[0];
    });

    var self = this;
    groups.forEach(function (entry) {
      var available = entry.indexes.filter(function (index) {
        for (var k = index; k < index + entry.wordCount; k++) {
          if (covered.has(k)) return false;
        }
        return true;
      });
      if (available.length < 2) return;

      var minDistance = Infinity;
      for (var a = 1; a < available.length; a++) {
        minDistance = Math.min(minDistance, available[a] - available[a - 1]);
      }
      available.forEach(function (index) {
        for (var k = index; k < index + entry.wordCount; k++) covered.add(k);
      });

      if (self.ignoredRepeats.has(entry.key)) return;
      available.forEach(function (index) {
        var endIndex = index + entry.wordCount - 1;
        issues.push({
          kind: "echo",
          value: text.slice(words[index].start, words[endIndex].end),
          start: words[index].start,
          end: words[endIndex].end,
          classification: "echo",
          norm: entry.key,
          distance: minDistance,
          phraseWords: entry.wordCount,
        });
      });
    });
    return covered;
  };

  Checker.prototype.addRepetitionIssues = function (words, rules, issues, phraseCovered, params) {
    var norms = new Array(words.length);
    for (var i = 0; i < words.length; i++) {
      var w = words[i];
      if (w.cls !== "ok" || phraseCovered.has(i)) { norms[i] = null; continue; }
      var n = normWord(w.value);
      if (n.length < 4 || STOPWORDS.has(n)
        || this.customWords.has(n) || this.extraWords.has(n)
        || this.isRepeatExempt(n)
        || this.ignoredRepeats.has(pluralKey(n))) { norms[i] = null; continue; }
      norms[i] = n;
    }
    var echoFlagged = new Set();
    if (rules.echo) {
      var lastSeen = new Map();
      for (i = 0; i < words.length; i++) {
        var norm = norms[i];
        if (!norm) continue;
        var rank = this.rankOf(norm);
        if (rank !== null && rank < params.echoCommonRank) continue;
        var key = pluralKey(norm);
        var prev = lastSeen.get(key);
        if (prev !== undefined && i - prev <= params.echoWindowWords) {
          var distance = i - prev;
          if (!echoFlagged.has(prev)) {
            echoFlagged.add(prev);
            issues.push({ kind: "echo", value: words[prev].value, start: words[prev].start, end: words[prev].end, classification: "echo", norm: key, distance: distance });
          }
          echoFlagged.add(i);
          issues.push({ kind: "echo", value: words[i].value, start: words[i].start, end: words[i].end, classification: "echo", norm: key, distance: distance });
        }
        lastSeen.set(key, i);
      }
    }
    if (rules.obscureRepeat && this.freqRank) {
      var occurrences = new Map();
      for (i = 0; i < words.length; i++) {
        var n2 = norms[i];
        if (!n2 || echoFlagged.has(i)) continue;
        if (this.rankOf(n2) < params.obscureRank) continue;
        var k2 = pluralKey(n2);
        if (!occurrences.has(k2)) occurrences.set(k2, []);
        occurrences.get(k2).push(i);
      }
      occurrences.forEach(function (idxs, key) {
        if (idxs.length < 2) return;
        idxs.forEach(function (wi) {
          issues.push({ kind: "obscure", value: words[wi].value, start: words[wi].start, end: words[wi].end, classification: "obscure", norm: key, count: idxs.length });
        });
      });
    }
  };

  Checker.prototype.concordance = function (text, word) {
    var target = pluralKey(normWord(String(word)));
    var occurrences = [];
    var total = 0;
    var excluded = rangeCursor(this.excludedRanges(text));
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(text)) !== null) {
      if (excluded(m.index, m.index + m[0].length)) continue;
      if (pluralKey(normWord(m[0])) === target) {
        occurrences.push({ value: m[0], start: m.index, end: m.index + m[0].length, wordIndex: total });
      }
      total++;
    }
    var gaps = [];
    for (var i = 1; i < occurrences.length; i++) {
      gaps.push(occurrences[i].wordIndex - occurrences[i - 1].wordIndex);
    }
    return { word: String(word), key: target, count: occurrences.length, totalWords: total, occurrences: occurrences, gaps: gaps };
  };

  Checker.prototype.repetitionReport = function (text, opts) {
    opts = opts || {};
    var minLength = opts.minLength || 3;
    var limit = opts.limit || 25;
    var byKey = new Map();
    var total = 0;
    var excluded = rangeCursor(this.excludedRanges(text, opts));
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(text)) !== null) {
      if (excluded(m.index, m.index + m[0].length)) continue;
      var norm = normWord(m[0]);
      if (norm.length >= minLength && !this.customWords.has(norm) && !this.extraWords.has(norm)) {
        var key = pluralKey(norm);
        if (!this.ignoredRepeats.has(key)) {
          var entry = byKey.get(key);
          if (!entry) { entry = { value: m[0], indexes: [], firstStart: m.index }; byKey.set(key, entry); }
          entry.indexes.push(total);
        }
      }
      total++;
    }
    var rows = [];
    var self = this;
    byKey.forEach(function (entry, key) {
      var k = entry.indexes.length;
      if (k < 2) return;
      var minGap = Infinity;
      for (var i = 1; i < k; i++) {
        minGap = Math.min(minGap, entry.indexes[i] - entry.indexes[i - 1]);
      }
      var expectedGap = total / k;
      var rank = self.rankOf(key);
      var rare = self.isNotRare(key) ? false : (rank === null ? false : rank >= self.obscureRank);
      rows.push({
        value: entry.value, key: key, count: k,
        minGap: minGap, expectedGap: Math.round(expectedGap),
        rank: rank === Infinity ? null : rank, rare: rare,
        score: expectedGap / Math.max(minGap, 1),
        firstStart: entry.firstStart,
      });
    });
    rows.sort(function (a, b) {
      if (a.rare !== b.rare) return a.rare ? -1 : 1;
      return b.score - a.score;
    });
    return { totalWords: total, rows: rows.slice(0, limit) };
  };
