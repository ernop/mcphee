use crate::text::osa_distance_max2_bytes;
use std::collections::{HashMap, HashSet};

pub const MAX_SUGGEST_LEN: usize = 24;
pub const MAX_INDEX_LEN: usize = MAX_SUGGEST_LEN + 2;

#[derive(Debug, Clone)]
struct CondStep {
    any: bool,
    negated: bool,
    chars: Vec<char>,
}

impl CondStep {
    #[inline]
    fn matches(&self, c: char) -> bool {
        if self.any {
            return true;
        }
        let hit = self.chars.contains(&c);
        if self.negated {
            !hit
        } else {
            hit
        }
    }
}

#[derive(Debug, Clone)]
struct AffixCond {
    steps: Vec<CondStep>,
}

impl AffixCond {
    fn compile(raw: &str) -> Self {
        let pattern = raw.trim();
        if pattern.is_empty() || pattern == "." {
            return Self { steps: Vec::new() };
        }
        let chars: Vec<char> = pattern.chars().collect();
        let mut steps = Vec::with_capacity(4);
        let mut i = 0usize;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '.' {
                steps.push(CondStep {
                    any: true,
                    negated: false,
                    chars: Vec::new(),
                });
                i += 1;
            } else if ch == '[' {
                if let Some(close_rel) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let close = i + 1 + close_rel;
                    let negated = i + 1 < close && chars[i + 1] == '^';
                    let start = if negated { i + 2 } else { i + 1 };
                    steps.push(CondStep {
                        any: false,
                        negated,
                        chars: chars[start..close].to_vec(),
                    });
                    i = close + 1;
                } else {
                    steps.push(CondStep {
                        any: false,
                        negated: false,
                        chars: vec![ch],
                    });
                    i += 1;
                }
            } else {
                steps.push(CondStep {
                    any: false,
                    negated: false,
                    chars: vec![ch],
                });
                i += 1;
            }
        }
        Self { steps }
    }

    fn matches(&self, word: &str, from_start: bool) -> bool {
        if self.steps.is_empty() {
            return true;
        }
        if word.is_ascii() {
            let b = word.as_bytes();
            if b.len() < self.steps.len() {
                return false;
            }
            let offset = if from_start {
                0
            } else {
                b.len() - self.steps.len()
            };
            for (i, step) in self.steps.iter().enumerate() {
                if !step.matches(b[offset + i] as char) {
                    return false;
                }
            }
            return true;
        }
        let chars: Vec<char> = word.chars().collect();
        if chars.len() < self.steps.len() {
            return false;
        }
        let offset = if from_start {
            0
        } else {
            chars.len() - self.steps.len()
        };
        for (i, step) in self.steps.iter().enumerate() {
            if !step.matches(chars[offset + i]) {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone)]
struct AffixRule {
    strip: String,
    add: String,
    cond: AffixCond,
    is_prefix: bool,
}

impl AffixRule {
    fn apply(&self, stem: &str) -> Option<String> {
        if !self.cond.matches(stem, self.is_prefix) {
            return None;
        }
        if self.is_prefix {
            if !self.strip.is_empty() {
                let rest = stem.strip_prefix(&self.strip)?;
                let mut out = String::with_capacity(self.add.len() + rest.len());
                out.push_str(&self.add);
                out.push_str(rest);
                Some(out)
            } else {
                let mut out = String::with_capacity(self.add.len() + stem.len());
                out.push_str(&self.add);
                out.push_str(stem);
                Some(out)
            }
        } else if !self.strip.is_empty() {
            let rest = stem.strip_suffix(&self.strip)?;
            let mut out = String::with_capacity(rest.len() + self.add.len());
            out.push_str(rest);
            out.push_str(&self.add);
            Some(out)
        } else {
            let mut out = String::with_capacity(stem.len() + self.add.len());
            out.push_str(stem);
            out.push_str(&self.add);
            Some(out)
        }
    }
}

#[derive(Debug, Clone)]
struct AffixGroup {
    cross_product: bool,
    rules: Vec<AffixRule>,
}

#[derive(Debug, Clone, Default)]
struct OsaBucket {
    /// Canonical suggestion display (lowercase if lowercase exists, else cased form).
    words: Vec<String>,
    /// Lowercase ASCII string used for OSA<=2 matching.
    lowers: Vec<String>,
    /// 27-bit mask (bits 0..25 for a..z, bit 26 for `'`).
    masks: Vec<u32>,
}

/// Pure-Rust Hunspell dictionary with automatic `SET` charset detection, full PFX/SFX
/// cross-product expansion, O(1) exact/case lookups, and bitmask-indexed OSA<=2 search.
#[derive(Debug, Clone)]
pub struct HunspellDict {
    pub id: String,
    exact_words: HashSet<String>,
    lower_words: HashSet<String>,
    capitalized: HashMap<String, String>,
    no_suggest_lower: HashSet<String>,
    pub rep_rules: Vec<(String, String)>,
    osa_buckets: Vec<OsaBucket>,
    /// Pure lowercase suggestable ASCII words grouped by length `0..=MAX_INDEX_LEN`
    /// (for Android `LexiconFilter` / `TapWordSuggester` / `SwipeDecoder` sharing).
    lower_buckets: Vec<Vec<String>>,
}

#[inline]
pub fn letter_bitmask(s: &str) -> u32 {
    let mut mask = 0u32;
    for b in s.bytes() {
        if b.is_ascii_lowercase() {
            mask |= 1u32 << (b - b'a');
        } else if b == b'\'' {
            mask |= 1u32 << 26;
        }
    }
    mask
}

/// Decodes raw `.aff`/`.dic` bytes strictly according to the declarative `SET <encoding>` header inside `.aff`.
/// Rejects unsupported encodings and invalid UTF-8 instead of silently corrupting characters.
pub fn decode_hunspell_bytes(aff_bytes: &[u8], dic_bytes: &[u8]) -> Result<(String, String), String> {
    let encoding = detect_encoding_from_aff(aff_bytes);
    match encoding.as_deref() {
        Some("ISO8859-1") | Some("ISO-8859-1") | Some("LATIN1") => {
            let aff: String = aff_bytes.iter().map(|&b| b as char).collect();
            let dic: String = dic_bytes.iter().map(|&b| b as char).collect();
            Ok((aff, dic))
        }
        None | Some("UTF-8") | Some("UTF8") => {
            let aff = std::str::from_utf8(aff_bytes)
                .map_err(|e| format!("Invalid UTF-8 in Hunspell .aff: {e}"))?
                .to_string();
            let dic = std::str::from_utf8(dic_bytes)
                .map_err(|e| format!("Invalid UTF-8 in Hunspell .dic: {e}"))?
                .to_string();
            Ok((aff, dic))
        }
        Some(other) => Err(format!("Unsupported Hunspell SET encoding: '{other}'")),
    }
}

fn detect_encoding_from_aff(aff_bytes: &[u8]) -> Option<String> {
    let head_len = aff_bytes.len().min(4096);
    let head: String = aff_bytes[..head_len].iter().map(|&b| b as char).collect();
    for raw_line in head.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some("SET"), Some(enc)) = (parts.next(), parts.next()) {
            return Some(enc.to_ascii_uppercase());
        }
    }
    None
}

