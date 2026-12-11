  var VERSION = "3.14.3";

  // Keep accented words, contractions, and identifiers intact while preserving
  // UTF-16 offsets for textarea selections.
  var WORD_RE = /[\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*/gu;
  var TOKEN_RE = /([\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*)|( {2,})/gu;
  var TERMINAL_PUNCT_RE = /[.!?\u2026:;"'\u2019\u201d)\]]$/;
  var SENTENCE_ENDS = ".!?\u2026";
  var TRAILING_CLOSERS = "\"'\u2019\u201d)]";

  // Named rule profiles, presented in UIs as the formality ladder:
  // casual < standard ("normal") < strict ("formal"). "casual" is the
  // no-nagging mode for contexts where lowercase proper nouns ("japanese"),
  // lowercase i, and unpunctuated prose are the author's intent; "strict"
  // demands full sentences, capitalized sentence starts, and end punctuation.
  var PROFILES = {
    standard: {
      misspelled: true, unknown: true, doublespace: true,
      sentenceCapitalization: false, terminalPunctuation: false,
      echo: true, obscureRepeat: true, culture: true, caps: true, origin: false,
    },
    strict: {
      misspelled: true, unknown: true, doublespace: true,
      sentenceCapitalization: true, terminalPunctuation: true,
      echo: true, obscureRepeat: true, culture: true, caps: true, origin: false,
    },
    casual: {
      misspelled: true, unknown: false, doublespace: true,
      sentenceCapitalization: false, terminalPunctuation: false,
      echo: false, obscureRepeat: false, culture: false, caps: true, origin: false,
    },
  };

  // Each checker is an independent optionset: on/off, order, and its own
  // params. Formality profiles are presets over these flags. Two spell
  // checkers can be loaded (the original Hunspell file and the 2026 ESDB
  // file); a word is a misspelling only if every enabled spell checker
  // rejects it. spell2026 is omitted at runtime when that dictionary was
  // not loaded.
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
    { id: "origin", kind: "flag", rule: "origin",
      label: "word origins overlay",
      profiles: { standard: false, strict: false, casual: false },
      defaultOrder: 10, optional: true },
  ];

  // Formality ladder shown by the panel chooser; maps display names to
  // profiles. "normal" is the historical standard behavior.
  var FORMALITY_LEVELS = [
    { id: "casual", label: "casual" },
    { id: "standard", label: "normal" },
    { id: "strict", label: "formal" },
  ];

  // ---------- culture rule: nation/group/language names ----------
  var CULTURE_ALLCAPS = {
    usa: "USA", uk: "UK", uae: "UAE", ussr: "USSR", eu: "EU", nato: "NATO",
    nyc: "NYC", la: "LA", sf: "SF", ddr: "DDR",
  };
  var CULTURE_WORDS = new Set(("american america americans english england britain british french france german germany germans spanish spain italian italy italians portuguese portugal dutch netherlands belgian belgium swiss switzerland austrian austria greek greece greeks russian russia russians ukrainian ukraine poland czech slovak slovakia hungarian hungary romanian romania bulgarian bulgaria serbian serbia croatian croatia danish denmark swedish sweden swedes norwegian norway finnish finland icelandic iceland irish ireland scottish scotland welsh wales japanese japan chinese korean korea koreans vietnamese vietnam thai thailand indian india indians pakistani pakistan bangladeshi bangladesh nepali nepal indonesian indonesia malaysian malaysia filipino filipinos philippines singaporean singapore mongolian mongolia taiwanese taiwan tibetan tibet african africa africans egyptian egypt moroccan morocco algerian algeria tunisian tunisia libyan libya nigerian nigeria kenyan kenya ethiopian ethiopia ghanaian ghana somali somalia sudanese sudan ugandan uganda tanzanian tanzania zimbabwean zimbabwe rwandan rwanda senegalese senegal cameroonian cameroon congolese congo mexican mexico mexicans canadian canada canadians brazilian brazil brazilians argentine argentina chilean peruvian peru colombian colombia venezuelan venezuela bolivian bolivia ecuadorian ecuador uruguayan uruguay paraguayan paraguay cuban cubans haitian haiti jamaican jamaica australian australia australians iranian iran iranians iraqi iraq israeli israel israelis palestinian palestine palestinians syrian syria lebanese lebanon saudi arabia arabian arabic turkish armenian armenia azerbaijani azerbaijan georgian kazakh kazakhstan uzbek uzbekistan afghan afghanistan afghans european europe europeans asian asia asians latino latina latinos hispanic hispanics arab arabs jewish jew jews christian christians muslim muslims islamic islam buddhist buddhists hindu hindus catholic catholics protestant protestants mormon mormons sikh sikhs london paris tokyo moscow beijing berlin madrid rome vienna amsterdam dublin edinburgh stockholm oslo copenhagen helsinki warsaw prague budapest athens istanbul cairo delhi mumbai seoul bangkok hanoi manila jakarta sydney melbourne toronto vancouver chicago boston seattle texas california florida hawaii alaska").split(" "));

  function cultureExpected(lower) {
    if (CULTURE_ALLCAPS[lower]) return CULTURE_ALLCAPS[lower];
    if (CULTURE_WORDS.has(lower)) return lower.charAt(0).toUpperCase() + lower.slice(1);
    return null;
  }

  // Function words and contractions exempt from single-word repetition.
  var STOPWORDS = new Set(("a about above after again against all also although always am an and any are around as at be because been before being below between both but by came can cannot come could day did do does doing down during each even every few first for from get give go good got had has have having he her here hers herself him himself his how however i if in into is it its itself just know like little long made make many may me might more most much must my myself never new no nor not now of off on once one only onto or other our ours ourselves out over own said same see she should since so some still such take than that the their theirs them themselves then there these they this those through time to too two under until up upon us used very was way we well went were what when where which while who whom why will with without would year you your yours yourself yourselves"
    + " ain't aren't can't couldn't didn't doesn't don't hadn't hasn't haven't he'd he'll i'd i'll i'm i've isn't it'll mightn't mustn't needn't shan't she'd she'll shouldn't that'll there'd there'll they'd they'll they're they've wasn't we'd we'll we're we've weren't won't wouldn't you'd you'll you're you've could've might've must've should've would've y'all o'clock").split(" "));

  // Ranked contraction frequencies supplement en-30k.txt (which omits apostrophe tokens).
  var CONTRACTION_FREQ_RANK = {
    "i'm": 40, "don't": 45, "it's": 50, "that's": 70, "can't": 85,
    "i've": 95, "you're": 100, "didn't": 110, "won't": 130, "i'll": 135,
    "isn't": 140, "doesn't": 145, "i'd": 150, "there's": 155, "we're": 165,
    "they're": 170, "he's": 175, "what's": 180, "she's": 185, "wasn't": 195,
    "couldn't": 200, "wouldn't": 205, "let's": 210, "haven't": 220, "aren't": 230,
    "shouldn't": 240, "we've": 250, "you've": 255, "you'll": 260, "we'll": 265,
    "they've": 270, "who's": 275, "hasn't": 280, "hadn't": 290, "weren't": 300,
    "here's": 310, "where's": 320, "you'd": 330, "they'll": 340, "they'd": 350,
    "he'll": 360, "she'll": 370, "he'd": 380, "she'd": 390, "we'd": 400,
    "it'll": 420, "that'll": 450, "ain't": 500, "y'all": 550, "could've": 550,
    "would've": 550, "should've": 550, "might've": 650, "must've": 650,
    "o'clock": 700, "ma'am": 800,
  };

  // Classic finger-slips whose right answer typo-js ranks poorly or misses.
  var COMMON_TYPOS = {
    teh: "the", hte: "the", taht: "that", thsi: "this", tihs: "this",
    adn: "and", jsut: "just", waht: "what", wiht: "with", thier: "their",
    woudl: "would", coudl: "could", beleive: "believe", untill: "until",
    wierd: "weird", becuase: "because", tommorow: "tomorrow", tommorrow: "tomorrow",
    im: "I'm", ive: "I've", thats: "that's", youre: "you're", theyre: "they're",
    theres: "there's", whats: "what's", whos: "who's", heres: "here's",
    hes: "he's", shes: "she's", dont: "don't", doesnt: "doesn't", isnt: "isn't",
    didnt: "didn't", wasnt: "wasn't", couldnt: "couldn't", wouldnt: "wouldn't",
    shouldnt: "shouldn't", havent: "haven't", hasnt: "hasn't", hadnt: "hadn't",
    arent: "aren't", werent: "weren't", weve: "we've", youve: "you've",
    theyve: "they've", youll: "you'll", theyll: "they'll", youd: "you'd",
    theyd: "they'd", itll: "it'll", thatll: "that'll", couldve: "could've",
    wouldve: "would've", shouldve: "should've", mightve: "might've", mustve: "must've",
    aint: "ain't", yall: "y'all", whod: "who'd", wholl: "who'll", thatd: "that'd",
    therell: "there'll", whove: "who've", mustnt: "mustn't", neednt: "needn't",
    mightnt: "mightn't", oclock: "o'clock", maam: "ma'am",
    recieve: "receive", recieved: "received", recieving: "receiving",
    speling: "spelling", writting: "writing", canot: "cannot",
    definately: "definitely", goverment: "government", mispelled: "misspelled",
    somthing: "something", pleae: "please", yuor: "your", hteir: "their",
    seperate: "separate", occured: "occurred", accomodate: "accommodate",
    alot: "a lot",
  };

  // Hunspell suggestion cost grows explosively with word length; 24 chars
  // covers real English words without stalling on pasted tokens.
  var MAX_SUGGEST_LENGTH = 24;

  // ---------- caps style catalog ----------
  var CAPS_STYLES = [
    { id: "traditional", label: "traditional", startCase: "upper", sentenceGap: " " },
    { id: "traditional2", label: "traditional (2 sp)", startCase: "upper", sentenceGap: "  " },
    { id: "lcstyle", label: "lcstyle", startCase: "lower", sentenceGap: null },
  ];

  // ---------- word-origin families ----------
  var ORIGIN_META = {
    oe: { code: "oe", label: "Old English", group: "oe", germanic: true },
    on: { code: "on", label: "Old Norse", group: "on", germanic: true },
    gm: { code: "gm", label: "Dutch / German", group: "gm", germanic: true },
    fr: { code: "fr", label: "French", group: "fr", germanic: false },
    la: { code: "la", label: "Latin", group: "la", germanic: false },
    gr: { code: "gr", label: "Greek", group: "gr", germanic: false },
    it: { code: "it", label: "Italian", group: "ot", germanic: false },
    es: { code: "es", label: "Spanish", group: "ot", germanic: false },
    ar: { code: "ar", label: "Arabic", group: "ot", germanic: false },
    ja: { code: "ja", label: "Japanese", group: "ot", germanic: false },
    ce: { code: "ce", label: "Celtic", group: "ot", germanic: false },
    sa: { code: "sa", label: "Sanskrit / Indian", group: "ot", germanic: false },
    ot: { code: "ot", label: "Other", group: "ot", germanic: false },
  };

  var ORIGIN_GROUPS = [
    { id: "oe", label: "Old English", germanic: true },
    { id: "on", label: "Old Norse", germanic: true },
    { id: "gm", label: "Germanic", germanic: true },
    { id: "fr", label: "French", germanic: false },
    { id: "la", label: "Latin", germanic: false },
    { id: "gr", label: "Greek", germanic: false },
    { id: "ot", label: "Other", germanic: false },
  ];

  var NON_TERMINAL_ABBREVIATIONS = new Set("mr mrs ms dr st vs etc e.g i.e cf jr sr prof approx".split(" "));
  var CAPS_LINE_PREFIX_RE = /^ *(?:(?:[-*+>]|\d+[.)]) +)*/;
  var CAPS_GAP_RE = /([.!?]+)(["'\u2019\u201d)\]]*)( +)/g;
  var CAPS_WORD_RE = /^[\p{L}\p{M}\p{N}_]+(?:['\u2019][\p{L}\p{M}\p{N}_]+)*/u;
  var CAPS_OPENERS = "\"'\u201c\u2018([";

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
