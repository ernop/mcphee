use crate::personal_model::PersonalTypingModel;
use mcphee_core::bigrams::{BigramTable, FreqTable};
use mcphee_core::hunspell::{HunspellDict, MAX_INDEX_LEN};
use mcphee_core::spec::McPheeSpec;
use mcphee_core::text::osa_distance_max2_bytes;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

pub const EXTENDED_HUNSPELL_RANK: i32 = 32_000;
pub const SUBJECTS: [&str; 5] = ["i", "he", "she", "we", "they"];
pub const WEB_LIST_LETTERS: usize = 4;
pub const APOSTROPHE: usize = 26;

const PLACE_BITS: u32 = 18;
const CAPACITY: usize = 1 << PLACE_BITS;
const MASK: usize = CAPACITY - 1;
const MAX_WORD_ID: usize = 32_768;
pub const TOP_NEXT_K: usize = 4;
const HASH_MULT: u32 = 0x9E37_79B9;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractionLongForm {
    pub first: String,
    pub second: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractionSpec {
    pub display: String,
    pub letters: String,
    pub rank: i32,
    pub lower: String,
    pub long_form: Option<ContractionLongForm>,
    pub begins_clause: bool,
    pub helping_verbs: Vec<String>,
}

impl ContractionSpec {
    pub fn new(display: String, letters: String, rank: i32) -> Self {
        let lower = display.to_ascii_lowercase();
        let long_form = match lower.as_str() {
            "can't" => Some(ContractionLongForm {
                first: "can".to_string(),
                second: vec!["not".to_string()],
            }),
            "won't" => Some(ContractionLongForm {
                first: "will".to_string(),
                second: vec!["not".to_string()],
            }),
            "let's" => Some(ContractionLongForm {
                first: "let".to_string(),
                second: vec!["us".to_string()],
            }),
            "y'all" => Some(ContractionLongForm {
                first: "you".to_string(),
                second: vec!["all".to_string()],
            }),
            "ain't" => None,
            _ => {
                const ENDINGS: [(&str, &[&str]); 7] = [
                    ("n't", &["not"]),
                    ("'m", &["am"]),
                    ("'re", &["are"]),
                    ("'ve", &["have"]),
                    ("'ll", &["will"]),
                    ("'d", &["would", "had"]),
                    ("'s", &["is", "has"]),
                ];
                ENDINGS.iter().find_map(|(suf, secs)| {
                    lower.strip_suffix(suf).map(|first| ContractionLongForm {
                        first: first.to_string(),
                        second: secs.iter().map(|s| (*s).to_string()).collect(),
                    })
                })
            }
        };
        let begins_clause = long_form
            .as_ref()
            .map_or(false, |lf| lf.second.len() != 1 || lf.second[0] != "not");
        const HELPING_VERBS: [&str; 8] = ["am", "are", "have", "will", "would", "had", "is", "has"];
        let helping_verbs = match &long_form {
            Some(lf) => {
                if begins_clause {
                    lf.second
                        .iter()
                        .filter(|v| HELPING_VERBS.contains(&v.as_str()))
                        .cloned()
                        .collect()
                } else {
                    vec![lf.first.clone()]
                }
            }
            None => Vec::new(),
        };
        Self {
            display,
            letters,
            rank,
            lower,
            long_form,
            begins_clause,
            helping_verbs,
        }
    }
}

pub struct ContractionsTable {
    pub list: Vec<ContractionSpec>,
    pub by_letters: HashMap<String, usize>,
}

pub fn default_contractions() -> &'static ContractionsTable {
    static TABLE: OnceLock<ContractionsTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let spec = McPheeSpec::default_spec();
        let list: Vec<ContractionSpec> = spec
            .contractions
            .iter()
            .map(|c| ContractionSpec::new(c.display.clone(), c.letters.clone(), c.rank as i32))
            .collect();
        let mut by_letters = HashMap::with_capacity(list.len() * 2);
        for (i, c) in list.iter().enumerate() {
            by_letters.insert(c.letters.clone(), i);
        }
        ContractionsTable { list, by_letters }
    })
}

pub fn skip_stripped_set() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        McPheeSpec::default_spec()
            .common_typos
            .iter()
            .filter(|(_, v)| v.contains('\''))
            .map(|(k, _)| k.clone())
            .collect()
    })
}

pub fn web_typo_tokens() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        let spec = McPheeSpec::default_spec();
        let mut s = HashSet::with_capacity(
            spec.common_typos.len() + spec.vocab_extra_typos.len() + spec.vocab_excluded.len(),
        );
        for k in spec.common_typos.keys() {
            s.insert(k.clone());
        }
        for k in &spec.vocab_extra_typos {
            s.insert(k.clone());
        }
        for k in &spec.vocab_excluded {
            s.insert(k.clone());
        }
        s
    })
}

pub fn letter_word_rank(word: &str) -> Option<i32> {
    match word {
        "a" => Some(4),
        "i" => Some(10),
        _ => None,
    }
}

pub fn is_filtered_lexicon_word(word: &str) -> bool {
    if word.len() < 2 {
        return false;
    }
    let spec = McPheeSpec::default_spec();
    if word.len() == 2
        && !spec.vocab_short_words.contains(word)
        && !spec.vocab_short_acronyms.contains_key(word)
    {
        return false;
    }
    if web_typo_tokens().contains(word) || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    true
}

pub fn parse_word_list(text: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(30_000);
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        out.push(trimmed.to_ascii_lowercase());
    }
    out
}

pub fn parse_common_names(text: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(2_000);
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        out.push(trimmed.to_string());
    }
    out
}

/// Strips non-ASCII-letter characters from a common name display string (e.g. `"O'Brien"` -> `"obrien"`).
pub fn name_letters_key(display: &str) -> String {
    let mut out = String::with_capacity(display.len());
    for b in display.bytes() {
        if b.is_ascii_lowercase() {
            out.push(b as char);
        } else if b.is_ascii_uppercase() {
            out.push((b + 32) as char);
        }
    }
    out
}

