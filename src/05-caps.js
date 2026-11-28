  // ---------- caps style and shared sentence-boundary analysis ----------

  function capsStyle(id) {
    for (var i = 0; i < CAPS_STYLES.length; i++) {
      if (CAPS_STYLES[i].id === id) return CAPS_STYLES[i];
    }
    throw new Error("McPhee: unknown caps style '" + id + "'");
  }

  function abbreviationBefore(line, dotIndex) {
    var sliceStart = Math.max(0, dotIndex - 32);
    var m = /[A-Za-z.]+$/.exec(line.slice(sliceStart, dotIndex));
    if (!m) return false;
    if (/^[A-HJ-Z]$/.test(m[0])) return true;
    if (m[0].indexOf(".") !== -1) return true;
    return NON_TERMINAL_ABBREVIATIONS.has(m[0].toLowerCase());
  }

  function capsStartTo(word, startCase) {
    var first = word.charAt(0);
    return (startCase === "upper" ? first.toUpperCase() : first.toLowerCase()) + word.slice(1);
  }

  function capsChangesFrom(text, obs, style) {
    var changes = [];
    obs.starts.forEach(function (s) {
      if (s.startCase === "neutral" || s.startCase === style.startCase) return;
      changes.push({ kind: "start", start: s.start, end: s.end, from: s.value, to: capsStartTo(s.value, style.startCase) });
    });
    if (style.sentenceGap !== null) {
      obs.gaps.forEach(function (g) {
        var from = text.slice(g.start, g.end);
        if (from === style.sentenceGap) return;
        changes.push({ kind: "gap", start: g.start, end: g.end, from: from, to: style.sentenceGap });
      });
    }
    changes.sort(function (a, b) { return a.start - b.start; });
    return changes;
  }

  function applyCapsChanges(text, changes) {
    var sorted = changes.slice().sort(function (a, b) { return b.start - a.start; });
    var out = text;
    var floor = Infinity;
    sorted.forEach(function (c) {
      var actual = text.slice(c.start, c.end);
      if (actual !== c.from) {
        throw new Error("McPhee: caps change at " + c.start + " expects " + JSON.stringify(c.from)
          + " but the text has " + JSON.stringify(actual));
      }
      if (c.end > floor) throw new Error("McPhee: overlapping caps changes at " + c.start);
      out = out.slice(0, c.start) + c.to + out.slice(c.end);
      floor = c.start;
    });
    return out;
  }

  Checker.prototype._capsStartCase = function (word, dicts) {
    var first = word.charAt(0);
    if (/[A-Z]/.test(word.slice(1))) return "neutral";
    if (first === first.toLowerCase()) return "lower";
    if (/^I(?:['\u2019](?:m|ve|d|ll))?$/.test(word)) return "neutral";
    var lower = spellingKey(word);
    if (cultureExpected(lower) || this.cultureWords.has(lower)) return "neutral";
    if (this._classify(lower, dicts) !== "ok") return "neutral";
    return "upper";
  };

  Checker.prototype.capsStartCase = function (word, opts) {
    return this._capsStartCase(word, this._dictsFor(opts));
  };

  Checker.prototype._capsObservationsWithRanges = function (text, ranges, dicts) {
    var self = this;
    var cursor = rangeCursor(ranges);
    var starts = [];
    var gaps = [];
    var lineStarts = [];

    function addStart(pos, lineEnd, fromLineStart) {
      while (pos < lineEnd && CAPS_OPENERS.indexOf(text.charAt(pos)) !== -1) pos++;
      var m = CAPS_WORD_RE.exec(text.slice(pos, Math.min(lineEnd, pos + 64)));
      if (!m || cursor(pos, pos + m[0].length)) return;
      var entry = {
        start: pos,
        end: pos + m[0].length,
        value: m[0],
        startCase: self._capsStartCase(m[0], dicts),
        fromLineStart: !!fromLineStart,
      };
      starts.push(entry);
      if (fromLineStart) lineStarts.push(entry);
    }

    var lineStart = 0;
    while (lineStart <= text.length) {
      var nl = text.indexOf("\n", lineStart);
      var lineEnd = nl === -1 ? text.length : nl;
      var line = text.slice(lineStart, lineEnd);
      if (line.trim() && !/^(?:\t| {4})/.test(line)) {
        var prefixLength = CAPS_LINE_PREFIX_RE.exec(line)[0].length;
        addStart(lineStart + prefixLength, lineEnd, true);
        CAPS_GAP_RE.lastIndex = prefixLength;
        var g;
        while ((g = CAPS_GAP_RE.exec(line)) !== null) {
          if (g[1].length > 1 && !/[!?]/.test(g[1])) continue;
          var gapStart = lineStart + g.index + g[1].length + g[2].length;
          var gapEnd = gapStart + g[3].length;
          if (gapEnd === lineEnd) continue;
          if (g[1] === "." && abbreviationBefore(line, g.index)) continue;
          if (cursor(lineStart + g.index, gapEnd)) continue;
          gaps.push({ start: gapStart, end: gapEnd, width: gapEnd - gapStart });
          addStart(gapEnd, lineEnd, false);
        }
      }
      if (nl === -1) break;
      lineStart = nl + 1;
    }
    return { starts: starts, gaps: gaps };
  };

  // Derives strict-mode sentence starts from the shared caps observation pass
  // so abbreviations (Dr., e.g., J.) and ellipses are never falsely flagged.
  // A wrapped continuation line without a preceding blank line or sentence end
  // is not treated as a strict sentence start; paragraph starts (start of text,
  // after a blank line, or after sentence-ending punctuation on the prior line) are.
  Checker.prototype._strictSentenceStarts = function (text, obs, excludedRanges) {
    var offsets = new Set();
    var cursor = rangeCursor(excludedRanges || []);
    obs.starts.forEach(function (s) {
      if (!/^[a-z]/.test(s.value)) return;
      if (!s.fromLineStart) {
        offsets.add(s.start);
        return;
      }
      var lineStart = text.lastIndexOf("\n", s.start - 1) + 1;
      if (lineStart === 0) {
        offsets.add(s.start);
        return;
      }
      var prevLineEnd = lineStart - 1;
      var prevLineStart = text.lastIndexOf("\n", prevLineEnd - 1) + 1;
      var prevLine = text.slice(prevLineStart, prevLineEnd).replace(/[ \t\r]+$/, "");
      if (!prevLine) {
        offsets.add(s.start);
        return;
      }
      var k = prevLine.length - 1;
      while (k >= 0 && TRAILING_CLOSERS.indexOf(prevLine.charAt(k)) !== -1) k--;
      if (k >= 0 && SENTENCE_ENDS.indexOf(prevLine.charAt(k)) !== -1) {
        if (!(prevLine.charAt(k) === "." && abbreviationBefore(prevLine, k))
          && !cursor(prevLineStart + k, prevLineStart + k + 1)) {
          offsets.add(s.start);
        }
      }
    });
    return offsets;
  };

  Checker.prototype.capsObservations = function (text, opts) {
    return this._capsObservationsWithRanges(
      text,
      this.excludedRanges(text, opts),
      this._dictsFor(opts)
    );
  };

  Checker.prototype.capsReport = function (text, opts) {
    var obs = this.capsObservations(text, opts);
    var starts = { upper: 0, lower: 0, neutral: 0 };
    obs.starts.forEach(function (s) { starts[s.startCase]++; });
    var gaps = { one: 0, two: 0, more: 0 };
    obs.gaps.forEach(function (g) {
      if (g.width === 1) gaps.one++;
      else if (g.width === 2) gaps.two++;
      else gaps.more++;
    });
    var startCase = starts.upper && starts.lower ? "mixed"
      : starts.upper ? "upper" : starts.lower ? "lower" : null;
    var gapKinds = ["one", "two", "more"].filter(function (k) { return gaps[k] > 0; });
    var gapWidth = gapKinds.length > 1 ? "mixed" : gapKinds.length ? gapKinds[0] : null;
    var styles = CAPS_STYLES.map(function (style) {
      var relevant = starts.upper + starts.lower + (style.sentenceGap !== null ? obs.gaps.length : 0);
      var changes = capsChangesFrom(text, obs, style).length;
      return {
        id: style.id, label: style.label, relevant: relevant, changes: changes,
        matchPercent: relevant ? Math.floor(100 * (relevant - changes) / relevant) : null,
      };
    });
    return {
      starts: starts, gaps: gaps, startCase: startCase, gapWidth: gapWidth,
      consistent: startCase !== "mixed" && gapWidth !== "mixed",
      styles: styles,
    };
  };

  Checker.prototype.capsChanges = function (text, styleId, opts) {
    return capsChangesFrom(text, this.capsObservations(text, opts), capsStyle(styleId));
  };

  Checker.prototype.applyCapsChanges = function (text, changes) {
    return applyCapsChanges(text, changes);
  };

  Checker.prototype.convertCaps = function (text, styleId, opts) {
    var changes = this.capsChanges(text, styleId, opts);
    return { text: applyCapsChanges(text, changes), changes: changes };
  };

  Checker.prototype._capsDeparturesFrom = function (text, obs) {
    var issues = [];
    var upper = 0, lower = 0;
    obs.starts.forEach(function (s) {
      if (s.startCase === "upper") upper++;
      else if (s.startCase === "lower") lower++;
    });
    if (upper && lower && upper !== lower) {
      var majority = upper > lower ? "upper" : "lower";
      obs.starts.forEach(function (s) {
        if (s.startCase === "neutral" || s.startCase === majority) return;
        issues.push({
          kind: "caps", capsKind: "start", value: s.value, start: s.start, end: s.end,
          classification: "caps", expected: capsStartTo(s.value, majority),
        });
      });
    }
    var one = 0, two = 0;
    obs.gaps.forEach(function (g) {
      if (g.width === 1) one++;
      else if (g.width === 2) two++;
    });
    if (one && two && one !== two) {
      var gap = one > two ? " " : "  ";
      obs.gaps.forEach(function (g) {
        if (g.width > 2 || g.width === gap.length) return;
        issues.push({
          kind: "caps", capsKind: "gap", value: text.slice(g.start, g.end), start: g.start, end: g.end,
          classification: "caps", expected: gap,
        });
      });
    }
    issues.sort(function (a, b) { return a.start - b.start; });
    return issues;
  };

  Checker.prototype.capsDepartures = function (text, opts) {
    return this._capsDeparturesFrom(text, this.capsObservations(text, opts));
  };