fn apply_iconv(text: &str, iconv_rules: &[(String, String)]) -> String {
    let mut cur = text.to_string();
    for (from, to) in iconv_rules {
        if cur.contains(from.as_str()) {
            cur = cur.replace(from.as_str(), to.as_str());
        }
    }
    cur
}

fn is_valid_ordinal(word: &str) -> bool {
    let b = word.as_bytes();
    if b.len() < 3 {
        return false;
    }
    let suffix = &b[b.len() - 2..];
    if suffix != b"st" && suffix != b"nd" && suffix != b"rd" && suffix != b"th" {
        return false;
    }
    let num_end = b.len() - 2;
    if !b[..num_end].iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let last_digit = b[num_end - 1];
    let prev_digit = if num_end >= 2 { b[num_end - 2] } else { b'0' };
    if prev_digit == b'1' {
        return suffix == b"th";
    }
    match last_digit {
        b'1' => suffix == b"st",
        b'2' => suffix == b"nd",
        b'3' => suffix == b"rd",
        _ => suffix == b"th",
    }
}

impl HunspellDict {
    pub fn parse_bytes(
        id: impl Into<String>,
        aff_bytes: &[u8],
        dic_bytes: &[u8],
    ) -> Result<Self, String> {
        let (aff, dic) = decode_hunspell_bytes(aff_bytes, dic_bytes)?;
        Self::parse(id, &aff, &dic)
    }