/// Matching key for user lists (saved, ignored, contacts) shared by tap and swipe.
pub fn user_list_key(raw: &str) -> String {
    raw.trim().replace('\u{2019}', "'").to_ascii_lowercase()
}

/// Matches `^c?(?:xc|xl|l?x{0,3})(?:ix|iv|v?i{0,3})$`.
fn is_roman_numeral(w: &str) -> bool {
    let b = w.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    if i < n && b[i] == b'c' {
        i += 1;
    }
    if i + 1 < n && b[i] == b'x' && (b[i + 1] == b'c' || b[i + 1] == b'l') {
        i += 2;
    } else {
        if i < n && b[i] == b'l' {
            i += 1;
        }
        let mut xs = 0;
        while i < n && b[i] == b'x' && xs < 3 {
            i += 1;
            xs += 1;
        }
    }
    if i + 1 < n && b[i] == b'i' && (b[i + 1] == b'x' || b[i + 1] == b'v') {
        i += 2;
    } else {
        if i < n && b[i] == b'v' {
            i += 1;
        }
        let mut is = 0;
        while i < n && b[i] == b'i' && is < 3 {
            i += 1;
            is += 1;
        }
    }
    i == n
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexiconWordTier {
    Standard,
    ProperNoun,
    NoSuggest,
    Rejected,
}

#[derive(Clone)]
pub enum LexiconFilter {
    Unfiltered,
    Hunspell {
        dict: Arc<HunspellDict>,
        spec: &'static McPheeSpec,
    },
}

impl LexiconFilter {
    pub fn from_hunspell(dict: Arc<HunspellDict>) -> Self {
        Self::Hunspell {
            dict,
            spec: McPheeSpec::default_spec(),
        }
    }

    pub fn is_unfiltered(&self) -> bool {
        matches!(self, Self::Unfiltered)
    }

    pub fn classify(&self, word_lower: &str) -> LexiconWordTier {
        match self {
            Self::Unfiltered => LexiconWordTier::Standard,
            Self::Hunspell { dict, spec } => {
                if web_typo_tokens().contains(word_lower) {
                    return LexiconWordTier::Rejected;
                }
                if dict.is_no_suggest_lower(word_lower) {
                    return LexiconWordTier::NoSuggest;
                }
                if spec.vocab_short_acronyms.contains_key(word_lower) {
                    return LexiconWordTier::ProperNoun;
                }
                if dict.is_suggestable(word_lower) || spec.vocab_lower.contains(word_lower) {
                    return LexiconWordTier::Standard;
                }
                if self.proper_display(word_lower).is_some() {
                    return LexiconWordTier::ProperNoun;
                }
                LexiconWordTier::Rejected
            }
        }
    }

    pub fn is_dictionary_word(&self, lower: &str) -> bool {
        match self {
            Self::Unfiltered => false,
            Self::Hunspell { dict, .. } => {
                dict.is_suggestable(lower) || dict.has_capitalized_form(lower)
            }
        }
    }

    pub fn is_no_suggest(&self, lower: &str) -> bool {
        match self {
            Self::Unfiltered => false,
            Self::Hunspell { dict, .. } => dict.is_no_suggest_lower(lower),
        }
    }

    pub fn proper_display<'a>(&'a self, lower: &str) -> Option<&'a str> {
        match self {
            Self::Unfiltered => None,
            Self::Hunspell { dict, spec } => {
                if let Some(d) = spec.vocab_cased.get(lower) {
                    return Some(d.as_str());
                }
                dict.capitalized_display(lower)
            }
        }
    }

    pub fn for_each_extension<F>(&self, max_len: usize, include_long_lower: bool, mut emit: F)
    where
        F: FnMut(&str, &str),
    {
        let Self::Hunspell { dict, spec } = self else {
            return;
        };
        let upper_lower = if include_long_lower {
            max_len.min(MAX_INDEX_LEN)
        } else {
            4
        };
        dict.for_each_suggestable_word(4, upper_lower, |w| {
            if w.len() == 4 && (spec.vocab_editorial.contains(w) || is_roman_numeral(w)) {
                return;
            }
            if w.bytes().all(|b| b.is_ascii_lowercase()) {
                emit(w, w);
            }
        });
        dict.for_each_capitalized_only_word(|key, display| {
            if key.len() >= 3
                && key.len() <= max_len
                && key.bytes().all(|b| b.is_ascii_lowercase())
            {
                emit(key, display);
            }
        });
    }
}

#[derive(Debug, Clone)]
pub struct IndexedWord {
    pub lower: String,
    pub display: String,
    pub rank: i32,
    pub word_id: i32,
    pub tier: LexiconWordTier,
    pub person: bool,
    pub also_name: bool,
    pub exact_only: bool,
    pub ambiguous: bool,
}

