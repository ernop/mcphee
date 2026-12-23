  // ---------- Personal Style: protected punctuated forms, shorthands, preferences, consistency ----------

  var VALID_STYLE_PROFILES = ["casual", "standard", "strict"];

  function styleNorm(s) {
    return spellingKey(String(s == null ? "" : s).trim());
  }

  function toLookupString(text) {
    var out = "";
    for (var i = 0; i < text.length; i++) {
      var code = text.charCodeAt(i);
      if (code >= 65 && code <= 90) {
        out += String.fromCharCode(code + 32);
      } else if (code === 0x2019) {
        out += "'";
      } else {
        out += text.charAt(i);
      }
    }
    return out;
  }

  function isAsciiWordChar(ch) {
    if (!ch) return false;
    var c = ch.charCodeAt(0);
    return (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95;
  }

  function isActiveStyleEntry(entry) {
    return !!(entry && (entry.deletedAtMs === null || entry.deletedAtMs === undefined));
  }

  function normalizeProfileList(profiles) {
    if (!Array.isArray(profiles) || !profiles.length) return [];
    var seen = new Set();
    var out = [];
    for (var i = 0; i < profiles.length; i++) {
      var p = String(profiles[i] || "").trim().toLowerCase();
      if (VALID_STYLE_PROFILES.indexOf(p) !== -1 && !seen.has(p)) {
        seen.add(p);
        out.push(p);
      }
    }
    return out;
  }

  function validatePersonalStyle(bundle) {
    var errors = [];
    if (!bundle || typeof bundle !== "object") {
      return { valid: false, errors: [{ code: "INVALID_BUNDLE", message: "Personal style bundle must be an object." }] };
    }
    if (bundle.schemaVersion !== undefined && bundle.schemaVersion !== 1) {
      errors.push({ code: "UNSUPPORTED_SCHEMA", message: "Unsupported schemaVersion: " + bundle.schemaVersion });
    }

    var shorthands = Array.isArray(bundle.shorthands) ? bundle.shorthands.filter(isActiveStyleEntry) : [];
    var shorthandByProfile = {};
    for (var si = 0; si < shorthands.length; si++) {
      var sh = shorthands[si];
      var trigNorm = styleNorm(sh.trigger);
      var exp = String(sh.expansion || "").trim();
      var shProfs = normalizeProfileList(sh.profiles);
      if (trigNorm.length < 2 || !exp) {
        errors.push({ code: "INVALID_SHORTHAND", id: sh.id, message: "Shorthand requires trigger length >= 2 and non-empty expansion." });
        continue;
      }
      if (sh.activation !== "chip" && sh.activation !== "auto") {
        errors.push({ code: "INVALID_ACTIVATION", id: sh.id, message: "Shorthand activation must be 'chip' or 'auto'." });
      }
      if (!shProfs.length) {
        errors.push({ code: "INVALID_PROFILES", id: sh.id, message: "Shorthand must specify at least one valid profile." });
        continue;
      }
      for (var sp = 0; sp < shProfs.length; sp++) {
        var prof = shProfs[sp];
        var key = prof + ":" + trigNorm;
        if (shorthandByProfile[key]) {
          errors.push({ code: "DUPLICATE_SHORTHAND", id: sh.id, message: "Duplicate shorthand trigger '" + sh.trigger + "' in profile '" + prof + "'." });
        } else {
          shorthandByProfile[key] = sh.id || trigNorm;
        }
      }
    }

    var prefs = Array.isArray(bundle.preferredForms) ? bundle.preferredForms.filter(isActiveStyleEntry) : [];
    var edgesByProfile = { casual: {}, standard: {}, strict: {} };
    for (var pi = 0; pi < prefs.length; pi++) {
      var pf = prefs[pi];
      var fromNorm = styleNorm(pf.from);
      var toNorm = styleNorm(pf.to);
      var pfProfs = normalizeProfileList(pf.profiles);
      if (!fromNorm || !toNorm) {
        errors.push({ code: "INVALID_PREFERRED_RULE", id: pf.id, message: "Preferred form rule requires non-empty from and to." });
        continue;
      }
      if (fromNorm === toNorm) {
        errors.push({ code: "SELF_MAPPING", id: pf.id, message: "Preferred form cannot map '" + pf.from + "' to itself." });
        continue;
      }
      if (pf.mode !== "suggest" && pf.mode !== "enforce") {
        errors.push({ code: "INVALID_MODE", id: pf.id, message: "Preferred form mode must be 'suggest' or 'enforce'." });
      }
      if (pf.contextDependent && pf.mode === "enforce") {
        errors.push({ code: "CONTEXT_DEPENDENT_ENFORCE", id: pf.id, message: "Context-dependent preferred form '" + pf.from + "' -> '" + pf.to + "' may only use mode='suggest'." });
      }
      if (!pfProfs.length) {
        errors.push({ code: "INVALID_PROFILES", id: pf.id, message: "Preferred form rule must specify at least one valid profile." });
        continue;
      }
      for (var pp = 0; pp < pfProfs.length; pp++) {
        var profName = pfProfs[pp];
        var graph = edgesByProfile[profName];
        if (Object.prototype.hasOwnProperty.call(graph, fromNorm)) {
          errors.push({ code: "DUPLICATE_FROM", id: pf.id, message: "Conflicting preferred form for '" + pf.from + "' in profile '" + profName + "'." });
        } else {
          graph[fromNorm] = toNorm;
        }
      }
    }

    // Cycle detection per profile on preferredForms directed graph.
    for (var gi = 0; gi < VALID_STYLE_PROFILES.length; gi++) {
      var gProf = VALID_STYLE_PROFILES[gi];
      var g = edgesByProfile[gProf];
      var state = {};
      var nodes = Object.keys(g);
      var foundCycle = false;
      for (var ni = 0; ni < nodes.length && !foundCycle; ni++) {
        var cur = nodes[ni];
        if (state[cur]) continue;
        var pathSet = {};
        while (cur && Object.prototype.hasOwnProperty.call(g, cur)) {
          if (pathSet[cur]) {
            errors.push({ code: "CYCLE", message: "Preferred form rules form a cycle involving '" + cur + "' in profile '" + gProf + "'." });
            foundCycle = true;
            break;
          }
          if (state[cur] === 2) break;
          pathSet[cur] = true;
          state[cur] = 1;
          cur = g[cur];
        }
        Object.keys(pathSet).forEach(function (k) { state[k] = 2; });
      }
    }

    var consistency = Array.isArray(bundle.consistencyRules) ? bundle.consistencyRules.filter(isActiveStyleEntry) : [];
    for (var ci = 0; ci < consistency.length; ci++) {
      var cr = consistency[ci];
      var forms = Array.isArray(cr.forms) ? cr.forms.map(function (f) { return String(f || "").trim(); }).filter(Boolean) : [];
      var norms = [];
      var formSet = new Set();
      for (var fi = 0; fi < forms.length; fi++) {
        var fn = styleNorm(forms[fi]);
        if (fn && !formSet.has(fn)) {
          formSet.add(fn);
          norms.push(fn);
        }
      }
      if (norms.length < 2) {
        errors.push({ code: "INVALID_CONSISTENCY_FORMS", id: cr.id, message: "Consistency rule requires at least two distinct forms." });
      }
      if (cr.mode !== "off" && cr.mode !== "warn_mixed" && cr.mode !== "require_preferred") {
        errors.push({ code: "INVALID_MODE", id: cr.id, message: "Consistency rule mode must be 'off', 'warn_mixed', or 'require_preferred'." });
      }
      if (cr.mode === "require_preferred") {
        var prefNorm = styleNorm(cr.preferredForm);
        if (!prefNorm || !formSet.has(prefNorm)) {
          errors.push({ code: "INVALID_PREFERRED_FORM", id: cr.id, message: "Consistency rule with mode='require_preferred' must specify preferredForm listed in forms." });
        }
      }
    }

    return { valid: errors.length === 0, errors: errors };
  }

  function findQuotedSpans(text) {
    var spans = [];
    var i = 0;
    var n = text.length;
    while (i < n) {
      var ch = text.charAt(i);
      if (ch === "\"" || ch === "\u201c") {
        var closeChar = ch === "\u201c" ? "\u201d" : "\"";
        var j = i + 1;
        while (j < n && text.charAt(j) !== closeChar && text.charAt(j) !== "\n" && text.charAt(j) !== "\r") {
          j++;
        }
        if (j < n && text.charAt(j) === closeChar) {
          spans.push([i, j + 1]);
          i = j + 1;
          continue;
        }
      }
      i++;
    }
    return spans;
  }

  function preserveStyleCase(observed, replacement) {
    if (!observed || !replacement) return replacement;
    // Preserve explicit internal/proper casing in replacement (e.g. SpaceX, iPhone, McPhee).
    var repLetters = replacement.replace(/[^A-Za-z]/g, "");
    var repHasUpper = /[A-Z]/.test(repLetters);
    var repHasLower = /[a-z]/.test(repLetters);
    if (repHasUpper && repHasLower) return replacement;

    var obsLetters = observed.replace(/[^A-Za-z]/g, "");
    if (obsLetters.length >= 2 && obsLetters === obsLetters.toUpperCase() && !repHasUpper) {
      return replacement.toUpperCase();
    }
    if (observed.charAt(0) >= "A" && observed.charAt(0) <= "Z" && !repHasUpper) {
      return replacement.charAt(0).toUpperCase() + replacement.slice(1);
    }
    return replacement;
  }

  function rangesOverlap(list, start, end) {
    for (var i = 0; i < list.length; i++) {
      if (list[i][0] < end && list[i][1] > start) return true;
    }
    return false;
  }

  function matchFormsBoundaryAware(text, lookupText, forms, skipRanges) {
    var sorted = forms.slice().sort(function (a, b) {
      return b.norm.length - a.norm.length || (a.norm < b.norm ? -1 : a.norm > b.norm ? 1 : 0);
    });
    var occupied = [];
    var matches = [];
    var n = text.length;

    for (var fi = 0; fi < sorted.length; fi++) {
      var entry = sorted[fi];
      var needle = entry.norm;
      var len = needle.length;
      if (!len) continue;
      var pos = 0;
      while (pos <= n - len) {
        var idx = lookupText.indexOf(needle, pos);
        if (idx === -1) break;
        pos = idx + 1;
        var end = idx + len;
        if (rangesOverlap(skipRanges, idx, end) || rangesOverlap(occupied, idx, end)) continue;

        // Left boundary check
        if (idx > 0) {
          var prev = text.charAt(idx - 1);
          if (isAsciiWordChar(prev)) continue;
          if (needle.charAt(0) !== "/" && prev === "/") continue;
          // Single-quote guard: 'to' closes an opening quote rather than matching trailing-apostrophe form to'.
          if (needle.charAt(len - 1) === "'" && (prev === "'" || prev === "\u2018")) continue;
        }
        // Right boundary check
        if (end < n) {
          var next = text.charAt(end);
          if (isAsciiWordChar(next)) continue;
          if (needle.charAt(len - 1) === "/" && next === "/") continue;
          if (needle.charAt(len - 1) !== "'" && (next === "'" || next === "\u2019")
            && end + 1 < n && isAsciiWordChar(text.charAt(end + 1))) {
            continue;
          }
        }

        occupied.push([idx, end]);
        matches.push({
          start: idx,
          end: end,
          text: text.slice(idx, end),
          entry: entry,
        });
      }
    }

    matches.sort(function (a, b) { return a.start - b.start || a.end - b.end; });
    return matches;
  }

  function PersonalFormIndex(bundle) {
    var b = bundle && typeof bundle === "object" ? bundle : {};
    this.customWords = Array.isArray(b.customWords) ? b.customWords.filter(isActiveStyleEntry) : [];
    this.shorthands = Array.isArray(b.shorthands) ? b.shorthands.filter(isActiveStyleEntry) : [];
    this.preferredForms = Array.isArray(b.preferredForms) ? b.preferredForms.filter(isActiveStyleEntry) : [];
    this.consistencyRules = Array.isArray(b.consistencyRules) ? b.consistencyRules.filter(isActiveStyleEntry) : [];

    var protMap = {};
    var addProtected = function (raw) {
      var form = String(raw || "").trim();
      var norm = styleNorm(form);
      if (norm && !protMap[norm]) protMap[norm] = { norm: norm, form: form };
    };
    this.customWords.forEach(function (cw) { addProtected(cw.form); });
    this.preferredForms.forEach(function (pf) { addProtected(pf.to); });
    this.shorthands.forEach(function (sh) {
      if (/[^A-Za-z0-9]/.test(String(sh.trigger || ""))) addProtected(sh.trigger);
    });
    this.protectedEntries = Object.keys(protMap).map(function (k) { return protMap[k]; });
  }

  PersonalFormIndex.prototype.isEmpty = function () {
    return !this.protectedEntries.length && !this.preferredForms.length && !this.consistencyRules.length;
  };

  PersonalFormIndex.prototype.findProtectedSpans = function (text, excludedRanges) {
    if (!text || !this.protectedEntries.length) return [];
    var lookup = toLookupString(text);
    var skip = excludedRanges || [];
    return matchFormsBoundaryAware(text, lookup, this.protectedEntries, skip).map(function (m) {
      return { start: m.start, end: m.end, text: m.text, form: m.entry.form };
    });
  };

  PersonalFormIndex.prototype.findStyleIssues = function (text, profile, excludedRanges) {
    if (!text) return [];
    var prof = String(profile || "standard").toLowerCase();
    var lookup = toLookupString(text);
    var skip = (excludedRanges || []).concat(findQuotedSpans(text));
    var issues = [];
    var claimed = [];

    // 1. Profile-scoped preferred form rules
    var activePrefs = [];
    for (var i = 0; i < this.preferredForms.length; i++) {
      var pf = this.preferredForms[i];
      if (normalizeProfileList(pf.profiles).indexOf(prof) !== -1) {
        activePrefs.push({
          norm: styleNorm(pf.from),
          from: pf.from,
          to: pf.to,
          automatic: pf.mode === "enforce" && !pf.contextDependent,
          ruleId: pf.id || ("pf_" + i),
        });
      }
    }
    if (activePrefs.length) {
      var prefMatches = matchFormsBoundaryAware(text, lookup, activePrefs, skip);
      for (var pm = 0; pm < prefMatches.length; pm++) {
        var m = prefMatches[pm];
        var target = preserveStyleCase(m.text, m.entry.to);
        if (target === m.text) continue;
        claimed.push([m.start, m.end]);
        issues.push({
          kind: "style_preference",
          classification: "style_preference",
          value: m.text,
          start: m.start,
          end: m.end,
          expected: target,
          automatic: m.entry.automatic,
          ruleId: m.entry.ruleId,
          message: "Preferred style form: '" + target + "' instead of '" + m.text + "'",
        });
      }
    }

    // 2. Document-level consistency rules
    var skipConsistency = skip.concat(claimed);
    for (var ci = 0; ci < this.consistencyRules.length; ci++) {
      var cr = this.consistencyRules[ci];
      if (!cr || cr.mode === "off") continue;
      if (normalizeProfileList(cr.profiles).indexOf(prof) === -1) continue;
      var variants = (cr.forms || []).map(function (f) {
        return { norm: styleNorm(f), form: String(f).trim() };
      }).filter(function (v) { return !!v.norm; });
      if (variants.length < 2) continue;

      var hits = matchFormsBoundaryAware(text, lookup, variants, skipConsistency);
      if (!hits.length) continue;

      var preferredNorm = null;
      var preferredForm = null;
      if (cr.mode === "require_preferred" && cr.preferredForm) {
        preferredNorm = styleNorm(cr.preferredForm);
        preferredForm = String(cr.preferredForm).trim();
      } else if (cr.mode === "warn_mixed") {
        var counts = {};
        var firstPos = {};
        var formByNorm = {};
        for (var hi = 0; hi < hits.length; hi++) {
          var hn = hits[hi].entry.norm;
          counts[hn] = (counts[hn] || 0) + 1;
          if (firstPos[hn] === undefined) {
            firstPos[hn] = hits[hi].start;
            formByNorm[hn] = hits[hi].entry.form;
          }
        }
        var distinct = Object.keys(counts);
        if (distinct.length < 2) continue;
        distinct.sort(function (a, b) {
          return (counts[b] - counts[a]) || (firstPos[a] - firstPos[b]);
        });
        preferredNorm = distinct[0];
        preferredForm = formByNorm[preferredNorm];
      }

      if (!preferredNorm || !preferredForm) continue;
      for (var k = 0; k < hits.length; k++) {
        var h = hits[k];
        if (h.entry.norm === preferredNorm) continue;
        var fixTo = preserveStyleCase(h.text, preferredForm);
        if (fixTo === h.text) continue;
        issues.push({
          kind: "style_consistency",
          classification: "style_consistency",
          value: h.text,
          start: h.start,
          end: h.end,
          expected: fixTo,
          automatic: false,
          ruleId: cr.id || ("cr_" + ci),
          message: "Mixed style variants (" + cr.name + "): use '" + fixTo + "' consistently",
        });
      }
    }

    issues.sort(function (a, b) { return a.start - b.start || a.end - b.end; });
    return issues;
  };

  var PersonalStyle = {
    validate: validatePersonalStyle,
    buildIndex: function (bundle) { return new PersonalFormIndex(bundle); },
    findQuotedSpans: findQuotedSpans,
    preserveCase: preserveStyleCase,
  };
