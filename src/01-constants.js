  var VERSION = MCPHEE_SPEC.version;

  // Keep accented words, contractions, and identifiers intact while preserving
  // UTF-16 offsets for textarea selections.
  var WORD_RE = /[\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*/gu;
  var TOKEN_RE = /([\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*)|( {2,})/gu;
  var TERMINAL_PUNCT_RE = /[.!?\u2026:;"'\u2019\u201d)\]]$/;
  var SENTENCE_ENDS = ".!?\u2026";
  var TRAILING_CLOSERS = "\"'\u2019\u201d)]";

  // Named rule profiles, formality ladder, caps styles, origin families, and
  // lexical tables are loaded directly from MCPHEE_SPEC (spec/rules.json) so
  // Web JS and Android Kotlin share a single source of truth.
  var PROFILES = MCPHEE_SPEC.profiles;

  // Each checker is an independent optionset: on/off, order, and its own
  // params. Formality profiles are presets over these flags.
  var CHECKER_CATALOG = [
    { id: "spell2026", kind: "spell", dictId: "y2026", rule: "misspelled",
      label: "misspellings, 2026 dictionary (pink)",
      profiles: { standard: true, strict: true, casual: true },
      defaultOrder: 0, optional: true },
    { id: "spell", kind: "spell", dictId: "primary", rule: "misspelled",
      label: "misspellings (pink)",
      profiles: { standard: true, strict: true, casual: true },
      defaultOrder: 1 },
    { id: "unknown", kind: "flag", rule: "unknown",
      label: "unknown words (blue)",
      profiles: { standard: true, strict: true, casual: false },
      defaultOrder: 2 },
    { id: "culture", kind: "flag", rule: "culture",
      label: "lowercase nation/group names (teal)",
      profiles: { standard: true, strict: true, casual: false },
      defaultOrder: 3 },
    { id: "echo", kind: "flag", rule: "echo",
      label: "same word or phrase nearby (lavender)",
      profiles: { standard: true, strict: true, casual: false },
      defaultOrder: 4,
      params: [
        { key: "echoWindowWords", label: "echo window (words)", fallback: 50 },
        { key: "echoCommonRank", label: "echo exempt above rank", fallback: 2000 },
      ] },
    { id: "obscureRepeat", kind: "flag", rule: "obscureRepeat",
      label: "rare word reused (green)",
      profiles: { standard: true, strict: true, casual: false },
      defaultOrder: 5,
      params: [
        { key: "obscureRank", label: "obscure below rank", fallback: 10000 },
      ] },
    { id: "sentenceCapitalization", kind: "flag", rule: "sentenceCapitalization",
      label: "sentence capitalization (orange)",
      profiles: { standard: false, strict: true, casual: false },
      defaultOrder: 6 },
    { id: "terminalPunctuation", kind: "flag", rule: "terminalPunctuation",
      label: "terminal punctuation",
      profiles: { standard: false, strict: true, casual: false },
      defaultOrder: 7 },
    { id: "caps", kind: "flag", rule: "caps",
      label: "caps consistency (khaki)",
      profiles: { standard: true, strict: true, casual: true },
      defaultOrder: 8 },
    { id: "doublespace", kind: "flag", rule: "doublespace",
      label: "extra spaces (yellow)",
      profiles: { standard: true, strict: true, casual: true },
      defaultOrder: 9 },
    { id: "origin", kind: "overlay", rule: "origin",
      label: "word origins overlay",
      profiles: { standard: false, strict: false, casual: false },
      defaultOrder: 10, optional: true },
  ];

  var FORMALITY_LEVELS = MCPHEE_SPEC.formalityLevels;

  // ---------- culture rule: nation/group/language names ----------
  var CULTURE_ALLCAPS = MCPHEE_SPEC.cultureAllcaps;
  var CULTURE_WORDS = new Set(MCPHEE_SPEC.cultureWords);

  // ---------- canonical unified vocabulary (spec/vocabulary.json) ----------
  var VOCAB_LOWER = new Set();
  var VOCAB_CASED = {};
  var VOCAB_CASED_EXACT = new Set();
  (function initCanonicalVocabulary() {
    var rankedKeys = Object.keys(MCPHEE_VOCABULARY.ranked || {});
    for (var i = 0; i < rankedKeys.length; i++) {
      VOCAB_LOWER.add(rankedKeys[i]);
    }
    var shorts = MCPHEE_VOCABULARY.shortWords || [];
    for (var j = 0; j < shorts.length; j++) {
      VOCAB_LOWER.add(shorts[j]);
    }
    var shortAcros = MCPHEE_VOCABULARY.shortAcronyms || [];
    for (var a = 0; a < shortAcros.length; a++) {
      var ac = shortAcros[a];
      var acLow = ac.toLowerCase();
      if (!VOCAB_LOWER.has(acLow)) {
        VOCAB_CASED[acLow] = ac;
        VOCAB_CASED_EXACT.add(ac);
      }
    }
    var groups = MCPHEE_VOCABULARY.words || {};
    var groupNames = Object.keys(groups);
    for (var g = 0; g < groupNames.length; g++) {
      var list = groups[groupNames[g]] || [];
      for (var k = 0; k < list.length; k++) {
        var disp = list[k];
        var low = disp.toLowerCase();
        if (disp === low) {
          VOCAB_LOWER.add(low);
        } else {
          VOCAB_CASED[low] = disp;
          VOCAB_CASED_EXACT.add(disp);
        }
      }
    }
  })();

  function parseCommonNames(text) {
    var exact = new Set();
    var byLower = new Map();
    if (!text) return { exact: exact, byLower: byLower };
    var lines = String(text).split(/\r?\n/);
    for (var i = 0; i < lines.length; i++) {
      var s = lines[i].trim();
      if (!s || s.charAt(0) === "#") continue;
      exact.add(s);
      var low = spellingKey(s);
      if (!byLower.has(low)) byLower.set(low, s);
    }
    return { exact: exact, byLower: byLower };
  }

  function cultureExpected(lower) {
    if (CULTURE_ALLCAPS[lower]) return CULTURE_ALLCAPS[lower];
    if (CULTURE_WORDS.has(lower)) return lower.charAt(0).toUpperCase() + lower.slice(1);
    if (Object.prototype.hasOwnProperty.call(VOCAB_CASED, lower)) {
      return VOCAB_CASED[lower];
    }
    return null;
  }

  // Function words and contractions exempt from single-word repetition.
  var STOPWORDS = new Set(MCPHEE_SPEC.stopwords);

  // Ranked contraction frequencies supplement en-30k.txt (which omits apostrophe tokens).
  var CONTRACTION_FREQ_RANK = {};
  MCPHEE_SPEC.contractions.forEach(function (entry) {
    CONTRACTION_FREQ_RANK[entry.display.toLowerCase()] = entry.rank;
  });

  // Classic finger-slips whose right answer typo-js ranks poorly or misses.
  var COMMON_TYPOS = MCPHEE_SPEC.commonTypos;

  // Hunspell suggestion cost grows explosively with word length; 24 chars
  // covers real English words without stalling on pasted tokens.
  var MAX_SUGGEST_LENGTH = 24;

  // ---------- caps style catalog ----------
  var CAPS_STYLES = MCPHEE_SPEC.capsStyles;

  // ---------- word-origin families ----------
  var ORIGIN_META = MCPHEE_SPEC.originMeta;
  var ORIGIN_GROUPS = MCPHEE_SPEC.originGroups;
  var ORIGIN_STEM_RULES = MCPHEE_SPEC.originStemRules;
  var VITERBI_SCORING = MCPHEE_SPEC.viterbiScoring;

  var NON_TERMINAL_ABBREVIATIONS = new Set(MCPHEE_SPEC.nonTerminalAbbreviations);
  var CAPS_LINE_PREFIX_RE = /^ *(?:(?:[-*+>\u2022]|\d+[.)]) +)*/;
  var CAPS_GAP_RE = /([.!?]+)(["'\u2019\u201d)\]]*)( +)/g;
  var CAPS_WORD_RE = /^[\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*/u;
  var CAPS_OPENERS = "\"'\u201c\u2018([";

  function buildCoreExclusions() {
    return MCPHEE_SPEC.nonProseExclusions.core.map(function (pat) {
      return new RegExp(pat, "gi");
    });
  }

  function buildWebExclusions() {
    return MCPHEE_SPEC.nonProseExclusions.core
      .concat(MCPHEE_SPEC.nonProseExclusions.webSocial)
      .map(function (pat) {
        return new RegExp(pat, "gi");
      });
  }

  var _operationCounter = 0;
  function createOperationId() {
    _operationCounter = (_operationCounter + 1) & 0xFFFF;
    return "op_" + Date.now().toString(36) + "_" + _operationCounter.toString(36)
      + "_" + Math.floor(Math.random() * 0xFFFF).toString(36);
  }

  // ---------- string, key, and distance helpers ----------

  function spellingKey(word) {
    return String(word).normalize("NFC").toLowerCase().replace(/\u2019/g, "'");
  }

  function correctionStyle(word, correction) {
    if (/^[A-Z][a-z'\u2019]+$/.test(word)) {
      correction = correction.charAt(0).toUpperCase() + correction.slice(1);
    }
    if (word.indexOf("\u2019") !== -1) correction = correction.replace(/'/g, "\u2019");
    return correction;
  }

  function normWord(word) {
    var n = spellingKey(word);
    if (n.slice(-2) === "'s") n = n.slice(0, -2);
    return n;
  }

  function pluralKey(norm) {
    return norm.length > 4 && norm.slice(-1) === "s" && norm.slice(-2) !== "ss"
      ? norm.slice(0, -1) : norm;
  }

  function phraseTokenNorm(word) {
    return spellingKey(word);
  }

  function repeatKey(value) {
    var tokens = [];
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(String(value))) !== null) {
      tokens.push(phraseTokenNorm(m[0]));
    }
    return tokens.length > 1 ? tokens.join(" ") : pluralKey(normWord(String(value)));
  }

  // Optimal-string-alignment distance (Levenshtein + adjacent transposition
  // counted as 1).
  function editDistance(a, b) {
    var la = a.length, lb = b.length;
    if (Math.abs(la - lb) > 2) return 3;
    var d = [];
    for (var i = 0; i <= la; i++) { d[i] = [i]; }
    for (var j = 0; j <= lb; j++) { d[0][j] = j; }
    for (i = 1; i <= la; i++) {
      for (j = 1; j <= lb; j++) {
        var cost = a[i - 1] === b[j - 1] ? 0 : 1;
        d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + cost);
        if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
          d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
        }
      }
    }
    return d[la][lb];
  }

  function isAdjacentTransposition(a, b) {
    if (a.length !== b.length || a === b) return false;
    for (var i = 0; i < a.length - 1; i++) {
      if (a[i] !== b[i]) {
        return a[i] === b[i + 1] && a[i + 1] === b[i]
          && a.slice(i + 2) === b.slice(i + 2);
      }
    }
    return false;
  }

  function sharedPrefixSuffixLength(a, b) {
    var prefix = 0;
    while (prefix < a.length && prefix < b.length && a[prefix] === b[prefix]) prefix++;
    var suffix = 0;
    while (suffix < a.length - prefix && suffix < b.length - prefix
      && a[a.length - 1 - suffix] === b[b.length - 1 - suffix]) suffix++;
    return prefix + suffix;
  }

  function escapeHtml(s) {
    return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function pronounIForm(lower) {
    return /^i'(?:m|ve|ll|d)$/.test(lower) ? "I" + lower.slice(1) : null;
  }

  function polishPronounI(phrase) {
    return phrase.replace(/(^|\s)i(?=(?:['\u2019](?:m|ve|ll|d))?(?:\s|$))/g, function (_, p) {
      return p + "I";
    });
  }

  // Membership test over sorted [start, end) ranges for monotonically
  // non-decreasing query positions: O(n + m) overall.
  function rangeCursor(ranges) {
    var i = 0;
    return function (pos, end) {
      while (i < ranges.length && ranges[i][1] <= pos) i++;
      return i < ranges.length && ranges[i][0] < (end === undefined ? pos + 1 : end);
    };
  }

  // The word the caret is inside or at the edge of.
  function wordAtCaret(text, caret) {
    if (typeof caret !== "number" || caret < 0) return null;
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(text)) !== null) {
      var start = m.index, end = start + m[0].length;
      if (caret >= start && caret <= end) {
        return { start: start, end: end, value: m[0] };
      }
      if (start > caret) break;
    }
    return null;
  }

  // Only a collapsed selection is typing: a selected word keeps its mark and row.
  function typingCaret(textarea) {
    return textarea.selectionStart === textarea.selectionEnd ? textarea.selectionStart : null;
  }

  // Display-only: omit spelling nags on the in-progress word.
  function hideTypingWord(issues, text, caret) {
    var span = wordAtCaret(text, caret);
    if (!span) return issues;
    return issues.filter(function (issue) {
      if (issue.start < span.start || issue.end > span.end) return true;
      return issue.kind !== "word" && issue.kind !== "culture"
        && issue.kind !== "capitalization" && issue.kind !== "caps";
    });
  }

  // Classifies a run of 2+ spaces. Legitimate runs return null: line-leading
  // indentation, Markdown trailing hard line breaks, and deliberate two-space
  // sentence separators.
  function classifySpaceRun(text, start, length) {
    if (start === 0 || text.charAt(start - 1) === "\n") return null;
    if (/^(?:\r?\n|$)/.test(text.slice(start + length))) return null;
    var i = start - 1;
    while (i >= 0 && TRAILING_CLOSERS.indexOf(text.charAt(i)) !== -1) i--;
    var afterSentence = i >= 0 && SENTENCE_ENDS.indexOf(text.charAt(i)) !== -1;
    if (afterSentence && length === 2) return null;
    return { collapseTo: afterSentence ? "  " : " " };
  }