pub fn for_each_indexed_word<F>(
    filter: &LexiconFilter,
    listed_words: &ListedWords,
    common_names: &[String],
    max_len: usize,
    include_long_lower: bool,
    mut emit: F,
) where
    F: FnMut(IndexedWord),
{
    let spec = McPheeSpec::default_spec();
    let web_typos = web_typo_tokens();
    let mut names_order: Vec<(String, String)> = Vec::with_capacity(common_names.len());
    let mut names_map: HashMap<String, String> = HashMap::with_capacity(common_names.len());
    for name in common_names {
        let key = name_letters_key(name);
        if !names_map.contains_key(&key) {
            names_map.insert(key.clone(), name.clone());
            names_order.push((key, name.clone()));
        }
    }

    let mut seen: HashSet<String> = HashSet::with_capacity(listed_words.list.len() + 20_000);

    // 1. Ranked vocabulary entries from rules.json (sorted by rank then word for determinism).
    let mut ranked: Vec<(&str, i32)> = spec
        .vocab_ranked
        .iter()
        .map(|(w, &r)| (w.as_str(), r as i32))
        .collect();
    ranked.sort_unstable_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));
    for (w, rank) in ranked {
        if filter.classify(w) != LexiconWordTier::NoSuggest && seen.insert(w.to_string()) {
            emit(IndexedWord {
                lower: w.to_string(),
                display: w.to_string(),
                rank,
                word_id: listed_words.id_of(w),
                tier: LexiconWordTier::Standard,
                person: false,
                also_name: false,
                exact_only: false,
                ambiguous: false,
            });
        }
    }

    let mut add = |w: &str, rank: i32, id: i32, exact_only: bool, ambiguous: bool| {
        if !is_filtered_lexicon_word(w) {
            return;
        }
        let tier = filter.classify(w);
        if tier == LexiconWordTier::Rejected || !seen.insert(w.to_string()) {
            return;
        }
        let proper = tier == LexiconWordTier::ProperNoun;
        let name = if proper { names_map.get(w) } else { None };
        let display = if let Some(n) = name {
            n.clone()
        } else if proper {
            filter
                .proper_display(w)
                .map(str::to_string)
                .unwrap_or_else(|| w.to_string())
        } else {
            w.to_string()
        };
        emit(IndexedWord {
            lower: w.to_string(),
            display,
            rank,
            word_id: id,
            tier,
            person: name.is_some(),
            also_name: names_map.contains_key(w),
            exact_only,
            ambiguous,
        });
    };

    // 2. Frequency-listed words.
    for (i, w) in listed_words.list.iter().enumerate() {
        let short_acronym = w.len() == 2 && spec.vocab_short_acronyms.contains_key(w.as_str());
        let initialism = short_acronym
            || (w.len() >= 3
                && !w.bytes().any(|b| matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'y'))
                && filter.classify(w) == LexiconWordTier::ProperNoun);
        let supplement_only =
            spec.vocab_display_by_lower.contains_key(w.as_str()) && !filter.is_dictionary_word(w);
        add(
            w,
            if initialism {
                EXTENDED_HUNSPELL_RANK
            } else {
                (i + 1) as i32
            },
            i as i32,
            supplement_only || initialism,
            short_acronym,
        );
    }

    // 3. Supplement display entries not already emitted.
    let mut disp_keys: Vec<&str> = spec
        .vocab_display_by_lower
        .keys()
        .map(String::as_str)
        .collect();
    disp_keys.sort_unstable();
    for w in disp_keys {
        let short_acronym = spec.vocab_short_acronyms.contains_key(w);
        add(
            w,
            EXTENDED_HUNSPELL_RANK,
            listed_words.id_of(w),
            true,
            short_acronym,
        );
    }

    // 4. Common person names.
    for (index, (key, display)) in names_order.iter().enumerate() {
        if key.len() < 2
            || key.len() > max_len
            || seen.contains(key.as_str())
            || web_typos.contains(key.as_str())
        {
            continue;
        }
        let tier = filter.classify(key);
        if tier == LexiconWordTier::NoSuggest
            || (tier == LexiconWordTier::Standard && !filter.is_unfiltered())
        {
            continue;
        }
        seen.insert(key.clone());
        emit(IndexedWord {
            lower: key.clone(),
            display: display.clone(),
            rank: 35_000 + index as i32,
            word_id: listed_words.id_of(key),
            tier: LexiconWordTier::ProperNoun,
            person: true,
            also_name: false,
            exact_only: false,
            ambiguous: false,
        });
    }

    // 5. Hunspell extensions (suggestable 4..=maxLen + capitalized-only 3..=maxLen).
    let mut frequent_by_len: [Vec<&str>; 5] = Default::default();
    for w in spec.stopwords.iter().chain(skip_stripped_set().iter()) {
        if w.len() <= 4 {
            frequent_by_len[w.len()].push(w.as_str());
        }
    }
    filter.for_each_extension(max_len, include_long_lower, |key, display| {
        if seen.contains(key) || web_typos.contains(key) {
            return;
        }
        // `for_each_suggestable_word` and `for_each_capitalized_only_word` are unique and
        // mutually disjoint, and every non-rejected `listed_words` word was already added in
        // step 2 above, so neither `seen.insert` nor `listed_words.id_of` is needed here.
        let proper = key != display;
        let ambiguous = key.len() <= 4
            && !display.bytes().all(|b| b.is_ascii_uppercase())
            && frequent_by_len[key.len()]
                .iter()
                .any(|common| osa_distance_max2_bytes(key.as_bytes(), common.as_bytes()) == 1);
        emit(IndexedWord {
            lower: key.to_string(),
            display: display.to_string(),
            rank: EXTENDED_HUNSPELL_RANK,
            word_id: -1,
            tier: if proper {
                LexiconWordTier::ProperNoun
            } else {
                LexiconWordTier::Standard
            },
            person: false,
            also_name: false,
            exact_only: proper || key.len() == 4,
            ambiguous,
        });
    });
}

/// Open-addressed hash table over `en-bigrams.txt` + synthesized contraction pairs.
#[derive(Clone)]
pub struct SwipeBigramTable {
    keys: Vec<i32>,
    half_bits: Vec<u8>,
    top_next_ids: Vec<i32>,
    pub size: usize,
}

fn shares_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|i| 2.0f32.powf(-0.5 * i as f32)))
}

#[inline]
fn hash_bigram_key(key: i32) -> usize {
    ((key as u32).wrapping_mul(HASH_MULT) >> (32 - PLACE_BITS)) as usize
}

struct BigramBuilder {
    keys: Vec<i32>,
    costs: Vec<u8>,
    top_next_ids: Vec<i32>,
    top_next_costs: Vec<i32>,
    size: usize,
}

impl BigramBuilder {
    fn new() -> Self {
        Self {
            keys: vec![-1; CAPACITY],
            costs: vec![0; CAPACITY],
            top_next_ids: vec![-1; MAX_WORD_ID * TOP_NEXT_K],
            top_next_costs: vec![i32::MAX; MAX_WORD_ID * TOP_NEXT_K],
            size: 0,
        }
    }

