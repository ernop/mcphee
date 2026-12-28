use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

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
}

#[derive(Debug, Clone)]
pub struct McPheeSpec {
    pub version: String,
    pub profiles: HashMap<String, ProfileRules>,
    pub caps_styles: Vec<CapsStyleDef>,
    pub origin_meta: HashMap<String, OriginMeta>,
    pub origin_groups: Vec<OriginGroupDef>,
    pub culture_allcaps: HashMap<String, String>,
    pub culture_words: HashSet<String>,
    pub stopwords: HashSet<String>,
    pub contraction_freq_rank: HashMap<String, u32>,
    pub common_typos: HashMap<String, String>,
    pub non_terminal_abbrevs: HashSet<String>,
    pub origin_stem_rules: Vec<(String, String)>,
    pub viterbi: ViterbiScoring,
    pub qwerty_pos: HashMap<u8, (f64, f64)>,
    pub core_exclusion_regexes: Vec<Regex>,
    pub web_exclusion_regexes: Vec<Regex>,
    pub vocab_lower: HashSet<String>,
    pub vocab_cased: HashMap<String, String>,
    pub vocab_cased_exact: HashSet<String>,
}

impl McPheeSpec {
    pub fn load_default() -> Self {
        Self::from_json(DEFAULT_RULES_JSON, DEFAULT_VOCABULARY_JSON)
            .expect("embedded spec/rules.json and spec/vocabulary.json must be valid")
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
            core_exclusion_regexes.push(
                Regex::new(&format!("(?i){pat}"))
                    .map_err(|e| format!("Invalid core exclusion regex '{pat}': {e}"))?,
            );
        }
        let mut web_exclusion_regexes = core_exclusion_regexes.clone();
        for pat in &raw.non_prose_exclusions.web_social {
            web_exclusion_regexes.push(
                Regex::new(&format!("(?i){pat}"))
                    .map_err(|e| format!("Invalid webSocial exclusion regex '{pat}': {e}"))?,
            );
        }

        let mut vocab_lower = HashSet::new();
        let mut vocab_cased = HashMap::new();
        let mut vocab_cased_exact = HashSet::new();

        for k in vocab.ranked.keys() {
            vocab_lower.insert(k.clone());
        }
        for s in vocab.short_words {
            vocab_lower.insert(s);
        }
        for ac in vocab.short_acronyms {
            let low = ac.to_ascii_lowercase();
            if !vocab_lower.contains(&low) {
                vocab_cased.insert(low, ac.clone());
                vocab_cased_exact.insert(ac);
            }
        }
        for list in vocab.words.values() {
            for disp in list {
                let low = disp.to_lowercase();
                if *disp == low {
                    vocab_lower.insert(low);
                } else {
                    vocab_cased.insert(low, disp.clone());
                    vocab_cased_exact.insert(disp.clone());
                }
            }
        }

        Ok(Self {
            version: raw.version,
            profiles: raw.profiles,
            caps_styles: raw.caps_styles,
            origin_meta: raw.origin_meta,
            origin_groups: raw.origin_groups,
            culture_allcaps: raw.culture_allcaps,
            culture_words: raw.culture_words.into_iter().collect(),
            stopwords: raw.stopwords.into_iter().collect(),
            contraction_freq_rank,
            common_typos: raw.common_typos,
            non_terminal_abbrevs: raw.non_terminal_abbreviations.into_iter().collect(),
            origin_stem_rules: raw.origin_stem_rules,
            viterbi: raw.viterbi_scoring,
            qwerty_pos,
            core_exclusion_regexes,
            web_exclusion_regexes,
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
            if base.len() > suf.len() + 2 && base.ends_with(suf.as_str()) {
                let prefix = &base[..base.len() - suf.len()];
                let mut stem = String::with_capacity(prefix.len() + rep.len());
                stem.push_str(prefix);
                stem.push_str(rep);
                let doubled = rep.is_empty() && stem.len() >= 3 && {
                    let b = stem.as_bytes();
                    b[b.len() - 1] == b[b.len() - 2]
                };
                if doubled {
                    let single = stem[..stem.len() - 1].to_string();
                    out.push(stem);
                    out.push(single);
                } else {
                    out.push(stem);
                }
            }
        }
        out
    }
}