    pub fn parse(id: impl Into<String>, aff_text: &str, dic_text: &str) -> Result<Self, String> {
        let id_str = id.into();
        let mut pfx_groups: HashMap<char, AffixGroup> = HashMap::with_capacity(16);
        let mut sfx_groups: HashMap<char, AffixGroup> = HashMap::with_capacity(32);
        let mut rep_rules: Vec<(String, String)> = Vec::with_capacity(96);
        let mut iconv_rules: Vec<(String, String)> = Vec::with_capacity(4);
        let mut no_suggest_flag: Option<char> = None;
        let mut only_in_compound_flag: Option<char> = None;

        for raw_line in aff_text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }
            match parts[0] {
                "NOSUGGEST" => no_suggest_flag = parts[1].chars().next(),
                "ONLYINCOMPOUND" => only_in_compound_flag = parts[1].chars().next(),
                "ICONV" => {
                    if parts.len() >= 3 && parts[1].parse::<usize>().is_err() {
                        iconv_rules.push((parts[1].to_string(), parts[2].to_string()));
                    }
                }
                "REP" => {
                    if parts.len() >= 3 && parts[1].parse::<usize>().is_err() {
                        rep_rules.push((parts[1].replace('_', " "), parts[2].replace('_', " ")));
                    }
                }
                "PFX" | "SFX" => {
                    let is_prefix = parts[0] == "PFX";
                    let Some(flag) = parts[1].chars().next() else {
                        continue;
                    };
                    let map = if is_prefix {
                        &mut pfx_groups
                    } else {
                        &mut sfx_groups
                    };
                    if parts.len() == 4 && (parts[2] == "Y" || parts[2] == "N") {
                        map.insert(
                            flag,
                            AffixGroup {
                                cross_product: parts[2] == "Y",
                                rules: Vec::new(),
                            },
                        );
                    } else if parts.len() >= 5 {
                        if let Some(group) = map.get_mut(&flag) {
                            let strip = if parts[2] == "0" {
                                String::new()
                            } else {
                                parts[2].to_string()
                            };
                            let raw_add = if parts[3] == "0" { "" } else { parts[3] };
                            let add_before_slash = raw_add.split('/').next().unwrap_or("");
                            let add = apply_iconv(add_before_slash, &iconv_rules)
                                .replace('\u{2019}', "'");
                            let cond = AffixCond::compile(parts[4]);
                            group.rules.push(AffixRule {
                                strip,
                                add,
                                cond,
                                is_prefix,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        let mut exact_words: HashSet<String> = HashSet::with_capacity(131_072);
        let mut lower_words: HashSet<String> = HashSet::with_capacity(131_072);
        let mut capitalized: HashMap<String, String> = HashMap::with_capacity(32_768);
        let mut suggestable_lower: HashSet<String> = HashSet::with_capacity(131_072);
        let mut no_suggest_lower: HashSet<String> = HashSet::with_capacity(2_048);

        let mut add_word = |word: String, no_suggest: bool| {
            if word.is_empty() {
                return;
            }
            let is_all_lower = !word.bytes().any(|b| b.is_ascii_uppercase())
                && (word.is_ascii() || !word.chars().any(|c| c.is_uppercase()));
            if is_all_lower {
                if no_suggest {
                    if !suggestable_lower.contains(&word) {
                        no_suggest_lower.insert(word.clone());
                    }
                } else {
                    suggestable_lower.insert(word.clone());
                    no_suggest_lower.remove(&word);
                }
                lower_words.insert(word.clone());
            } else {
                let key = if word.is_ascii() {
                    word.to_ascii_lowercase()
                } else {
                    word.to_lowercase()
                };
                if !no_suggest {
                    capitalized.entry(key).or_insert_with(|| word.clone());
                } else if !suggestable_lower.contains(&key) {
                    no_suggest_lower.insert(key);
                }
            }
            exact_words.insert(word);
        };

        let mut prefix_out: Vec<String> = Vec::with_capacity(8);
        let mut first_line = true;
        for raw_line in dic_text.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if first_line {
                first_line = false;
                if trimmed.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
            }
            let entry_part = trimmed.split('\t').next().unwrap_or(trimmed);
            let (raw_stem, flags) = match entry_part.find('/') {
                Some(idx) => (&entry_part[..idx], &entry_part[idx + 1..]),
                None => (entry_part, ""),
            };
            if raw_stem.is_empty() {
                continue;
            }
            let stem = if raw_stem.contains('\u{2019}') {
                raw_stem.replace('\u{2019}', "'")
            } else {
                raw_stem.to_string()
            };
            if let Some(oc) = only_in_compound_flag {
                if flags.contains(oc) {
                    continue;
                }
            }
            let no_suggest = no_suggest_flag.map_or(false, |nf| flags.contains(nf));
            add_word(stem.clone(), no_suggest);
            if flags.is_empty() {
                continue;
            }

            prefix_out.clear();
            let mut has_cross_pfx = false;
            for fl in flags.chars() {
                if let Some(fg) = pfx_groups.get(&fl) {
                    for rule in &fg.rules {
                        if let Some(derived) = rule.apply(&stem) {
                            if fg.cross_product {
                                prefix_out.push(derived.clone());
                                has_cross_pfx = true;
                            }
                            add_word(derived, no_suggest);
                        }
                    }
                }
            }
            for fl in flags.chars() {
                if let Some(fg) = sfx_groups.get(&fl) {
                    for rule in &fg.rules {
                        if let Some(derived) = rule.apply(&stem) {
                            add_word(derived, no_suggest);
                        }
                        if has_cross_pfx && fg.cross_product {
                            for p in &prefix_out {
                                if let Some(crossed) = rule.apply(p) {
                                    add_word(crossed, no_suggest);
                                }
                            }
                        }
                    }
                }
            }
        }

        if exact_words.is_empty() {
            return Err(format!("Hunspell dictionary '{id_str}' parsed 0 words"));
        }

        // Build deterministic length-bucketed indices for fast OSA<=2 suggestions and LexiconFilter sharing.
        let mut osa_buckets = vec![OsaBucket::default(); MAX_INDEX_LEN + 1];
        let mut lower_buckets = vec![Vec::<String>::new(); MAX_INDEX_LEN + 1];
        let mut seen_osa: HashSet<String> = HashSet::with_capacity(lower_words.len() + capitalized.len());

        // 1. All suggestable lowercase ASCII words (sorted per bucket for deterministic export and search)
        let mut sorted_lower: Vec<&String> = lower_words
            .iter()
            .filter(|w| {
                let len = w.len();
                (2..=MAX_INDEX_LEN).contains(&len)
                    && !no_suggest_lower.contains(*w)
                    && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
            })
            .collect();
        sorted_lower.sort_unstable();
        for w in sorted_lower {
            let len = w.len();
            lower_buckets[len].push(w.clone());
            if seen_osa.insert(w.clone()) {
                let mask = letter_bitmask(w);
                let bucket = &mut osa_buckets[len];
                bucket.words.push(w.clone());
                bucket.lowers.push(w.clone());
                bucket.masks.push(mask);
            }
        }
        // 2. Capitalized-only suggestable ASCII words (e.g. "Monday", "Jupiter") for OSA<=2 suggest parity
        let mut sorted_cap: Vec<(&String, &String)> = capitalized
            .iter()
            .filter(|(low, _)| {
                let len = low.len();
                (2..=MAX_INDEX_LEN).contains(&len)
                    && !no_suggest_lower.contains(*low)
                    && low.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
            })
            .collect();
        sorted_cap.sort_unstable_by(|a, b| a.0.cmp(b.0));
        for (low, disp) in sorted_cap {
            let len = low.len();
            if seen_osa.insert(low.clone()) {
                let mask = letter_bitmask(low);
                let bucket = &mut osa_buckets[len];
                bucket.words.push(disp.clone());
                bucket.lowers.push(low.clone());
                bucket.masks.push(mask);
            }
        }

        Ok(Self {
            id: id_str,
            exact_words,
            lower_words,
            capitalized,
            no_suggest_lower,
            rep_rules,
            osa_buckets,
            lower_buckets,
        })
    }

    pub fn exact_count(&self) -> usize {
        self.exact_words.len()
    }

    pub fn contains(&self, word: &str) -> bool {
        if word.is_empty() {
            return false;
        }
        let plain_cow: std::borrow::Cow<'_, str> = if word.contains('\u{2019}') {
            std::borrow::Cow::Owned(word.replace('\u{2019}', "'"))
        } else {
            std::borrow::Cow::Borrowed(word)
        };
        let plain = plain_cow.as_ref();
        if self.exact_words.contains(plain) {
            return true;
        }

        let first = plain.chars().next().unwrap();
        if first.is_ascii_uppercase() || first.is_uppercase() {
            let mut all_upper = plain.chars().count() >= 2;
            let mut rest_lower = true;
            for c in plain.chars().skip(1) {
                if c.is_lowercase() {
                    all_upper = false;
                } else if c.is_uppercase() {
                    rest_lower = false;
                }
            }
            let lower = if plain.is_ascii() {
                plain.to_ascii_lowercase()
            } else {
                plain.to_lowercase()
            };
            if rest_lower && self.lower_words.contains(&lower) {
                return true;
            }
            if all_upper {
                if self.lower_words.contains(&lower) {
                    return true;
                }
                let title = crate::text::title_case(&lower);
                if self.exact_words.contains(&title) {
                    return true;
                }
            }
        }
        is_valid_ordinal(plain)
    }

    #[inline]
    pub fn is_suggestable(&self, lower: &str) -> bool {
        self.lower_words.contains(lower) && !self.no_suggest_lower.contains(lower)
    }

    #[inline]
    pub fn has_lowercase_word(&self, lower: &str) -> bool {
        self.lower_words.contains(lower)
    }

    #[inline]
    pub fn has_capitalized_form(&self, lower: &str) -> bool {
        self.capitalized.contains_key(lower)
    }

    #[inline]
    pub fn capitalized_display(&self, lower: &str) -> Option<&str> {
        self.capitalized.get(lower).map(String::as_str)
    }

    #[inline]
    pub fn is_no_suggest_lower(&self, lower: &str) -> bool {
        self.no_suggest_lower.contains(lower)
    }

    pub fn capitalized_only_words(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (k, disp) in &self.capitalized {
            if !self.lower_words.contains(k) && !self.no_suggest_lower.contains(k) {
                out.push((k.clone(), disp.clone()));
            }
        }
        out.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn for_each_capitalized_only_word<F>(&self, mut emit: F)
    where
        F: FnMut(&str, &str),
    {
        for (k, disp) in &self.capitalized {
            if !self.lower_words.contains(k) && !self.no_suggest_lower.contains(k) {
                emit(k.as_str(), disp.as_str());
            }
        }
    }

    pub fn for_each_suggestable_word<F>(&self, min_len: usize, max_len: usize, mut emit: F)
    where
        F: FnMut(&str),
    {
        let lo = min_len.max(2);
        let hi = max_len.min(MAX_INDEX_LEN);
        for len in lo..=hi {
            for w in &self.lower_buckets[len] {
                emit(w.as_str());
            }
        }
    }

    /// Batch classification for Android lexicon loading (replaces tens of thousands of per-word JNI calls).
    /// Returns per-word flags bitmask (`1=suggestable, 2=has_cap, 4=no_suggest, 8=has_lower`)
    /// and `(index, capitalized_display)` pairs for words with a capitalized dictionary form.
    pub fn classify_batch<'a>(&self, words: &[&'a str]) -> (Vec<u8>, Vec<(usize, String)>) {
        let mut flags = Vec::with_capacity(words.len());
        let mut caps = Vec::new();
        for (idx, &w) in words.iter().enumerate() {
            let has_lower = self.lower_words.contains(w);
            let no_suggest = self.no_suggest_lower.contains(w);
            let cap_disp = self.capitalized.get(w);
            let mut f = 0u8;
            if has_lower && !no_suggest {
                f |= 1;
            }
            if let Some(disp) = cap_disp {
                f |= 2;
                caps.push((idx, disp.clone()));
            }
            if no_suggest {
                f |= 4;
            }
            if has_lower {
                f |= 8;
            }
            flags.push(f);
        }
        (flags, caps)
    }

    pub fn suggestable_words(&self, min_len: usize, max_len: usize) -> Vec<String> {
        let lo = min_len.max(2);
        let hi = max_len.min(MAX_INDEX_LEN);
        let mut out = Vec::new();
        for len in lo..=hi {
            out.extend(self.lower_buckets[len].iter().cloned());
        }
        out
    }

    /// Scans length buckets `[len-2..=len+2]` with a 27-bit mask prefilter and banded OSA<=2.
    pub fn collect_osa_max2<F>(&self, lower: &str, mut sink: F)
    where
        F: FnMut(&str, u8),
    {
        let m = lower.len();
        if !(2..=MAX_SUGGEST_LEN).contains(&m) || !lower.is_ascii() {
            return;
        }
        let lb = lower.as_bytes();
        let wm = letter_bitmask(lower);
        let lo = m.saturating_sub(2).max(2);
        let hi = (m + 2).min(MAX_INDEX_LEN);
        for target_len in lo..=hi {
            let bucket = &self.osa_buckets[target_len];
            if bucket.words.is_empty() {
                continue;
            }
            let max_a_only: u32 = match target_len.saturating_sub(m) {
                2 => 0,
                1 => 1,
                _ => 2,
            };
            let max_b_only: u32 = match m.saturating_sub(target_len) {
                2 => 0,
                1 => 1,
                _ => 2,
            };
            for i in 0..bucket.words.len() {
                let mask = bucket.masks[i];
                if (wm & !mask).count_ones() > max_a_only || (mask & !wm).count_ones() > max_b_only {
                    continue;
                }
                let dist = osa_distance_max2_bytes(lb, bucket.lowers[i].as_bytes());
                if dist == 1 || dist == 2 {
                    sink(&bucket.words[i], dist);
                }
            }
        }
    }

    /// REP phonetic substitution hits that are valid, suggestable words in this dictionary.
    pub fn collect_rep_matches(&self, lower: &str, out: &mut Vec<String>) {
        for (from, to) in &self.rep_rules {
            if let Some(idx) = lower.find(from.as_str()) {
                let mut replaced = String::with_capacity(lower.len() + to.len());
                replaced.push_str(&lower[..idx]);
                replaced.push_str(to);
                replaced.push_str(&lower[idx + from.len()..]);
                let rep_low = crate::text::spelling_key(&replaced);
                if self.contains(&replaced) && !self.is_no_suggest_lower(&rep_low) {
                    out.push(replaced);
                }
            }
        }
    }
}