    fn from_table(table: &SwipeBigramTable) -> Self {
        let mut top_next_costs = vec![i32::MAX; MAX_WORD_ID * TOP_NEXT_K];
        for i in 0..table.top_next_ids.len() {
            let next_id = table.top_next_ids[i];
            if next_id >= 0 {
                top_next_costs[i] = table.lookup_half_bits((i / TOP_NEXT_K) as i32, next_id);
            }
        }
        Self {
            keys: table.keys.clone(),
            costs: table.half_bits.clone(),
            top_next_ids: table.top_next_ids.clone(),
            top_next_costs,
            size: table.size,
        }
    }

    fn add(&mut self, prev_id: i32, next_id: i32, half_bits: i32) {
        let cost = half_bits.max(1);
        if !(0..MAX_WORD_ID as i32).contains(&prev_id)
            || !(0..MAX_WORD_ID as i32).contains(&next_id)
            || cost > 0xFF
        {
            return;
        }
        let key = (prev_id << 15) | next_id;
        let mut slot = hash_bigram_key(key);
        while self.keys[slot] >= 0 && self.keys[slot] != key {
            slot = (slot + 1) & MASK;
        }
        if self.keys[slot] < 0 {
            if self.size + 1 >= CAPACITY {
                return;
            }
            self.size += 1;
        } else if (self.costs[slot] as i32) <= cost {
            return;
        }
        self.keys[slot] = key;
        self.costs[slot] = cost as u8;
        self.put_among_top(prev_id as usize * TOP_NEXT_K, next_id, cost);
    }

    fn put_among_top(&mut self, first: usize, next_id: i32, cost: i32) {
        let last = first + TOP_NEXT_K - 1;
        let mut at = first;
        while at < last && self.top_next_ids[at] != next_id {
            at += 1;
        }
        if self.top_next_ids[at] != next_id && self.top_next_costs[at] <= cost {
            return;
        }
        while at > first && self.top_next_costs[at - 1] > cost {
            self.top_next_ids[at] = self.top_next_ids[at - 1];
            self.top_next_costs[at] = self.top_next_costs[at - 1];
            at -= 1;
        }
        self.top_next_ids[at] = next_id;
        self.top_next_costs[at] = cost;
    }

    fn build(self) -> SwipeBigramTable {
        SwipeBigramTable {
            keys: self.keys,
            half_bits: self.costs,
            top_next_ids: self.top_next_ids,
            size: self.size,
        }
    }
}

impl SwipeBigramTable {
    pub fn empty() -> Self {
        BigramBuilder::new().build()
    }

    pub fn from_core_table(core_table: &BigramTable) -> Self {
        let mut b = BigramBuilder::new();
        for (id1, id2, q) in core_table.iter() {
            if (id1 as usize) < MAX_WORD_ID && (id2 as usize) < MAX_WORD_ID && (1..=31).contains(&q)
            {
                b.add(id1 as i32, id2 as i32, q as i32);
            }
        }
        b.build()
    }

    pub fn parse(text: &str) -> Self {
        let core = BigramTable::parse(text);
        Self::from_core_table(&core)
    }

    #[inline]
    pub fn share_of(half_bits: i32) -> f32 {
        if half_bits > 0 && half_bits < 256 {
            shares_lut()[half_bits as usize]
        } else {
            0.0
        }
    }

    #[inline]
    pub fn half_bits_of(share: f64) -> i32 {
        ((-2.0 * share.log2()) + 0.5).floor() as i32
    }

    #[inline]
    pub fn lookup_half_bits(&self, prev_id: i32, next_id: i32) -> i32 {
        if !(0..MAX_WORD_ID as i32).contains(&prev_id)
            || !(0..MAX_WORD_ID as i32).contains(&next_id)
        {
            return -1;
        }
        let target = (prev_id << 15) | next_id;
        let mut idx = hash_bigram_key(target);
        loop {
            let k = self.keys[idx];
            if k == target {
                return self.half_bits[idx] as i32;
            }
            if k < 0 {
                return -1;
            }
            idx = (idx + 1) & MASK;
        }
    }

    pub fn for_each_pair<F>(&self, mut action: F)
    where
        F: FnMut(i32, i32, i32),
    {
        for (i, &k) in self.keys.iter().enumerate() {
            if k >= 0 {
                action(
                    (k as u32 >> 15) as i32,
                    k & (MAX_WORD_ID as i32 - 1),
                    self.half_bits[i] as i32,
                );
            }
        }
    }

    pub fn with_pairs<F>(&self, add_all: F) -> Self
    where
        F: FnOnce(&mut dyn FnMut(i32, i32, i32)),
    {
        let mut builder = BigramBuilder::from_table(self);
        let mut cb = |p: i32, n: i32, hb: i32| builder.add(p, n, hb);
        add_all(&mut cb);
        builder.build()
    }

    pub fn top_next_word_ids(&self, prev_id: i32, max_count: usize) -> Vec<i32> {
        if !(0..MAX_WORD_ID as i32).contains(&prev_id) || max_count == 0 {
            return Vec::new();
        }
        let base = prev_id as usize * TOP_NEXT_K;
        let limit = max_count.min(TOP_NEXT_K);
        let mut out = Vec::with_capacity(limit);
        for i in 0..limit {
            let id = self.top_next_ids[base + i];
            if id >= 0 {
                out.push(id);
            } else {
                break;
            }
        }
        out
    }
}

/// Zipf share at 0-based `place`.
#[inline]
pub fn share_at(place: usize) -> f64 {
    1.0 / (place as f64 + 2.7)
}

#[derive(Debug, Clone)]
pub struct SubjectsAfter {
    pub shares: [f64; 5],
    pub words: f64,
}

