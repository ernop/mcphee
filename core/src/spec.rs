use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub const DEFAULT_RULES_JSON: &str = include_str!("../../spec/rules.json");
pub const DEFAULT_VOCABULARY_JSON: &str = include_str!("../../spec/vocabulary.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRules {
    pub misspelled: bool,
    pub unknown: bool,
    pub doublespace: bool,
    pub sentence_capitalization: bool,
    pub terminal_punctuation: bool,
    pub echo: bool,
    pub obscure_repeat: bool,
    pub culture: bool,
    pub caps: bool,
    pub origin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsStyleDef {
    pub id: String,
    pub label: String,
    pub start_case: String,
    pub sentence_gap: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginMeta {
    pub code: String,
    pub label: String,
    pub group: String,
    pub germanic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginGroupDef {
    pub id: String,
    pub label: String,
    pub germanic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractionEntry {
    pub display: String,
    pub letters: String,
    pub rank: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NonProseExclusions {
    pub core: Vec<String>,
    pub web_social: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelCosts {
    pub apostrophe: f64,
    pub transposition: f64,
    pub near_sub: f64,
    pub vowel_sub: f64,
    pub med_sub: f64,
    pub far_sub: f64,
    pub doubled_letter: f64,
    pub near_ins_del: f64,
    pub other_ins_del: f64,
    pub edit2: f64,
    pub fallback: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QwertyRow {
    pub keys: String,
    pub offset: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViterbiScoring {
    pub unigram_offset: u32,
    pub unigram_floor_bits: f64,
    pub pronoun_a_bits: f64,
    pub stopword_bits: f64,
    pub oov_bits: f64,
    pub backoff_penalty_bits: f64,
    pub both_sides_margin_bits: f64,
    pub one_side_margin_bits: f64,
    pub beam_width: usize,
    pub space_insert_bits: f64,
    pub space_delete_bits: f64,
    pub space_shift_bits: f64,
    pub near_key_dist: f64,
    pub med_key_dist: f64,
    pub channel_costs: ChannelCosts,
    pub qwerty_rows: Vec<QwertyRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesSpecRaw {
    pub version: String,
    #[serde(default)]
    pub base_dictionary_policy: String,
    pub profiles: HashMap<String, ProfileRules>,
    pub caps_styles: Vec<CapsStyleDef>,
    pub origin_meta: HashMap<String, OriginMeta>,
    pub origin_groups: Vec<OriginGroupDef>,
    pub culture_allcaps: HashMap<String, String>,
    pub culture_words: Vec<String>,
    pub stopwords: Vec<String>,
    pub contractions: Vec<ContractionEntry>,
    pub common_typos: HashMap<String, String>,
    pub non_terminal_abbreviations: Vec<String>,
    pub origin_stem_rules: Vec<(String, String)>,
    pub non_prose_exclusions: NonProseExclusions,
    pub viterbi_scoring: ViterbiScoring,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabularySpecRaw {
    #[serde(default)]
    pub ranked: HashMap<String, u32>,
    #[serde(default)]
    pub short_words: Vec<String>,
    #[serde(default)]
    pub short_acronyms: Vec<String>,
    #[serde(default)]
    pub words: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub excluded: Vec<String>,
    #[serde(default)]
    pub editorial: Vec<String>,
    #[serde(default)]
    pub extra_typos: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct McPheeSpec {
    pub version: String,
    pub base_dictionary_policy: String,
    pub spec_digest: String,
    pub profiles: HashMap<String, ProfileRules>,
    pub caps_styles: Vec<CapsStyleDef>,
    pub origin_meta: HashMap<String, OriginMeta>,
    pub origin_groups: Vec<OriginGroupDef>,
    pub culture_allcaps: HashMap<String, String>,
    pub culture_words: HashSet<String>,
    pub stopwords: HashSet<String>,
    pub contractions: Vec<ContractionEntry>,
    pub contraction_freq_rank: HashMap<String, u32>,
    pub common_typos: HashMap<String, String>,
    pub non_terminal_abbrevs: HashSet<String>,
    pub origin_stem_rules: Vec<(String, String)>,
    pub viterbi: ViterbiScoring,
    pub qwerty_pos: HashMap<u8, (f64, f64)>,
    pub core_exclusion_regexes: Vec<Regex>,
    pub web_exclusion_regexes: Vec<Regex>,
    pub vocab_ranked: HashMap<String, u32>,
    pub vocab_short_words: HashSet<String>,
    pub vocab_short_acronyms: HashMap<String, String>,
    pub vocab_display_by_lower: HashMap<String, String>,
    pub vocab_excluded: HashSet<String>,
    pub vocab_editorial: HashSet<String>,
    pub vocab_extra_typos: HashSet<String>,
    pub vocab_lower: HashSet<String>,
    pub vocab_cased: HashMap<String, String>,
    pub vocab_cased_exact: HashSet<String>,
}

impl McPheeSpec {
    pub fn default_spec() -> &'static Self {
        static DEFAULT: OnceLock<McPheeSpec> = OnceLock::new();
        DEFAULT.get_or_init(Self::load_default)
    }

    pub fn load_default() -> Self {
        Self::from_json(DEFAULT_RULES_JSON, DEFAULT_VOCABULARY_JSON)
            .expect("embedded spec/rules.json and spec/vocabulary.json must be valid")
    }

    pub fn core_exclusion_byte_ranges(&self, text: &str) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        for re in &self.core_exclusion_regexes {
            for m in re.find_iter(text) {
                if m.start() < m.end() {
                    ranges.push((m.start(), m.end()));
                }
            }
        }
        crate::text::merge_ranges(ranges)
    }

    pub fn from_json(rules_json: &str, vocab_json: &str) -> Result<Self, String> {
        let raw: RulesSpecRaw =
            serde_json::from_str(rules_json).map_err(|e| format!("Invalid rules.json: {e}"))?;
        let vocab: VocabularySpecRaw = serde_json::from_str(vocab_json)
            .map_err(|e| format!("Invalid vocabulary.json: {e}"))?;

        let mut contraction_freq_rank = HashMap::with_capacity(raw.contractions.len() * 2);
        for c in &raw.contractions {
            contraction_freq_rank.insert(c.display.to_ascii_lowercase(), c.rank);
        }

        let mut qwerty_pos = HashMap::with_capacity(32);
        for (r, row) in raw.viterbi_scoring.qwerty_rows.iter().enumerate() {
            for (c, b) in row.keys.bytes().enumerate() {
                qwerty_pos.insert(b, (r as f64, c as f64 + row.offset));
            }
        }

        let mut core_exclusion_regexes = Vec::with_capacity(raw.non_prose_exclusions.core.len());
        for pat in &raw.non_prose_exclusions.core {
            let expanded = js_pattern(pat)
                .map_err(|e| format!("Invalid core exclusion regex '{pat}': {e}"))?;
            core_exclusion_regexes.push(
                Regex::new(&expanded)
                    .map_err(|e| format!("Invalid core exclusion regex '{pat}': {e}"))?,
            );
        }
        let mut web_exclusion_regexes = core_exclusion_regexes.clone();
        for pat in &raw.non_prose_exclusions.web_social {
            let expanded = pat.replace("\\s", JS_WHITESPACE);
            web_exclusion_regexes.push(
                Regex::new(&format!("(?i){expanded}"))
                    .map_err(|e| format!("Invalid webSocial exclusion regex '{pat}': {e}"))?,
            );
        }

        let mut vocab_short_words = HashSet::new();
        let mut vocab_short_acronyms = HashMap::new();
        let mut vocab_display_by_lower = HashMap::new();
        let mut vocab_lower = HashSet::new();
        let mut vocab_cased = HashMap::new();
        let mut vocab_cased_exact = HashSet::new();

        for k in vocab.ranked.keys() {
            vocab_lower.insert(k.clone());
        }
        for s in vocab.short_words {
            vocab_short_words.insert(s.clone());
            vocab_lower.insert(s);
        }
        for ac in vocab.short_acronyms {
            let low = ac.to_ascii_lowercase();
            vocab_short_acronyms.insert(low.clone(), ac.clone());
            vocab_display_by_lower.insert(low.clone(), ac.clone());
            if !vocab_lower.contains(&low) {
                vocab_cased.insert(low, ac.clone());
                vocab_cased_exact.insert(ac);
            }
        }
        for list in vocab.words.values() {
            for disp in list {
                let low = disp.to_lowercase();
                vocab_display_by_lower.insert(low.clone(), disp.clone());
                if *disp == low {
                    vocab_lower.insert(low);
                } else {
                    vocab_cased.insert(low, disp.clone());
                    vocab_cased_exact.insert(disp.clone());
                }
            }
        }

        let mut digest_input = Vec::with_capacity(rules_json.len() + vocab_json.len() + 1);
        digest_input.extend_from_slice(rules_json.as_bytes());
        digest_input.push(0);
        digest_input.extend_from_slice(vocab_json.as_bytes());
        let spec_digest = sha256_hex(&digest_input);

        Ok(Self {
            version: raw.version,
            base_dictionary_policy: raw.base_dictionary_policy,
            spec_digest,
            profiles: raw.profiles,
            caps_styles: raw.caps_styles,
            origin_meta: raw.origin_meta,
            origin_groups: raw.origin_groups,
            culture_allcaps: raw.culture_allcaps,
            culture_words: raw.culture_words.into_iter().collect(),
            stopwords: raw.stopwords.into_iter().collect(),
            contractions: raw.contractions,
            contraction_freq_rank,
            common_typos: raw.common_typos,
            non_terminal_abbrevs: raw.non_terminal_abbreviations.into_iter().collect(),
            origin_stem_rules: raw.origin_stem_rules,
            viterbi: raw.viterbi_scoring,
            qwerty_pos,
            core_exclusion_regexes,
            web_exclusion_regexes,
            vocab_ranked: vocab.ranked,
            vocab_short_words,
            vocab_short_acronyms,
            vocab_display_by_lower,
            vocab_excluded: vocab.excluded.into_iter().collect(),
            vocab_editorial: vocab.editorial.into_iter().collect(),
            vocab_extra_typos: vocab.extra_typos.into_iter().collect(),
            vocab_lower,
            vocab_cased,
            vocab_cased_exact,
        })
    }

    #[inline]
    pub fn qwerty_dist(&self, a: u8, b: u8) -> f64 {
        if a == b {
            return 0.0;
        }
        match (self.qwerty_pos.get(&a), self.qwerty_pos.get(&b)) {
            (Some(&(ra, ca)), Some(&(rb, cb))) => {
                let dr = ra - rb;
                let dc = ca - cb;
                (dr * dr + dc * dc).sqrt()
            }
            _ => 3.0,
        }
    }

    pub fn culture_expected_static(&self, lower: &str) -> Option<String> {
        if let Some(ac) = self.culture_allcaps.get(lower) {
            return Some(ac.clone());
        }
        if self.culture_words.contains(lower) {
            return Some(crate::text::title_case(lower));
        }
        if let Some(cased) = self.vocab_cased.get(lower) {
            return Some(cased.clone());
        }
        None
    }

    pub fn origin_stem_candidates(&self, lower: &str) -> Vec<String> {
        let mut out = Vec::with_capacity(8);
        if let Some(stripped) = lower.strip_suffix("'s") {
            if !stripped.is_empty() {
                out.push(stripped.to_string());
            }
        }
        let base = match lower.find('\'') {
            Some(idx) => &lower[..idx],
            None => lower,
        };
        if base != lower && !base.is_empty() {
            out.push(base.to_string());
        }
        for (suf, rep) in &self.origin_stem_rules {
            if let Some(prefix) = base.strip_suffix(suf.as_str()) {
                if prefix.chars().count() > 2 {
                    let mut stem = String::with_capacity(prefix.len() + rep.len());
                    stem.push_str(prefix);
                    stem.push_str(rep);
                    let doubled = rep.is_empty() && {
                        let mut rev = stem.chars().rev();
                        match (rev.next(), rev.next(), rev.next()) {
                            (Some(c1), Some(c2), Some(_)) => c1 == c2,
                            _ => false,
                        }
                    };
                    if doubled {
                        let last_len = stem.chars().next_back().map_or(0, char::len_utf8);
                        let single = stem[..stem.len() - last_len].to_string();
                        out.push(stem);
                        out.push(single);
                    } else {
                        out.push(stem);
                    }
                }
            }
        }
        out
    }
}

/// Pure-Rust SHA-256 (FIPS 180-4) returning lowercase hex, zero external dependencies.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for word in h {
        for b in word.to_be_bytes() {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// JavaScript's `\s` character set in Rust regex syntax (ECMA-262 WhiteSpace + LineTerminator).
pub const JS_WHITESPACE: &str =
    r"\t\n\x0b\x0c\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

/// Translates a spec pattern written for JavaScript `new RegExp(pattern, "gi")` into an exact
/// Rust `regex` pattern: `\s` becomes `JS_WHITESPACE`, ASCII letters expand to `[aA]` (no
/// Unicode `ſ`/`K` folding), and unsupported escapes/ranges fail loudly.
pub fn js_pattern(pattern: &str) -> Result<String, String> {
    let fail = |what: &str| Err(format!("SPEC_PATTERN_NEEDS_SPELLING_OUT {what} in {pattern}"));
    let is_ascii_letter = |c: char| c.is_ascii_alphabetic();
    let other_case = |c: char| {
        if c.is_ascii_uppercase() {
            c.to_ascii_lowercase()
        } else {
            c.to_ascii_uppercase()
        }
    };
    let chars: Vec<char> = pattern.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(pattern.len() + 64);
    let mut in_class = false;
    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        if c == '\\' {
            if i + 1 == n {
                return fail("a trailing backslash");
            }
            let e = chars[i + 1];
            match e {
                's' => {
                    if in_class {
                        out.push_str(JS_WHITESPACE);
                    } else {
                        out.push('[');
                        out.push_str(JS_WHITESPACE);
                        out.push(']');
                    }
                }
                'v' => out.push_str(r"\x0b"),
                'f' => out.push_str(r"\x0c"),
                't' | 'n' | 'r' => {
                    out.push('\\');
                    out.push(e);
                }
                _ if (e as u32) < 128 && e.is_ascii_alphanumeric() => {
                    return fail(&format!("\\{e}"));
                }
                _ => {
                    out.push('\\');
                    out.push(e);
                }
            }
            i += 2;
            continue;
        }
        if (c as u32) >= 128 && c.is_alphabetic() {
            return fail(&format!("'{c}'"));
        }
        if in_class {
            let ranged = i + 2 < n && chars[i + 1] == '-' && chars[i + 2] != ']';
            if c == ']' {
                in_class = false;
                out.push(c);
            } else if ranged && (is_ascii_letter(c) || is_ascii_letter(chars[i + 2])) {
                let hi = chars[i + 2];
                if !(is_ascii_letter(c)
                    && is_ascii_letter(hi)
                    && c.is_ascii_uppercase() == hi.is_ascii_uppercase()
                    && c <= hi)
                {
                    return fail(&format!("the range {c}-{hi}"));
                }
                out.push(c);
                out.push('-');
                out.push(hi);
                out.push(other_case(c));
                out.push('-');
                out.push(other_case(hi));
                i += 3;
                continue;
            } else if is_ascii_letter(c) {
                out.push(c);
                out.push(other_case(c));
            } else {
                out.push(c);
            }
        } else if c == '[' {
            in_class = true;
            out.push(c);
        } else if c == '('
            && i + 1 < n
            && chars[i + 1] == '?'
            && !(i + 2 < n && chars[i + 2] == ':')
        {
            return fail("a named or flagged group");
        } else if is_ascii_letter(c) {
            out.push('[');
            out.push(c);
            out.push(other_case(c));
            out.push(']');
        } else {
            out.push(c);
        }
        i += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{js_pattern, sha256_hex, McPheeSpec, JS_WHITESPACE};

    #[test]
    fn sha256_matches_fips_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn origin_stem_candidates_never_panics_on_repeated_utf8_bytes() {
        let spec = McPheeSpec::load_default();
        // '丸' = E4 B8 B8, '\u{1000}' = E1 80 80 (repeated trailing continuation bytes)
        let _ = spec.origin_stem_candidates("丸ing");
        let _ = spec.origin_stem_candidates("丸丸丸ing");
        let _ = spec.origin_stem_candidates("ab1\u{1000}s");
        assert!(spec.origin_stem_candidates("running").contains(&"run".to_string()));
        assert!(spec.origin_stem_candidates("丸丸丸ing").contains(&"丸丸".to_string()));
    }

    #[test]
    fn a_link_ends_at_each_js_space_and_not_non_js_spaces() {
        let spec = McPheeSpec::default_spec();
        for space in [' ', '\t', '\u{000b}', '\u{00a0}', '\u{2009}', '\u{2028}', '\u{3000}', '\u{feff}'] {
            let s = format!("see https://x.example/a{space}now");
            let ranges = spec.core_exclusion_byte_ranges(&s);
            assert_eq!(ranges.len(), 1, "space U+{:04X}", space as u32);
            assert_eq!(&s[ranges[0].0..ranges[0].1], "https://x.example/a");
        }
        for other in ['\u{001c}', '\u{0085}', '\u{200b}'] {
            let s = format!("see https://x.example/a{other}now");
            let ranges = spec.core_exclusion_byte_ranges(&s);
            assert_eq!(ranges.len(), 1, "other U+{:04X}", other as u32);
            assert_eq!(&s[ranges[0].0..ranges[0].1], format!("https://x.example/a{other}now"));
        }
    }

    #[test]
    fn ascii_case_matching_does_not_fold_non_ascii_letters() {
        let spec = McPheeSpec::default_spec();
        let s1 = "see HTTPS://X.example/a now";
        let r1 = spec.core_exclusion_byte_ranges(s1);
        assert_eq!(&s1[r1[0].0..r1[0].1], "HTTPS://X.example/a");
        let s2 = "mail a@b.Co ok";
        let r2 = spec.core_exclusion_byte_ranges(s2);
        assert_eq!(&s2[r2[0].0..r2[0].1], "a@b.Co");
        assert!(spec.core_exclusion_byte_ranges("see http\u{017f}://x.example/a now").is_empty());
        assert!(spec.core_exclusion_byte_ranges("mail a@b.\u{212a}o ok").is_empty());
    }

    #[test]
    fn js_pattern_expands_or_fails_loudly() {
        assert_eq!(js_pattern(r"[^\s<>()]").unwrap(), format!("[^{JS_WHITESPACE}<>()]"));
        assert_eq!(js_pattern(r"a\sb").unwrap(), format!("[aA][{JS_WHITESPACE}][bB]"));
        assert_eq!(js_pattern("[A-Z0-9.-]").unwrap(), "[A-Za-z0-9.-]");
        assert_eq!(js_pattern(r"\v\.").unwrap(), r"\x0b\.");
        for pat in [r"[@#][\w']+", r"\d", "[0-z]", "\u{00e9}", "(?<n>a)", "(?i)a"] {
            assert!(js_pattern(pat).is_err(), "expected failure for {pat}");
        }
    }
}
