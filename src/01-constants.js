  var VERSION = MCPHEE_SPEC.version;

  // Keep accented words, contractions, and identifiers intact while preserving
  // UTF-16 offsets for textarea selections.
  var WORD_RE = /[\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*/gu;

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
  var CAPS_STYLES = MCPHEE_SPEC.capsStyles;
  var ORIGIN_META = MCPHEE_SPEC.originMeta;
  var ORIGIN_GROUPS = MCPHEE_SPEC.originGroups;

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
  function createOperationId(prefix) {
    _operationCounter = (_operationCounter + 1) & 0xFFFF;
    return (prefix || "op") + "_" + Date.now().toString(36) + "_" + _operationCounter.toString(36)
      + "_" + Math.floor(Math.random() * 0xFFFF).toString(36);
  }

  function spellingKey(word) {
    return String(word).normalize("NFC").toLowerCase().replace(/\u2019/g, "'");
  }

  function correctionStyle(word, correction) {
    if (/^[A-Z][a-z'\u2019]+$/.test(word)) {
      var firstWord = correction.split(" ")[0];
      if (!/[A-Z]/.test(firstWord.slice(1))) {
        correction = correction.charAt(0).toUpperCase() + correction.slice(1);
      }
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

  function repeatKey(value) {
    var tokens = [];
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(String(value))) !== null) {
      tokens.push(spellingKey(m[0]));
    }
    return tokens.length > 1 ? tokens.join(" ") : pluralKey(normWord(String(value)));
  }

  function escapeHtml(s) {
    return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function rangeCursor(ranges) {
    var i = 0;
    return function (pos, end) {
      while (i < ranges.length && ranges[i][1] <= pos) i++;
      return i < ranges.length && ranges[i][0] < (end === undefined ? pos + 1 : end);
    };
  }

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

  function typingCaret(textarea) {
    return textarea.selectionStart === textarea.selectionEnd ? textarea.selectionStart : null;
  }