#[derive(Clone)]
pub struct ListedWords {
    pub list: Vec<String>,
    added: Vec<String>,
    ids: HashMap<String, i32>,
    seconds: HashMap<i32, Vec<(i32, f64)>>,
    clause_goes_on: HashSet<i32>,
    rarest: Vec<i32>,
    counted: SwipeBigramTable,
    pub pairs: SwipeBigramTable,
    pub subjects: [f64; 5],
    subject_ids: [i32; 5],
}

impl ListedWords {
    pub fn from_freq_and_bigrams(freq: &FreqTable, core_bigrams: &BigramTable) -> Self {
        Self::new(freq.words.clone(), SwipeBigramTable::from_core_table(core_bigrams))
    }

    pub fn new(list: Vec<String>, counted: SwipeBigramTable) -> Self {
        let contractions = &default_contractions().list;
        let mut added = Vec::new();
        let mut ids: HashMap<String, i32> =
            HashMap::with_capacity((list.len() + contractions.len()) * 3 / 2);
        for (i, w) in list.iter().enumerate() {
            ids.insert(w.clone(), i as i32);
        }
        for c in contractions {
            if !ids.contains_key(&c.lower) {
                let next_id = (list.len() + added.len()) as i32;
                ids.insert(c.lower.clone(), next_id);
                added.push(c.lower.clone());
            }
        }
        let id_of_map = |w: &str| -> i32 { ids.get(w).copied().unwrap_or(-1) };

        let mut clause_goes_on = HashSet::new();
        for s in SUBJECTS {
            let id = id_of_map(s);
            if id >= 0 {
                clause_goes_on.insert(id);
            }
        }
        for c in contractions {
            if c.long_form.is_some() {
                for hv in &c.helping_verbs {
                    let id = id_of_map(hv);
                    if id >= 0 {
                        clause_goes_on.insert(id);
                    }
                }
                let id = id_of_map(&c.lower);
                if id >= 0 {
                    clause_goes_on.insert(id);
                }
            }
        }
        let mut clause_beginnings = HashSet::new();
        for c in contractions {
            if c.begins_clause {
                let id = id_of_map(&c.lower);
                if id >= 0 {
                    clause_beginnings.insert(id);
                }
            }
        }

        let mut seconds: HashMap<i32, Vec<(i32, f64)>> = HashMap::new();
        for c in contractions {
            let Some(ref lf) = c.long_form else {
                continue;
            };
            let first_id = id_of_map(&lf.first);
            let mut raw_shares: Vec<(i32, f64)> = Vec::new();
            let mut all = 0.0f64;
            for sec in &lf.second {
                let sid = id_of_map(sec);
                if sid >= 0 {
                    let sh = SwipeBigramTable::share_of(counted.lookup_half_bits(first_id, sid)) as f64;
                    all += sh;
                    if sh > 0.0 {
                        raw_shares.push((sid, sh));
                    }
                }
            }
            let normalized: Vec<(i32, f64)> = if all > 0.0 {
                raw_shares.into_iter().map(|(sid, sh)| (sid, sh / all)).collect()
            } else {
                Vec::new()
            };
            seconds.insert(id_of_map(&c.lower), normalized);
        }

        let total_len = list.len() + added.len();
        let mut rarest = vec![0i32; total_len];
        counted.for_each_pair(|word, _, hb| {
            if (word as usize) < rarest.len() && hb > rarest[word as usize] {
                rarest[word as usize] = hb;
            }
        });

        let place_of = |id: usize| -> usize {
            (letter_word_rank(&list[id]).unwrap_or((id + 1) as i32) - 1) as usize
        };

        let all_zipf: f64 = (0..list.len()).map(share_at).sum();
        let subject_ids: [i32; 5] = std::array::from_fn(|i| id_of_map(SUBJECTS[i]));
        let subjects: [f64; 5] = std::array::from_fn(|i| {
            let id = subject_ids[i];
            if id < 0 || (id as usize) >= list.len() || all_zipf == 0.0 {
                0.0
            } else {
                share_at(place_of(id as usize)) / all_zipf
            }
        });

        // 1. Pairs ending with a contraction (from pairs ending with its first word).
        let mut in_front_parts: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
        for c in contractions {
            let Some(ref lf) = c.long_form else {
                continue;
            };
            let first = id_of_map(&lf.first);
            if first < 0 || (first as usize) >= list.len() {
                continue;
            }
            let part = share_at((c.rank - 1).max(0) as usize) / share_at(place_of(first as usize));
            let cid = id_of_map(&c.lower);
            in_front_parts
                .entry(first)
                .or_default()
                .push((cid, SwipeBigramTable::half_bits_of(part)));
        }
        let with_front = counted.with_pairs(|add| {
            counted.for_each_pair(|before, word, hb| {
                let goes_on = clause_goes_on.contains(&before);
                if let Some(parts) = in_front_parts.get(&word) {
                    for &(cid, chb) in parts {
                        if !goes_on || !clause_beginnings.contains(&cid) {
                            add(before, cid, hb + chb);
                        }
                    }
                }
            });
        });

        // 2. Pairs beginning with a contraction (from pairs beginning with its second word).
        let mut behind_parts: HashMap<i32, Vec<(i32, f64)>> = HashMap::new();
        for (&cid, words) in &seconds {
            for &(second, part) in words {
                behind_parts.entry(second).or_default().push((cid, part));
            }
        }
        let mut following: HashMap<i32, HashMap<i32, f64>> = HashMap::new();
        with_front.for_each_pair(|first, word, hb| {
            if !clause_beginnings.contains(&word) {
                if let Some(parts) = behind_parts.get(&first) {
                    let sh = SwipeBigramTable::share_of(hb) as f64;
                    for &(cid, part) in parts {
                        *following
                            .entry(cid)
                            .or_default()
                            .entry(word)
                            .or_insert(0.0) += part * sh;
                    }
                }
            }
        });
        let pairs = with_front.with_pairs(|add| {
            for (&cid, words) in &following {
                for (&word, &share) in words {
                    if share > 0.0 {
                        add(cid, word, SwipeBigramTable::half_bits_of(share));
                    }
                }
            }
        });

        Self {
            list,
            added,
            ids,
            seconds,
            clause_goes_on,
            rarest,
            counted,
            pairs,
            subjects,
            subject_ids,
        }
    }

