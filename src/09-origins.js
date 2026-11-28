  // ---------- word-origin dataset, lookup, report, and Anglo-Saxon equivalents ----------

  function parseOrigins(text) {
    var wordToOrigin = new Map();
    var anglo = new Map();
    if (!text) return { wordToOrigin: wordToOrigin, anglo: anglo };
    var section = "";
    var lines = text.split(/\r?\n/);
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i].trim();
      if (!line || line.charCodeAt(0) === 35) continue;
      if (line === "[origins]") { section = "origins"; continue; }
      if (line === "[anglo]") { section = "anglo"; continue; }
      if (section === "origins") {
        var sp = line.indexOf(" ");
        if (sp <= 0) continue;
        var code = line.slice(0, sp);
        if (!ORIGIN_META[code]) continue;
        var words = line.slice(sp + 1).split(" ");
        for (var j = 0; j < words.length; j++) {
          if (words[j]) wordToOrigin.set(words[j], code);
        }
      } else if (section === "anglo") {
        var eq = line.indexOf("=");
        if (eq <= 0) continue;
        var w = line.slice(0, eq);
        var alts = line.slice(eq + 1).split(",").filter(Boolean);
        if (w && alts.length) anglo.set(w, alts);
      }
    }
    return { wordToOrigin: wordToOrigin, anglo: anglo };
  }

  // Lightweight English inflection/derivation stemmer used only when a surface
  // word is not directly in en-origins.txt.
  function originStemCandidates(lower) {
    var out = [];
    if (lower.endsWith("'s")) out.push(lower.slice(0, -2));
    var base = lower.indexOf("'") !== -1 ? lower.split("'")[0] : lower;
    if (base !== lower) out.push(base);
    var suffixes = [
      ["ies", "y"], ["ied", "y"], ["ier", "y"], ["iest", "y"], ["ily", "y"],
      ["iness", "y"], ["ened", ""], ["ened", "e"], ["ening", ""], ["ening", "e"],
      ["ing", ""], ["ing", "e"], ["ed", ""], ["ed", "e"], ["en", ""], ["en", "e"],
      ["es", ""], ["s", ""], ["ly", ""], ["ness", ""], ["ment", ""],
      ["ful", ""], ["less", ""], ["er", ""], ["er", "e"], ["est", ""],
      ["est", "e"], ["able", ""], ["able", "e"], ["ible", ""],
    ];
    for (var i = 0; i < suffixes.length; i++) {
      var suf = suffixes[i][0], rep = suffixes[i][1];
      if (base.length > suf.length + 2 && base.endsWith(suf)) {
        var stem = base.slice(0, base.length - suf.length) + rep;
        out.push(stem);
        // Doubled final consonant ("running" -> "run", "stopped" -> "stop").
        if (rep === "" && stem.length >= 3 && stem.charAt(stem.length - 1) === stem.charAt(stem.length - 2)) {
          out.push(stem.slice(0, -1));
        }
      }
    }
    return out;
  }

  Checker.prototype.wordOrigin = function (word) {
    if (!this.origins || !word) return null;
    var lower = spellingKey(word);
    if (!lower) return null;
    var map = this.origins.wordToOrigin;
    var code = map.get(lower);
    if (!code) {
      var stems = originStemCandidates(lower);
      for (var i = 0; i < stems.length; i++) {
        code = map.get(stems[i]);
        if (code) break;
      }
    }
    return code ? ORIGIN_META[code] : null;
  };

  Checker.prototype.angloSuggestions = function (word) {
    if (!this.origins || !word) return [];
    var lower = spellingKey(word);
    var alts = this.origins.anglo.get(lower);
    if (!alts) return [];
    return alts.map(function (alt) {
      return correctionStyle(word, alt);
    });
  };

  Checker.prototype.ignoreOriginSuggestion = function (word) {
    var lower = spellingKey(word);
    if (lower) this.ignoredOriginSuggestions.add(lower);
  };

  // Summarizes the word-origin composition of a text and collects non-Germanic
  // words with living Germanic equivalents.
  Checker.prototype.originReport = function (text, opts) {
    var groups = {};
    ORIGIN_GROUPS.forEach(function (g) {
      groups[g.id] = { id: g.id, label: g.label, germanic: g.germanic, count: 0, percent: 0 };
    });
    if (!this.origins) {
      return {
        totalWords: 0, knownWords: 0, unknownWords: 0,
        germanicCount: 0, germanicPercent: null,
        groups: ORIGIN_GROUPS.map(function (g) { return groups[g.id]; }),
        suggestions: [],
      };
    }

    var excluded = rangeCursor(this.excludedRanges(text, opts));
    var totalWords = 0;
    var knownWords = 0;
    var germanicCount = 0;
    var suggMap = new Map();

    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(text)) !== null) {
      var start = m.index;
      var end = start + m[0].length;
      if (excluded(start, end)) continue;
      if (!/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(m[0])) continue;
      totalWords++;
      var info = this.wordOrigin(m[0]);
      if (!info) continue;
      knownWords++;
      groups[info.group].count++;
      if (info.germanic) germanicCount++;

      var lower = spellingKey(m[0]);
      if (!info.germanic && !this.ignoredOriginSuggestions.has(lower)
        && !this.customWords.has(lower) && !this.extraWords.has(lower)) {
        var alts = this.origins.anglo.get(lower);
        if (alts && alts.length) {
          var existing = suggMap.get(lower);
          if (existing) {
            existing.count++;
            existing.spans.push([start, end]);
          } else {
            suggMap.set(lower, {
              word: m[0],
              key: lower,
              origin: info,
              alternatives: alts.slice(),
              count: 1,
              start: start,
              spans: [[start, end]],
            });
          }
        }
      }
    }

    var groupList = ORIGIN_GROUPS.map(function (g) {
      var entry = groups[g.id];
      entry.percent = knownWords ? Math.round((entry.count / knownWords) * 100) : 0;
      return entry;
    });

    var suggestions = Array.from(suggMap.values()).sort(function (a, b) {
      return a.start - b.start;
    });

    return {
      totalWords: totalWords,
      knownWords: knownWords,
      unknownWords: totalWords - knownWords,
      germanicCount: germanicCount,
      germanicPercent: knownWords ? Math.round((germanicCount / knownWords) * 100) : null,
      groups: groupList,
      suggestions: suggestions,
    };
  };

  // Appends non-overlapping origin issues for overlay display when the origin
  // checker is enabled. Never covers a span already flagged by another checker.
  Checker.prototype.addOriginIssues = function (words, issues, opts) {
    if (!this.origins) return;
    var filterGroups = opts && opts.originGroups ? opts.originGroups : null;
    var occupied = issues
      .map(function (it) { return [it.start, it.end]; })
      .sort(function (a, b) { return a[0] - b[0] || a[1] - b[1]; });
    var cursor = rangeCursor(occupied);

    for (var i = 0; i < words.length; i++) {
      var w = words[i];
      if (w.cls !== "ok") continue;
      if (cursor(w.start, w.end)) continue;
      var info = this.wordOrigin(w.value);
      if (!info) continue;
      if (filterGroups && filterGroups.length && filterGroups.indexOf(info.group) === -1) continue;
      issues.push({
        kind: "origin",
        value: w.value,
        start: w.start,
        end: w.end,
        classification: "origin-" + info.group,
        originCode: info.code,
        originLabel: info.label,
        originGroup: info.group,
        germanic: info.germanic,
      });
    }
  };

  // Replaces every non-excluded prose occurrence of `wordKey` with a living
  // Germanic equivalent, preserving each occurrence's case and apostrophe style.
  Checker.prototype.applyOriginReplacement = function (textarea, wordKey, replacement, opts) {
    var text = textarea.value;
    var targetKey = spellingKey(wordKey);
    var excluded = rangeCursor(this.excludedRanges(text, opts));
    var edits = [];
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(text)) !== null) {
      var start = m.index;
      var end = start + m[0].length;
      if (excluded(start, end)) continue;
      if (spellingKey(m[0]) !== targetKey) continue;
      edits.push({ start: start, end: end, to: correctionStyle(m[0], replacement) });
    }
    return applyEdits(textarea, edits);
  };