    #[inline]
    pub fn clause_goes_on_after(&self, id: i32) -> bool {
        self.clause_goes_on.contains(&id)
    }

    #[inline]
    pub fn id_of(&self, word: &str) -> i32 {
        self.ids.get(word).copied().unwrap_or(-1)
    }

    #[inline]
    pub fn word_of(&self, id: i32) -> &str {
        let idx = id as usize;
        if idx < self.list.len() {
            &self.list[idx]
        } else {
            &self.added[idx - self.list.len()]
        }
    }

    pub fn subjects_after(&self, id: i32) -> SubjectsAfter {
        if let Some(parts) = self.seconds.get(&id) {
            if !parts.is_empty() {
                let each: Vec<(f64, SubjectsAfter)> = parts
                    .iter()
                    .map(|&(second, part)| (part, self.subjects_after(second)))
                    .collect();
                let shares: [f64; 5] = std::array::from_fn(|i| {
                    each.iter()
                        .map(|(part, after)| part * after.shares[i])
                        .sum()
                });
                let words: f64 = each.iter().map(|(part, after)| part * after.words).sum();
                return SubjectsAfter { shares, words };
            }
        }
        if id < 0 || (id as usize) >= self.rarest.len() || self.rarest[id as usize] == 0 {
            return SubjectsAfter {
                shares: self.subjects,
                words: 0.0,
            };
        }
        let least = SwipeBigramTable::share_of(self.rarest[id as usize]) as f64;
        let listed: [f64; 5] = std::array::from_fn(|i| {
            SwipeBigramTable::share_of(self.counted.lookup_half_bits(id, self.subject_ids[i]))
                as f64
        });
        let max_missing_subj = (0..5)
            .filter(|&i| listed[i] == 0.0)
            .map(|i| self.subjects[i])
            .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
        let part = match max_missing_subj {
            Some(m) if m > 0.0 => (least / m).min(1.0),
            Some(_) => 1.0,
            None => 1.0,
        };
        let shares: [f64; 5] = std::array::from_fn(|i| {
            if listed[i] > 0.0 {
                listed[i]
            } else {
                part * self.subjects[i]
            }
        });
        SubjectsAfter {
            shares,
            words: 1.0 / least,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OneLetterWords {
    pub words: HashMap<u8, String>,
    pub never: HashSet<u8>,
}

impl OneLetterWords {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut words = HashMap::new();
        let mut never = HashSet::new();
        for raw_line in text.lines() {
            if raw_line.trim().is_empty() || raw_line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = raw_line.split(' ').collect();
            if !(2..=3).contains(&parts.len()) {
                return Err(format!("ONE_LETTER_WORDS_LINE {raw_line}"));
            }
            let first = parts[0].as_bytes();
            if first.len() != 1 || !first[0].is_ascii_lowercase() {
                return Err(format!("ONE_LETTER_WORDS_LINE {raw_line}"));
            }
            if parts.len() == 3 && parts[2] != "never" {
                return Err(format!("ONE_LETTER_WORDS_LINE {raw_line}"));
            }
            words.insert(first[0], parts[1].to_string());
            if parts.len() == 3 {
                never.insert(first[0]);
            }
        }
        Ok(Self { words, never })
    }
}

#[inline]
pub fn has_inner_capital(word: &str) -> bool {
    word.chars().skip(1).any(char::is_uppercase)
}

pub fn inner_capitals(word: &str) -> Vec<bool> {
    word.chars()
        .filter(|c| c.is_alphabetic())
        .skip(1)
        .map(char::is_uppercase)
        .collect()
}

pub fn with_first_capital(phrase: &str) -> String {
    let first_word = phrase.split(' ').next().unwrap_or("");
    if has_inner_capital(first_word) {
        return phrase.to_string();
    }
    let mut chars = phrase.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => {
            let mut out = String::with_capacity(phrase.len());
            for uc in c.to_uppercase() {
                out.push(uc);
            }
            out.push_str(chars.as_str());
            out
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UserOverlay {
    pub custom_lower_to_display: HashMap<String, String>,
    pub custom_order: Vec<(String, String)>,
    pub ignored_lower: HashSet<String>,
    pub contact_lower_to_display: HashMap<String, String>,
    pub contact_letters_to_display: HashMap<String, String>,
    pub contact_order: Vec<(String, String)>,
}

impl UserOverlay {
    pub fn new(custom_words: &[String], ignored_words: &[String], contact_names: &[String]) -> Self {
        let mut custom_lower_to_display = HashMap::with_capacity(custom_words.len());
        let mut custom_order = Vec::with_capacity(custom_words.len());
        for raw in custom_words {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = user_list_key(trimmed);
            if !custom_lower_to_display.contains_key(&key) {
                custom_lower_to_display.insert(key.clone(), trimmed.to_string());
                custom_order.push((key, trimmed.to_string()));
            }
        }
        let mut ignored_lower = HashSet::with_capacity(ignored_words.len());
        for raw in ignored_words {
            let low = user_list_key(raw);
            if !low.is_empty() {
                ignored_lower.insert(low);
            }
        }
        let mut contact_lower_to_display = HashMap::with_capacity(contact_names.len());
        let mut contact_letters_to_display = HashMap::with_capacity(contact_names.len());
        let mut contact_order = Vec::with_capacity(contact_names.len());
        for raw in contact_names {
            let trimmed = raw.trim();
            let low = user_list_key(trimmed);
            if custom_lower_to_display.contains_key(&low) || ignored_lower.contains(&low) {
                continue;
            }
            let letters = name_letters_key(trimmed);
            if letters.len() < 2 {
                continue;
            }
            if !contact_lower_to_display.contains_key(&low) {
                contact_lower_to_display.insert(low.clone(), trimmed.to_string());
                contact_order.push((low, trimmed.to_string()));
            }
            contact_letters_to_display
                .entry(letters)
                .or_insert_with(|| trimmed.to_string());
        }
        Self {
            custom_lower_to_display,
            custom_order,
            ignored_lower,
            contact_lower_to_display,
            contact_letters_to_display,
            contact_order,
        }
    }

    pub fn form_of<'a, F>(
        &'a self,
        key: &'a str,
        letters: &str,
        learned: &'a PersonalTypingModel,
        mut is_ordinary_word: F,
        accepted: Option<&'a str>,
    ) -> Option<&'a str>
    where
        F: FnMut(&str) -> bool,
    {
        if let Some(d) = self.custom_lower_to_display.get(key) {
            return Some(d.as_str());
        }
        if let Some(d) = self.custom_lower_to_display.get(letters) {
            return Some(d.as_str());
        }
        if let Some(acc) = accepted {
            return Some(acc);
        }
        if !self.ignored_lower.contains(key) {
            if let Some(d) = learned.display_for_learned_word(key) {
                return Some(d);
            }
        }
        let contact = |word: &str, is_ord: &mut F| -> Option<&'a str> {
            if is_ord(word) {
                None
            } else {
                self.contact_lower_to_display
                    .get(word)
                    .or_else(|| self.contact_letters_to_display.get(word))
                    .map(String::as_str)
            }
        };
        contact(key, &mut is_ordinary_word).or_else(|| contact(letters, &mut is_ordinary_word))
    }
}

/// LCS word alignment matching `WordAlignment.kt` (`placesIn`).
pub fn places_in(from: &[String], to: &[String]) -> Vec<i32> {
    let n = from.len();
    let m = to.len();
    if n == 0 || m == 0 {
        return vec![-1; n];
    }
    let words_per_row = (m + 63) / 64;
    let mut past_from = vec![0u64; n * words_per_row];
    let mut below = vec![0u32; m + 1];
    let mut row = vec![0u32; m + 1];
    for i in (0..n).rev() {
        let row_base = i * words_per_row;
        for j in (0..m).rev() {
            row[j] = if from[i] == to[j] {
                below[j + 1] + 1
            } else {
                below[j].max(row[j + 1])
            };
            if below[j] >= row[j + 1] {
                past_from[row_base + (j >> 6)] |= 1u64 << (j & 63);
            }
        }
        std::mem::swap(&mut below, &mut row);
    }
    let mut places = vec![-1i32; n];
    let mut i = 0usize;
    let mut j = 0usize;
    while i < n && j < m {
        if from[i] == to[j] {
            places[i] = j as i32;
            i += 1;
            j += 1;
        } else if (past_from[i * words_per_row + (j >> 6)] & (1u64 << (j & 63))) != 0 {
            i += 1;
        } else {
            j += 1;
        }
    }
    places
}

#[inline]
pub fn is_apostrophe(ch: char) -> bool {
    ch == '\'' || ch == '\u{2019}'
}

#[inline]
pub fn letter_index(ch: u8) -> usize {
    if ch == b'\'' {
        APOSTROPHE
    } else {
        (ch - b'a') as usize
    }
}

pub fn letters_only(word: &str) -> String {
    if word.contains('\'') {
        word.replace('\'', "")
    } else {
        word.to_string()
    }
}

/// Exact port of `LetterOrder.kt` (`letterOrderOf`).
pub fn letter_order_of(words: &[String]) -> Vec<usize> {
    const LETTER_BITS: u32 = 5;
    let place_bits: u32 = if words.is_empty() {
        1
    } else {
        32 - (words.len() as u32).leading_zeros()
    };
    let most = ((63 - place_bits) / LETTER_BITS) as usize;
    let mut numbers: Vec<u64> = Vec::with_capacity(words.len());
    for (place, word) in words.iter().enumerate() {
        if !word.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'') {
            continue;
        }
        let mut number = 0u64;
        let mut letters = 0usize;
        for b in word.bytes() {
            if b != b'\'' && letters < most {
                number = (number << LETTER_BITS) | (b - b'a' + 1) as u64;
                letters += 1;
            }
        }
        let shift = ((most - letters) as u32) * LETTER_BITS + place_bits;
        numbers.push((number << shift) | (place as u64));
    }
    numbers.sort_unstable();
    let place_mask = (1u64 << place_bits) - 1;
    let mut order: Vec<usize> = numbers.iter().map(|&n| (n & place_mask) as usize).collect();
    let size = order.len();
    let mut from = 0usize;
    while from < size {
        let mut until = from + 1;
        while until < size && (numbers[until] >> place_bits) == (numbers[from] >> place_bits) {
            until += 1;
        }
        if until - from > 1 {
            // Preserve stable order among identical letter-stripped strings.
            order[from..until].sort_by(|&a, &b| letters_only(&words[a]).cmp(&letters_only(&words[b])));
        }
        from = until;
    }
    order
}

/// Exact port of `WordsByBeginning.kt` backed by a contiguous byte slab (zero per-word String allocs).
#[derive(Debug, Clone)]
pub struct WordsByBeginning {
    bytes: Vec<u8>,
    offsets: Vec<u32>,
    sums: Vec<f64>,
    pub with_apostrophe: HashMap<String, f64>,
}

impl WordsByBeginning {
    pub fn of<F>(words: &[String], order: &[usize], mut share: F) -> Self
    where
        F: FnMut(usize) -> f64,
    {
        let mut sums = vec![0.0f64; order.len() + 1];
        let mut with_apostrophe = HashMap::new();
        let mut offsets = Vec::with_capacity(order.len() + 1);
        let mut bytes = Vec::with_capacity(order.len() * 8);
        offsets.push(0u32);
        for (i, &ord) in order.iter().enumerate() {
            let word = &words[ord];
            let counts = share(ord);
            sums[i + 1] = sums[i] + counts;
            let start = bytes.len();
            for b in word.bytes() {
                if b.is_ascii_lowercase() {
                    bytes.push(b);
                }
            }
            if bytes.len() - start < word.len() {
                with_apostrophe.insert(word.clone(), counts);
            }
            offsets.push(bytes.len() as u32);
        }
        Self {
            bytes,
            offsets,
            sums,
            with_apostrophe,
        }
    }

    pub fn of_sorted<F>(words: &[String], share: F) -> Self
    where
        F: FnMut(usize) -> f64,
    {
        let order: Vec<usize> = (0..words.len()).collect();
        Self::of(words, &order, share)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn share(&self, from: usize, until: usize) -> f64 {
        self.sums[until] - self.sums[from]
    }

    #[inline]
    pub fn first(&self, from: usize, until: usize, depth: usize, letter: u8) -> usize {
        let mut low = from;
        let mut high = until;
        while low < high {
            let middle = (low + high) >> 1;
            let s = self.offsets[middle] as usize;
            let e = self.offsets[middle + 1] as usize;
            let word = &self.bytes[s..e];
            if word.len() <= depth || word[depth] < letter {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }
}

/// Exact port of `WordsByLetters.kt`.
#[derive(Debug, Clone)]
pub struct LetterGroup {
    pub count: usize,
    pub places: Vec<usize>,
    pub letters: Vec<u8>,
    pub first: Option<usize>,
    pub shared: Vec<u16>,
}

impl LetterGroup {
    fn empty() -> Self {
        Self {
            count: 0,
            places: Vec::new(),
            letters: Vec::new(),
            first: None,
            shared: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WordsByLetters {
    groups: Vec<LetterGroup>,
    none: LetterGroup,
}

impl WordsByLetters {
    pub fn new(words: &[String], order: &[usize]) -> Self {
        let counts: Vec<usize> = order
            .iter()
            .map(|&ord| words[ord].bytes().filter(|&b| b != b'\'').count())
            .collect();
        let max_count = counts.iter().copied().max().unwrap_or(0);
        let mut sizes = vec![0usize; max_count + 1];
        for &c in &counts {
            sizes[c] += 1;
        }
        let mut places: Vec<Vec<usize>> = sizes.iter().map(|&sz| Vec::with_capacity(sz)).collect();
        let mut letters: Vec<Vec<u8>> = sizes
            .iter()
            .enumerate()
            .map(|(c, &sz)| Vec::with_capacity(sz * c))
            .collect();
        for (&ord, &c) in order.iter().zip(counts.iter()) {
            places[c].push(ord);
            for b in words[ord].bytes() {
                if b != b'\'' {
                    letters[c].push(b - b'a');
                }
            }
        }
        let mut groups = Vec::with_capacity(max_count + 1);
        for c in 0..=max_count {
            if sizes[c] == 0 {
                groups.push(LetterGroup::empty());
            } else {
                let first = places[c].iter().copied().min();
                let n = places[c].len();
                let mut shared = vec![0u16; n];
                for w in 1..n {
                    let mut same = 0usize;
                    let cur = &letters[c][w * c..(w + 1) * c];
                    let prev = &letters[c][(w - 1) * c..w * c];
                    while same < c && cur[same] == prev[same] {
                        same += 1;
                    }
                    shared[w] = same as u16;
                }
                groups.push(LetterGroup {
                    count: c,
                    places: std::mem::take(&mut places[c]),
                    letters: std::mem::take(&mut letters[c]),
                    first,
                    shared,
                });
            }
        }
        Self {
            groups,
            none: LetterGroup::empty(),
        }
    }

    #[inline]
    pub fn of(&self, count: usize) -> &LetterGroup {
        if count >= 1 && count < self.groups.len() {
            &self.groups[count]
        } else {
            &self.none
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_order_handles_apostrophes_long_words_and_ignores_non_alpha() {
        let words: Vec<String> = vec![
            "zebra",
            "gpt-6",
            "cant",
            "can't",
            "internationalization",
            "internationalizations",
            "alpha",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let order = letter_order_of(&words);
        let ordered: Vec<&str> = order.iter().map(|&i| words[i].as_str()).collect();
        assert_eq!(
            ordered,
            vec![
                "alpha",
                "cant",
                "can't",
                "internationalization",
                "internationalizations",
                "zebra",
            ]
        );
    }

    #[test]
    fn places_in_finds_longest_alignment() {
        let from: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let to: Vec<String> = ["a", "x", "c", "y", "d"].iter().map(|s| s.to_string()).collect();
        assert_eq!(places_in(&from, &to), vec![0, -1, 2, 4]);
    }

    #[test]
    fn roman_numeral_check_matches_expected() {
        assert!(is_roman_numeral("viii"));
        assert!(is_roman_numeral("xvii"));
        assert!(is_roman_numeral("xciv"));
        assert!(!is_roman_numeral("xxxx"));
        assert!(!is_roman_numeral("test"));
    }

    #[test]
    fn listed_words_synthesizes_contraction_bigrams() {
        let list: Vec<String> = ["the", "we", "are", "going", "to", "not", "do", "you", "i", "he", "she", "they"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // "we" (1) -> "are" (2) cost 4, "are" (2) -> "going" (3) cost 6, "to" (4) -> "we" (1) cost 8
        let mut b = BigramBuilder::new();
        b.add(1, 2, 4);
        b.add(2, 3, 6);
        b.add(4, 1, 8);
        let listed = ListedWords::new(list, b.build());
        let were_id = listed.id_of("we're");
        let going_id = listed.id_of("going");
        let to_id = listed.id_of("to");
        assert!(were_id >= 0);
        // "we're" -> "going" inherited from "are" -> "going"
        assert!(listed.pairs.lookup_half_bits(were_id, going_id) > 0);
        // "to" -> "we're" inherited from "to" -> "we"
        assert!(listed.pairs.lookup_half_bits(to_id, were_id) > 0);
        // "are" -> "we're" suppressed because clause goes on after "are"
        let are_id = listed.id_of("are");
        assert!(listed.clause_goes_on_after(are_id));
    }
}
