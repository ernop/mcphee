use crate::bigrams::{BigramTable, FreqTable};
use crate::caps::{
    apply_caps_changes_u16, build_caps_report, caps_changes_u16, caps_departures_bytes,
    caps_start_case, caps_style, obs_to_dto, observe_caps_bytes, strict_sentence_starts_bytes,
    CapsChange, CapsObservationsDto, CapsReport,
};
use crate::hunspell::{HunspellDict, MAX_SUGGEST_LEN};
use crate::origins::{build_origin_report, OriginMark, OriginReport, OriginsData};
use crate::repetition::{
    build_concordance, build_repetition_report, find_phrase_repetition_issues,
    find_word_repetition_issues, ConcordanceResult, RepetitionReport, TokenWord,
};
use crate::spec::{McPheeSpec, OriginMeta};
#[cfg(feature = "android-api")]
use crate::style::KIND_STYLE_CONSISTENCY;
use crate::style::{
    is_plain_standard_token, validate_personal_style, PersonalFormIndex, PersonalStyleBundle,
    ProtectedFormSpan, StyleValidationResult, KIND_STYLE_PREFERENCE,
};
use crate::text::{
    classify_space_run, correction_style, edit_distance, is_ascii_word, is_lower_ascii_word,
    is_range_excluded, is_stray_single_letter, is_title_case, is_valid_single_suggestion,
    merge_ranges, norm_word, normalize_plain, plural_key, polish_pronoun_i, pronoun_i_form,
    repeat_key, shared_prefix_suffix_len, spelling_key, terminal_punct_re, title_case, token_re,
    with_first_capital, word_at_caret_bytes, word_re, PLACEHOLDER_CHARS,
};
use crate::thesaurus::{
    parse_json_block_from_llm_text, SynonymGroup, SynonymLookupResult, ThesaurusData, WordAncestry,
};
use crate::utf16::SpanMapper;
use crate::viterbi::{channel_cost, style_phrase_rewrite, ContextualRankResult, ViterbiHypothesis};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const RAREST_PAIR_BITS: f64 = 14.5;
const LONE_LETTER_BITS: f64 = 5.0;

const ID_CONTRACTION_NEXT_VERBS: &[&str] = &[
    "love", "like", "rather", "prefer", "be", "have", "say", "go", "do", "want", "need", "never",
    "hate", "give", "take", "think", "probably", "definitely", "get", "make", "try", "ask", "tell",
    "know", "guess", "assume", "expect", "agree", "recommend", "suggest", "bet", "hope",
    "appreciate", "enjoy",
];

const ID_LITERAL_PREV_WORDS: &[&str] = &[
    "user", "photo", "student", "state", "valid", "fake", "your", "my", "his", "her", "their",
    "the", "a", "an", "government", "driver", "member", "account", "device", "session", "order",
    "ticket", "issue", "item", "field", "client",
];

#[cfg(feature = "android-api")]
const TINY_SPLIT_FILLERS: &[&str] = &["er", "eh", "oh", "ah", "um", "hm", "mm", "uh"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckerCatalogItem {
    pub id: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dict_id: Option<String>,
    pub rule: String,
    pub label: String,
    pub enabled: bool,
    pub order: i32,
    pub params: HashMap<String, f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckerOverride {
    pub enabled: Option<bool>,
    pub order: Option<i32>,
    #[serde(default)]
    pub params: HashMap<String, f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeOpts {
    pub profile: Option<String>,
    #[serde(default)]
    pub rules: HashMap<String, bool>,
    #[serde(default)]
    pub checkers: HashMap<String, CheckerOverride>,
    pub caret: Option<usize>,
    pub include_fixes: Option<bool>,
    /// Explicit UTF-16 excluded ranges (e.g. from JS custom regex or function).
    pub exclude_ranges: Option<Vec<[usize; 2]>>,
    /// Built-in exclusion mode when `exclude_ranges` is None: `"none"`, `"core"`, or `"web"`.
    pub exclude_mode: Option<String>,
    pub echo_window_words: Option<usize>,
    pub echo_common_rank: Option<u32>,
    pub obscure_rank: Option<u32>,
    pub force: Option<bool>,
    pub origin_groups: Option<Vec<String>>,
    /// Enables Harper grammar linting (when built with `--features harper`).
    pub enable_harper: Option<bool>,
    /// Enables contextual lone `s -> a` and `id -> I'd` checks (default true when bigrams loaded).
    pub enable_contextual_rules: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanFix {
    pub start: usize,
    pub end: usize,
    pub to: String,
    pub automatic: bool,
    #[serde(default)]
    pub viterbi: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebIssueDto {
    pub kind: String,
    pub value: String,
    pub start: usize,
    pub end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classification: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collapse_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_fix: Option<SpanFix>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_fix: Option<SpanFix>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_suggestions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub norm: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrase_words: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEdit {
    pub start: usize,
    pub end: usize,
    pub to: String,
    #[serde(default)]
    pub spacing: bool,
    #[serde(default)]
    pub viterbi: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordChangeDto {
    pub from: String,
    pub to: String,
    pub offset: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFixResult {
    pub text: String,
    pub word_changes: Vec<WordChangeDto>,
    pub space_runs: usize,
    pub edits: Vec<PlannedEdit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grammar_failure: Option<String>,
}

// ---------- Android-shaped grouped analysis DTOs ----------

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidFix {
    pub start: usize,
    pub end: usize,
    pub to: String,
    pub automatic: bool,
    pub viterbi: bool,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidSpan {
    pub start: usize,
    pub end: usize,
    pub value: String,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidIssue {
    pub id: String,
    pub kind: String,
    pub classification: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub norm: Option<String>,
    pub start: usize,
    pub end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_fix: Option<AndroidFix>,
    pub suggestions: Vec<AndroidFix>,
    pub occurrences: Vec<AndroidSpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrase_words: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub count: usize,
    pub section_order: i32,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidIssueCounts {
    pub misspelled: usize,
    pub grammar: usize,
    pub style: usize,
    pub unknown: usize,
    pub culture: usize,
    pub doublespace: usize,
    pub echo: usize,
    pub obscure: usize,
    pub caps: usize,
    pub punctuation: usize,
    pub capitalization: usize,
    pub other: usize,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidAnalysis {
    pub issues: Vec<AndroidIssue>,
    pub caps: CapsReport,
    pub counts: AndroidIssueCounts,
    pub word_count: usize,
    pub grammar_failure: Option<String>,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidBackwardFix {
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_id: Option<String>,
    pub start: usize,
    pub end: usize,
    pub from: String,
    pub to: String,
    pub automatic: bool,
    pub viterbi: bool,
    pub source: String,
    pub alternatives: Vec<AndroidFix>,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidImeCheck {
    pub analysis: AndroidAnalysis,
    pub backward_fix: AndroidBackwardFix,
}

#[cfg(feature = "android-api")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidLocalFixPlan {
    pub text: String,
    pub edits: Vec<AndroidFix>,
    pub word_change_count: usize,
    pub space_runs: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grammar_failure: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetEntry {
    pub trigger: String,
    pub expansion: String,
    #[serde(default = "default_true")]
    pub is_private: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone)]
struct SplitCand {
    text: String,
    parts: Vec<String>,
    cost: f64,
    dist: usize,
    via_bottom_key: bool,
}

#[derive(Debug, Clone)]
struct RawFixByte {
    start: usize,
    end: usize,
    to: String,
    automatic: bool,
    viterbi: bool,
    source: &'static str,
    from: Option<String>,
}

#[derive(Debug, Clone)]
struct RawIssueByte {
    kind: String,
    value: String,
    start: usize,
    end: usize,
    classification: String,
    expected: Option<String>,
    collapse_to: Option<String>,
    region_fix: Option<RawFixByte>,
    context_fix: Option<RawFixByte>,
    context_suggestions: Option<Vec<String>>,
    norm: Option<String>,
    distance: Option<usize>,
    phrase_words: Option<usize>,
    count: Option<usize>,
    caps_kind: Option<String>,
    rule_id: Option<String>,
    automatic: Option<bool>,
    message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RulesMap {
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

pub struct McPheeEngine {
    pub spec: McPheeSpec,
    pub primary_dict: Option<Arc<HunspellDict>>,
    pub dict_2026: Option<Arc<HunspellDict>>,
    pub freq: Option<Arc<FreqTable>>,
    pub bigrams: Option<Arc<BigramTable>>,
    pub common_names_exact: HashSet<String>,
    pub common_names_by_lower: HashMap<String, String>,
    pub origins: Option<OriginsData>,
    pub thesaurus: Option<ThesaurusData>,

    pub default_profile: String,
    pub default_rule_overrides: HashMap<String, bool>,
    pub default_checker_overrides: HashMap<String, CheckerOverride>,
    pub echo_window_words: usize,
    pub echo_common_rank: u32,
    pub obscure_rank: u32,

    pub autofix_map: HashMap<String, String>,
    pub personal_typos: HashMap<String, String>,
    pub custom_words: HashSet<String>,
    pub custom_display: HashMap<String, String>,
    pub contact_display: HashMap<String, String>,
    pub contact_by_letters: HashMap<String, String>,
    pub extra_words: HashSet<String>,
    pub culture_words: HashSet<String>,
    pub ignored_words: HashSet<String>,
    pub not_rare_words: HashSet<String>,
    pub repeat_exempt_words: HashSet<String>,
    pub ignored_repeats: HashSet<String>,
    pub ignored_origin_suggestions: HashSet<String>,
    pub snippets: Vec<SnippetEntry>,
    pub personal_style: PersonalStyleBundle,
    pub personal_form_index: PersonalFormIndex,
}

impl Default for McPheeEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl McPheeEngine {
    pub fn new() -> Self {
        let spec = McPheeSpec::load_default();
        let autofix_map = spec.common_typos.clone();
        let personal_style = PersonalStyleBundle::default();
        let personal_form_index = PersonalFormIndex::from_bundle(&personal_style, &HashSet::new());
        Self {
            spec,
            primary_dict: None,
            dict_2026: None,
            freq: None,
            bigrams: None,
            common_names_exact: HashSet::new(),
            common_names_by_lower: HashMap::new(),
            origins: None,
            thesaurus: None,
            default_profile: "standard".to_string(),
            default_rule_overrides: HashMap::new(),
            default_checker_overrides: HashMap::new(),
            echo_window_words: 50,
            echo_common_rank: 2000,
            obscure_rank: 10000,
            autofix_map,
            personal_typos: HashMap::new(),
            custom_words: HashSet::new(),
            custom_display: HashMap::new(),
            contact_display: HashMap::new(),
            contact_by_letters: HashMap::new(),
            extra_words: HashSet::new(),
            culture_words: HashSet::new(),
            ignored_words: HashSet::new(),
            not_rare_words: HashSet::new(),
            repeat_exempt_words: HashSet::new(),
            ignored_repeats: HashSet::new(),
            ignored_origin_suggestions: HashSet::new(),
            snippets: Vec::new(),
            personal_style,
            personal_form_index,
        }
    }

    pub fn load_primary_dict_bytes(&mut self, aff: &[u8], dic: &[u8]) -> Result<usize, String> {
        let dict = HunspellDict::parse_bytes("primary", aff, dic)?;
        let count = dict.exact_count();
        self.primary_dict = Some(Arc::new(dict));
        Ok(count)
    }

    pub fn load_dict_2026_bytes(&mut self, aff: &[u8], dic: &[u8]) -> Result<usize, String> {
        let dict = HunspellDict::parse_bytes("y2026", aff, dic)?;
        let count = dict.exact_count();
        self.dict_2026 = Some(Arc::new(dict));
        Ok(count)
    }

    pub fn set_primary_dict(&mut self, dict: Arc<HunspellDict>) {
        self.primary_dict = Some(dict);
    }

    pub fn set_dict_2026(&mut self, dict: Arc<HunspellDict>) {
        self.dict_2026 = Some(dict);
    }

    pub fn set_freq(&mut self, freq: Arc<FreqTable>) {
        self.freq = Some(freq);
    }

    pub fn set_bigrams(&mut self, bigrams: Arc<BigramTable>) {
        self.bigrams = Some(bigrams);
    }

    pub fn load_freq_text(&mut self, text: &str) {
        self.freq = Some(Arc::new(FreqTable::parse(text)));
    }

    pub fn load_bigrams_text(&mut self, text: &str) {
        self.bigrams = Some(Arc::new(BigramTable::parse(text)));
    }

    pub fn load_names_slice(&mut self, names: &[String]) {
        self.common_names_exact.clear();
        self.common_names_by_lower.clear();
        for s in names {
            let s = s.trim();
            if s.is_empty() || s.starts_with('#') {
                continue;
            }
            self.common_names_exact.insert(s.to_string());
            let low = spelling_key(s);
            self.common_names_by_lower
                .entry(low)
                .or_insert_with(|| s.to_string());
        }
    }

    pub fn load_names_text(&mut self, text: &str) {
        self.common_names_exact.clear();
        self.common_names_by_lower.clear();
        for raw_line in text.lines() {
            let s = raw_line.trim();
            if s.is_empty() || s.starts_with('#') {
                continue;
            }
            self.common_names_exact.insert(s.to_string());
            let low = spelling_key(s);
            self.common_names_by_lower
                .entry(low)
                .or_insert_with(|| s.to_string());
        }
    }

    pub fn load_origins_text(&mut self, text: &str) {
        self.origins = Some(OriginsData::parse(text, &self.spec));
    }

    pub fn load_thesaurus_text(&mut self, text: &str) {
        self.thesaurus = Some(ThesaurusData::parse(text));
    }

    pub fn rebuild_personal_form_index(&mut self) {
        self.personal_form_index =
            PersonalFormIndex::from_bundle(&self.personal_style, &self.custom_words);
    }

    pub fn set_personal_style(&mut self, bundle: PersonalStyleBundle) -> Result<(), String> {
        let check = validate_personal_style(&bundle);
        if !check.valid {
            let msg = check
                .errors
                .iter()
                .map(|e| format!("{}: {}", e.code, e.message))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("PERSONAL_STYLE_INVALID: {msg}"));
        }
        self.personal_style = bundle;
        self.rebuild_personal_form_index();
        Ok(())
    }

    pub fn set_custom_forms(&mut self, custom_forms: &[String]) {
        self.custom_display.clear();
        for raw in custom_forms {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = spelling_key(trimmed);
            self.custom_display
                .entry(key)
                .or_insert_with(|| trimmed.to_string());
        }
        // Remove any contact display entries superseded by explicit custom forms.
        self.contact_display
            .retain(|k, _| !self.custom_display.contains_key(k));
    }

    pub fn set_contact_forms(&mut self, contact_forms: &[String]) {
        self.contact_display.clear();
        self.contact_by_letters.clear();
        for raw in contact_forms {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = spelling_key(trimmed);
            if self.custom_display.contains_key(&key) || self.ignored_words.contains(&key) {
                continue;
            }
            let letters: String = key.chars().filter(|c| c.is_ascii_alphabetic()).collect();
            if letters.len() < 2 {
                continue;
            }
            self.contact_display
                .entry(key)
                .or_insert_with(|| trimmed.to_string());
            self.contact_by_letters
                .entry(letters)
                .or_insert_with(|| trimmed.to_string());
        }
    }

    pub fn set_user_forms(&mut self, custom_forms: &[String], contact_forms: &[String]) {
        self.set_custom_forms(custom_forms);
        self.set_contact_forms(contact_forms);
    }

    // ---------- Checker catalog & resolution ----------

    pub fn available_checkers(&self) -> Vec<CheckerCatalogItem> {
        let mut list = Vec::with_capacity(12);
        if self.dict_2026.is_some() {
            list.push(CheckerCatalogItem {
                id: "spell2026".into(),
                kind: "spell".into(),
                dict_id: Some("y2026".into()),
                rule: "misspelled".into(),
                label: "misspellings, 2026 dictionary (pink)".into(),
                enabled: true,
                order: 0,
                params: HashMap::new(),
            });
        }
        if self.primary_dict.is_some() {
            list.push(CheckerCatalogItem {
                id: "spell".into(),
                kind: "spell".into(),
                dict_id: Some("primary".into()),
                rule: "misspelled".into(),
                label: "misspellings (pink)".into(),
                enabled: true,
                order: 1,
                params: HashMap::new(),
            });
        }
        #[cfg(feature = "harper")]
        list.push(CheckerCatalogItem {
            id: "harper".into(),
            kind: "grammar".into(),
            dict_id: None,
            rule: "grammar".into(),
            label: "English grammar (Harper)".into(),
            enabled: true,
            order: 1,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "unknown".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "unknown".into(),
            label: "unknown words (blue)".into(),
            enabled: true,
            order: 2,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "culture".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "culture".into(),
            label: "lowercase nation/group names (teal)".into(),
            enabled: true,
            order: 3,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "echo".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "echo".into(),
            label: "same word or phrase nearby (lavender)".into(),
            enabled: true,
            order: 4,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "obscureRepeat".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "obscureRepeat".into(),
            label: "rare word reused (green)".into(),
            enabled: true,
            order: 5,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "sentenceCapitalization".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "sentenceCapitalization".into(),
            label: "sentence capitalization (orange)".into(),
            enabled: false,
            order: 6,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "terminalPunctuation".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "terminalPunctuation".into(),
            label: "terminal punctuation".into(),
            enabled: false,
            order: 7,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "caps".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "caps".into(),
            label: "caps consistency (khaki)".into(),
            enabled: true,
            order: 8,
            params: HashMap::new(),
        });
        list.push(CheckerCatalogItem {
            id: "doublespace".into(),
            kind: "flag".into(),
            dict_id: None,
            rule: "doublespace".into(),
            label: "extra spaces (yellow)".into(),
            enabled: true,
            order: 9,
            params: HashMap::new(),
        });
        if self.origins.is_some() {
            list.push(CheckerCatalogItem {
                id: "origin".into(),
                kind: "overlay".into(),
                dict_id: None,
                rule: "origin".into(),
                label: "word origins overlay".into(),
                enabled: false,
                order: 10,
                params: HashMap::new(),
            });
        }
        list
    }

    pub fn resolve_checkers(&self, opts: &AnalyzeOpts) -> Result<Vec<CheckerCatalogItem>, String> {
        let profile_name = match &opts.profile {
            Some(p) => {
                if !self.spec.profiles.contains_key(p) {
                    return Err(format!("McPhee: unknown profile '{p}'"));
                }
                p.as_str()
            }
            None => self.default_profile.as_str(),
        };
        let prof = self
            .spec
            .profiles
            .get(profile_name)
            .or_else(|| self.spec.profiles.get("standard"))
            .ok_or_else(|| "McPhee: missing standard profile".to_string())?;

        let has_2026 = self.dict_2026.is_some();

        let mut merged_overrides: HashMap<String, CheckerOverride> =
            self.default_checker_overrides.clone();
        for (id, call_over) in &opts.checkers {
            let entry = merged_overrides.entry(id.clone()).or_default();
            if call_over.enabled.is_some() {
                entry.enabled = call_over.enabled;
            }
            if call_over.order.is_some() {
                entry.order = call_over.order;
            }
            for (pk, &pv) in &call_over.params {
                entry.params.insert(pk.clone(), pv);
            }
        }

        let rule_overrides: HashMap<String, bool> = if opts.profile.is_some() {
            opts.rules.clone()
        } else {
            let mut m = self.default_rule_overrides.clone();
            m.extend(opts.rules.iter().map(|(k, &v)| (k.clone(), v)));
            m
        };

        let mut out = self.available_checkers();
        for c in &mut out {
            let mut enabled = match c.rule.as_str() {
                "misspelled" => prof.misspelled,
                "unknown" => prof.unknown,
                "culture" => prof.culture,
                "echo" => prof.echo,
                "obscureRepeat" => prof.obscure_repeat,
                "sentenceCapitalization" => prof.sentence_capitalization,
                "terminalPunctuation" => prof.terminal_punctuation,
                "caps" => prof.caps,
                "doublespace" => prof.doublespace,
                "origin" => prof.origin,
                "grammar" => true,
                _ => false,
            };
            if c.id == "spell" && has_2026 {
                enabled = false;
            }
            if let Some(&rv) = rule_overrides.get(&c.rule) {
                enabled = if c.kind == "spell" {
                    enabled && rv
                } else {
                    rv
                };
            }
            let over = merged_overrides.get(&c.id);
            if let Some(Some(en)) = over.map(|o| o.enabled) {
                enabled = en;
            }
            if let Some(Some(ord)) = over.map(|o| o.order) {
                c.order = ord;
            }
            c.enabled = enabled;

            if c.id == "echo" {
                let win = over
                    .and_then(|o| o.params.get("echoWindowWords").copied())
                    .or_else(|| opts.echo_window_words.map(|v| v as f64))
                    .unwrap_or(self.echo_window_words as f64);
                let common = over
                    .and_then(|o| o.params.get("echoCommonRank").copied())
                    .or_else(|| opts.echo_common_rank.map(|v| v as f64))
                    .unwrap_or(self.echo_common_rank as f64);
                c.params.insert("echoWindowWords".into(), win);
                c.params.insert("echoCommonRank".into(), common);
            } else if c.id == "obscureRepeat" {
                let obs = over
                    .and_then(|o| o.params.get("obscureRank").copied())
                    .or_else(|| opts.obscure_rank.map(|v| v as f64))
                    .unwrap_or(self.obscure_rank as f64);
                c.params.insert("obscureRank".into(), obs);
            }
        }

        out.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    pub fn rules_from_checkers(checkers: &[CheckerCatalogItem]) -> RulesMap {
        let mut rules = RulesMap {
            misspelled: false,
            unknown: false,
            doublespace: false,
            sentence_capitalization: false,
            terminal_punctuation: false,
            echo: false,
            obscure_repeat: false,
            culture: false,
            caps: false,
            origin: false,
        };
        for c in checkers {
            match c.rule.as_str() {
                "misspelled" => rules.misspelled = rules.misspelled || c.enabled,
                "unknown" => rules.unknown = c.enabled,
                "doublespace" => rules.doublespace = c.enabled,
                "sentenceCapitalization" => rules.sentence_capitalization = c.enabled,
                "terminalPunctuation" => rules.terminal_punctuation = c.enabled,
                "echo" => rules.echo = c.enabled,
                "obscureRepeat" => rules.obscure_repeat = c.enabled,
                "culture" => rules.culture = c.enabled,
                "caps" => rules.caps = c.enabled,
                "origin" => rules.origin = c.enabled,
                _ => {}
            }
        }
        rules
    }

    pub fn section_rank(&self, opts: &AnalyzeOpts) -> Result<HashMap<String, i32>, String> {
        let resolved = self.resolve_checkers(opts)?;
        let key_for = |rule: &str| -> &'static str {
            match rule {
                "obscureRepeat" => "obscure",
                "sentenceCapitalization" => "capitalization",
                "terminalPunctuation" => "punctuation",
                "misspelled" => "misspelled",
                "unknown" => "unknown",
                "culture" => "culture",
                "echo" => "echo",
                "caps" => "caps",
                "doublespace" => "doublespace",
                "origin" => "origin",
                _ => "other",
            }
        };
        let mut rank: HashMap<String, i32> = HashMap::new();
        for c in &resolved {
            if !c.enabled {
                continue;
            }
            rank.entry(key_for(&c.rule).to_string()).or_insert(c.order);
        }
        for c in &resolved {
            rank.entry(key_for(&c.rule).to_string()).or_insert(c.order);
        }
        Ok(rank)
    }

    fn spell_dicts_of<'a>(&'a self, checkers: &[CheckerCatalogItem]) -> Vec<&'a HunspellDict> {
        let mut dicts = Vec::with_capacity(2);
        for c in checkers {
            if c.kind == "spell" && c.enabled {
                match c.dict_id.as_deref() {
                    Some("y2026") => {
                        if let Some(d) = &self.dict_2026 {
                            dicts.push(d.as_ref());
                        }
                    }
                    Some("primary") => {
                        if let Some(d) = &self.primary_dict {
                            dicts.push(d.as_ref());
                        }
                    }
                    _ => {}
                }
            }
        }
        dicts
    }

    fn dicts_for_opts<'a>(&'a self, opts: Option<&AnalyzeOpts>) -> Result<Vec<&'a HunspellDict>, String> {
        let checkers = match opts {
            Some(o) => self.resolve_checkers(o)?,
            None => self.resolve_checkers(&AnalyzeOpts::default())?,
        };
        Ok(self.spell_dicts_of(&checkers))
    }

    // ---------- Dictionary & word classification ----------

    #[inline]
    fn is_custom_or_extra(&self, lower: &str) -> bool {
        self.custom_words.contains(lower)
            || self.extra_words.contains(lower)
            || self.personal_form_index.custom_word_keys.contains(lower)
    }

    #[inline]
    fn is_no_suggest_candidate(&self, cand: &str, dicts: &[&HunspellDict]) -> bool {
        cand.split_whitespace().any(|part| {
            let low = spelling_key(part);
            dicts.iter().any(|d| d.is_no_suggest_lower(&low))
        })
    }

    fn dict_has_inner(&self, word: &str, dicts: &[&HunspellDict]) -> bool {
        if self.spec.vocab_lower.contains(word) || self.spec.vocab_cased_exact.contains(word) {
            return true;
        }
        if self.common_names_exact.contains(word) {
            return true;
        }
        dicts.iter().any(|d| d.contains(word))
    }

    pub fn dict_has(&self, word: &str, opts: Option<&AnalyzeOpts>) -> Result<bool, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(self.dict_has_inner(word, &dicts))
    }

    fn lookup_autofix(&self, lower: &str) -> Option<(&str, &'static str)> {
        if let Some(v) = self.personal_typos.get(lower) {
            return Some((v.as_str(), "personal_typo"));
        }
        if let Some(v) = self.personal_form_index.bundle_typos.get(lower) {
            return Some((v.as_str(), "personal_typo"));
        }
        if let Some(v) = self.autofix_map.get(lower) {
            return Some((v.as_str(), "common_typo"));
        }
        None
    }

    fn classify_inner(&self, word: &str, dicts: &[&HunspellDict]) -> &'static str {
        if word.chars().count() <= 1 || word.chars().any(|c| c.is_numeric() || c == '_') {
            return "ok";
        }
        let lower = spelling_key(word);
        if self.is_custom_or_extra(&lower) {
            return "ok";
        }
        if (self.personal_typos.contains_key(&lower)
            || self.personal_form_index.bundle_typos.contains_key(&lower))
            && (word == word.to_lowercase() || is_title_case(word))
        {
            return "misspelled";
        }
        let plain = normalize_plain(word);
        if self.dict_has_inner(&plain, dicts) || self.dict_has_inner(&lower, dicts) {
            return "ok";
        }
        if !is_ascii_word(word) {
            return "unknown";
        }
        if is_title_case(word) && self.lookup_autofix(&lower).is_some() {
            return "misspelled";
        }
        if word != word.to_lowercase() {
            return "unknown";
        }
        if self.spec.vocab_cased.contains_key(&lower) {
            return "unknown";
        }
        if lower.len() >= 3
            && (self.dict_has_inner(&title_case(&plain), dicts)
                || self.common_names_by_lower.contains_key(&lower))
        {
            return "unknown";
        }
        "misspelled"
    }

    pub fn classify(&self, word: &str, opts: Option<&AnalyzeOpts>) -> Result<&'static str, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(self.classify_inner(word, &dicts))
    }

    fn token_ok_inner(&self, word: &str, dicts: &[&HunspellDict]) -> bool {
        if word.is_empty() {
            return false;
        }
        let lower = spelling_key(word);
        if lower.len() == 1 {
            return lower == "a" || lower == "i";
        }
        if !is_ascii_word(word) {
            return false;
        }
        if self.is_custom_or_extra(&lower) {
            return true;
        }
        let plain = normalize_plain(word);
        if self.dict_has_inner(&plain, dicts) || self.dict_has_inner(&lower, dicts) {
            return true;
        }
        if let Some(pi) = pronoun_i_form(&lower) {
            if self.dict_has_inner(&pi, dicts) {
                return true;
            }
        }
        false
    }

    pub fn token_ok(&self, word: &str, opts: Option<&AnalyzeOpts>) -> Result<bool, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(self.token_ok_inner(word, &dicts))
    }

    // ---------- Frequency & LM scoring ----------

    /// Truthful corpus/morphological frequency rank (`None` if unranked or freq table missing).
    pub fn rank_of(&self, norm: &str) -> Option<u32> {
        let freq = self.freq.as_ref()?;
        let mut r = freq.get(norm);
        if r.is_none() {
            r = freq.get(&plural_key(norm));
        }
        if r.is_none() && norm.contains('\'') {
            r = freq.get(&norm.replace('\'', ""));
        }
        if r.is_none() || r.unwrap_or(u32::MAX) > self.obscure_rank {
            for stem in self.spec.origin_stem_candidates(norm) {
                if let Some(sr) = freq.get(&stem) {
                    if sr > 0 {
                        let scaled = ((sr as f64) * 2.5).round() as u32;
                        if r.map_or(true, |cur| scaled < cur) {
                            r = Some(scaled);
                        }
                    }
                }
            }
        }
        r
    }

    fn word_freq_cost(&self, lower: &str) -> f64 {
        if lower == "a" || lower == "i" {
            return 4.0_f64.ln();
        }
        let mut r: Option<u32> = None;
        if let Some(freq) = &self.freq {
            r = freq.get(lower);
            if lower.contains('\'') {
                if let Some(&cr) = self.spec.contraction_freq_rank.get(lower) {
                    if r.map_or(true, |cur| cr < cur) {
                        r = Some(cr);
                    }
                }
                if r.is_none() {
                    r = freq.get(&lower.replace('\'', ""));
                }
            }
        } else if lower.contains('\'') {
            r = self.spec.contraction_freq_rank.get(lower).copied();
        }
        if let Some(rank) = r {
            if rank > 0 {
                return (rank as f64 + 1.0).ln();
            }
        }
        if self.spec.stopwords.contains(lower) {
            return 50.0_f64.ln();
        }
        50_000.0_f64.ln()
    }

    fn candidate_freq_cost(&self, cand_key: &str) -> f64 {
        if !cand_key.contains(' ') {
            return self.word_freq_cost(cand_key);
        }
        let mut parts = 0usize;
        let mut sum = 0.0;
        for p in cand_key.split(' ') {
            sum += self.word_freq_cost(p);
            parts += 1;
        }
        sum + 0.5 * (parts.saturating_sub(1) as f64)
    }

    pub fn unigram_bits(&self, lower: &str) -> f64 {
        let v = &self.spec.viterbi;
        if lower == "a" || lower == "i" {
            return v.pronoun_a_bits;
        }
        let mut r: Option<u32> = None;
        if let Some(freq) = &self.freq {
            r = freq.get(lower);
            if lower.contains('\'') {
                if let Some(&cr) = self.spec.contraction_freq_rank.get(lower) {
                    if r.map_or(true, |cur| cr < cur) {
                        r = Some(cr);
                    }
                }
                if r.is_none() {
                    r = freq.get(&lower.replace('\'', ""));
                }
            }
        } else if lower.contains('\'') {
            r = self.spec.contraction_freq_rank.get(lower).copied();
        }
        if let Some(rank) = r {
            if rank > 0 {
                return ((rank + v.unigram_offset) as f64).log2() + v.unigram_floor_bits;
            }
        }
        if self.spec.stopwords.contains(lower) {
            return v.stopword_bits;
        }
        v.oov_bits
    }

    pub fn lm_cost(&self, prev_lower: Option<&str>, lower: &str) -> f64 {
        if let (Some(prev), Some(bigrams), Some(freq)) = (prev_lower, &self.bigrams, &self.freq) {
            if !prev.is_empty() && !bigrams.is_empty() {
                if let (Some(id1), Some(id2)) = (freq.freq_id(prev), freq.freq_id(lower)) {
                    if let Some(bits) = bigrams.lookup_bits(id1, id2) {
                        return bits;
                    }
                }
            }
        }
        let backoff = if prev_lower.map_or(false, |s| !s.is_empty()) {
            self.spec.viterbi.backoff_penalty_bits
        } else {
            0.0
        };
        backoff + self.unigram_bits(lower)
    }

    fn has_bigram(&self, prev_lower: Option<&str>, lower: &str) -> bool {
        let (Some(prev), Some(bigrams), Some(freq)) = (prev_lower, &self.bigrams, &self.freq)
        else {
            return false;
        };
        if prev.is_empty() || bigrams.is_empty() {
            return false;
        }
        match (freq.freq_id(prev), freq.freq_id(lower)) {
            (Some(id1), Some(id2)) => bigrams.contains_pair(id1, id2),
            _ => false,
        }
    }

    fn is_place_for_a(&self, prev_lower: &str, next_lower: &str) -> bool {
        if !self.has_bigram(Some(prev_lower), "a") {
            return false;
        }
        let alone = self.unigram_bits(next_lower);
        let after_a = if self.has_bigram(Some("a"), next_lower) {
            self.lm_cost(Some("a"), next_lower)
        } else {
            alone.max(RAREST_PAIR_BITS)
        };
        self.lm_cost(Some(prev_lower), "a") + after_a - alone < LONE_LETTER_BITS
    }

    // ---------- Candidate generation, splits, suggestions, region fixes ----------

    fn edit_distance_1_words(&self, lower: &str, dicts: &[&HunspellDict]) -> Vec<String> {
        if lower.len() > 12 || !is_lower_ascii_word(lower) {
            return Vec::new();
        }
        let mut seen: HashSet<String> = HashSet::with_capacity(24);
        let mut out: Vec<String> = Vec::with_capacity(16);
        let mut accept = |cand: &str| {
            if cand.is_empty() || cand == lower || seen.contains(cand) {
                return;
            }
            if cand.len() == 1 && cand != "a" && cand != "i" {
                return;
            }
            if self.is_no_suggest_candidate(cand, dicts) {
                return;
            }
            if self.dict_has_inner(cand, dicts) || self.is_custom_or_extra(cand) {
                seen.insert(cand.to_string());
                out.push(cand.to_string());
                return;
            }
            if let Some(pi) = pronoun_i_form(cand) {
                if self.dict_has_inner(&pi, dicts) {
                    seen.insert(cand.to_string());
                    out.push(pi);
                }
            }
        };

        let bytes = lower.as_bytes();
        let len = bytes.len();
        let alpha = b"abcdefghijklmnopqrstuvwxyz'";
        let mut buf = Vec::with_capacity(len + 1);

        // Adjacent transpositions
        for t in 0..len.saturating_sub(1) {
            if bytes[t] == bytes[t + 1] {
                continue;
            }
            buf.clear();
            buf.extend_from_slice(bytes);
            buf.swap(t, t + 1);
            if let Ok(s) = std::str::from_utf8(&buf) {
                accept(s);
            }
        }
        // Single deletions
        if len >= 3 {
            for i in 0..len {
                buf.clear();
                buf.extend_from_slice(&bytes[..i]);
                buf.extend_from_slice(&bytes[i + 1..]);
                if let Ok(s) = std::str::from_utf8(&buf) {
                    accept(s);
                }
            }
        }
        // Single substitutions
        for i in 0..len {
            let orig = bytes[i];
            buf.clear();
            buf.extend_from_slice(bytes);
            for &ch in alpha {
                if ch == orig {
                    continue;
                }
                buf[i] = ch;
                if let Ok(s) = std::str::from_utf8(&buf) {
                    accept(s);
                }
            }
        }
        // Single insertions
        for i in 0..=len {
            for &ch in alpha {
                buf.clear();
                buf.extend_from_slice(&bytes[..i]);
                buf.push(ch);
                buf.extend_from_slice(&bytes[i..]);
                if let Ok(s) = std::str::from_utf8(&buf) {
                    accept(s);
                }
            }
        }

        out
    }

    fn split_candidates(&self, lower: &str, dicts: &[&HunspellDict]) -> Vec<SplitCand> {
        if lower.len() < 3 || lower.len() > MAX_SUGGEST_LEN || !is_lower_ascii_word(lower) {
            return Vec::new();
        }
        fn add_split(map: &mut HashMap<String, SplitCand>, cand: SplitCand) {
            match map.get(&cand.text) {
                Some(prev) if prev.cost <= cand.cost => {}
                _ => {
                    map.insert(cand.text.clone(), cand);
                }
            }
        }
        let mut two_by_text: HashMap<String, SplitCand> = HashMap::new();

        let max_single_anchor_cost = 2501.0_f64.ln();
        let token_suggestable = |tok: &str| -> bool {
            self.token_ok_inner(tok, dicts) && !self.is_no_suggest_candidate(tok, dicts)
        };

        // 1. Pure missing-space 2-word splits ("ofthe" -> "of the", "infront" -> "in front").
        //    When the user's exact typed letters already partition into two valid words, never drop
        //    a typed v/b/n letter to invent a competing split (e.g. "infront" -> "I front").
        for i in 1..lower.len() {
            let a = &lower[..i];
            let b = &lower[i..];
            if !token_suggestable(a) || !token_suggestable(b) {
                continue;
            }
            let cost = self.word_freq_cost(a) + self.word_freq_cost(b);
            add_split(
                &mut two_by_text,
                SplitCand {
                    text: polish_pronoun_i(&format!("{a} {b}")),
                    parts: vec![a.to_string(), b.to_string()],
                    cost,
                    dist: 1,
                    via_bottom_key: false,
                },
            );
        }
        if !two_by_text.is_empty() {
            let mut out: Vec<SplitCand> = two_by_text.into_values().collect();
            out.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.text.cmp(&b.text)));
            return out;
        }

        // 2. Bottom-row v/b/n key hit instead of Spacebar ("inbthe" -> "in the", "Onlybslight" -> "Only slight")
        let lb = lower.as_bytes();
        for i in 1..lower.len().saturating_sub(1) {
            if !matches!(lb[i], b'v' | b'b' | b'n') {
                continue;
            }
            let a = &lower[..i];
            let b = &lower[i + 1..];
            if !token_suggestable(a) || !token_suggestable(b) {
                continue;
            }
            let a_cost = self.word_freq_cost(a);
            let b_cost = self.word_freq_cost(b);
            if (a.len() == 1 && b_cost > max_single_anchor_cost)
                || (b.len() == 1 && a_cost > max_single_anchor_cost)
            {
                continue;
            }
            add_split(
                &mut two_by_text,
                SplitCand {
                    text: polish_pronoun_i(&format!("{a} {b}")),
                    parts: vec![a.to_string(), b.to_string()],
                    cost: a_cost + b_cost + 1.2,
                    dist: 1,
                    via_bottom_key: true,
                },
            );
        }

        if !two_by_text.is_empty() {
            let mut out: Vec<SplitCand> = two_by_text.into_values().collect();
            out.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.text.cmp(&b.text)));
            return out;
        }

        // 3. Compound v/b/n-for-Space + 1-edit typo on one half ("oiecebof" -> "piece of")
        if (5..=18).contains(&lower.len()) {
            let max_anchor_cost = 2001.0_f64.ln();
            let max_fixed_cost = 5001.0_f64.ln();
            let mut compound: HashMap<String, SplitCand> = HashMap::new();
            let mut add_comp = |cand: SplitCand| match compound.get(&cand.text) {
                Some(prev) if prev.cost <= cand.cost => {}
                _ => {
                    compound.insert(cand.text.clone(), cand);
                }
            };
            for i in 1..lower.len().saturating_sub(1) {
                if !matches!(lb[i], b'v' | b'b' | b'n') {
                    continue;
                }
                let a = &lower[..i];
                let b = &lower[i + 1..];
                if token_suggestable(b) && a.len() >= 3 {
                    let b_cost = self.word_freq_cost(b);
                    if b_cost <= max_anchor_cost {
                        for a_fix in self.edit_distance_1_words(a, dicts) {
                            let a_cost = self.word_freq_cost(&a_fix);
                            if a_cost <= max_fixed_cost {
                                let text = polish_pronoun_i(&format!("{a_fix} {b}"));
                                add_comp(SplitCand {
                                    text,
                                    parts: vec![a_fix, b.to_string()],
                                    cost: a_cost + b_cost + 3.2,
                                    dist: 2,
                                    via_bottom_key: true,
                                });
                            }
                        }
                    }
                }
                if token_suggestable(a) && b.len() >= 3 {
                    let a_cost = self.word_freq_cost(a);
                    if a_cost <= max_anchor_cost {
                        for b_fix in self.edit_distance_1_words(b, dicts) {
                            let b_cost = self.word_freq_cost(&b_fix);
                            if b_cost <= max_fixed_cost {
                                let text = polish_pronoun_i(&format!("{a} {b_fix}"));
                                add_comp(SplitCand {
                                    text,
                                    parts: vec![a.to_string(), b_fix],
                                    cost: a_cost + b_cost + 3.2,
                                    dist: 2,
                                    via_bottom_key: true,
                                });
                            }
                        }
                    }
                }
            }
            if !compound.is_empty() {
                let mut out: Vec<SplitCand> = compound.into_values().collect();
                out.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.text.cmp(&b.text)));
                return out;
            }
        }

        // 4. 3-word missing-space runs ("intheend" -> "in the end")
        if (6..=20).contains(&lower.len()) {
            let mut three_word = Vec::new();
            let max_common_cost = 2501.0_f64.ln();
            for p in 1..lower.len().saturating_sub(1) {
                let w1 = &lower[..p];
                if !token_suggestable(w1) || self.word_freq_cost(w1) > max_common_cost {
                    continue;
                }
                for q in (p + 1)..lower.len() {
                    let w2 = &lower[p..q];
                    let w3 = &lower[q..];
                    if !token_suggestable(w2) || !token_suggestable(w3) {
                        continue;
                    }
                    if self.word_freq_cost(w2) > max_common_cost
                        || self.word_freq_cost(w3) > max_common_cost
                    {
                        continue;
                    }
                    let cost = self.word_freq_cost(w1)
                        + self.word_freq_cost(w2)
                        + self.word_freq_cost(w3);
                    three_word.push(SplitCand {
                        text: polish_pronoun_i(&format!("{w1} {w2} {w3}")),
                        parts: vec![w1.to_string(), w2.to_string(), w3.to_string()],
                        cost,
                        dist: 2,
                        via_bottom_key: false,
                    });
                }
            }
            three_word.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.text.cmp(&b.text)));
            return three_word;
        }

        Vec::new()
    }

    fn suggest_inner(&self, word: &str, limit: usize, dicts: &[&HunspellDict]) -> Vec<String> {
        if word.chars().count() > MAX_SUGGEST_LEN {
            return Vec::new();
        }
        let lower = spelling_key(word);
        if lower.is_empty() {
            return Vec::new();
        }

        let mut seen: HashSet<String> = HashSet::with_capacity(64);
        let mut out: Vec<String> = Vec::with_capacity(48);
        let mut push_cand = |cand: &str, allow_no_suggest: bool| {
            if cand.is_empty() {
                return;
            }
            let norm = spelling_key(cand);
            if norm.is_empty() || norm == lower || seen.contains(&norm) {
                return;
            }
            if norm.len() == 1 && norm != "a" && norm != "i" {
                return;
            }
            if !allow_no_suggest && self.is_no_suggest_candidate(&norm, dicts) {
                return;
            }
            seen.insert(norm);
            out.push(cand.to_string());
        };

        let mapped_entry = self.lookup_autofix(&lower);
        if let Some((to, src)) = mapped_entry {
            push_cand(to, src == "personal_typo");
        }

        for e1 in self.edit_distance_1_words(&lower, dicts) {
            push_cand(&e1, false);
        }

        let mut rep_hits = Vec::new();
        for d in dicts {
            rep_hits.clear();
            d.collect_rep_matches(&lower, &mut rep_hits);
            for h in &rep_hits {
                push_cand(h, false);
            }
            d.collect_osa_max2(&lower, |cand, _dist| {
                push_cand(cand, false);
            });
        }

        let splits = self.split_candidates(&lower, dicts);
        for sp in splits.iter().take(4) {
            push_cand(&sp.text, false);
        }

        let mapped_key = mapped_entry.map(|(to, _)| spelling_key(to));

        // Precompute one independent total-order ranking key per candidate so sorting
        // is guaranteed transitive across mixed single-word and multi-word candidates.
        struct RankedCand {
            cand: String,
            not_mapped: u8,
            dist: usize,
            score: f64,
            shared: usize,
        }
        let mut ranked: Vec<RankedCand> = out
            .into_iter()
            .map(|cand| {
                let norm = spelling_key(&cand);
                let not_mapped = u8::from(mapped_key.as_deref() != Some(norm.as_str()));
                let dist = edit_distance(&lower, &norm);
                let base_freq = self.candidate_freq_cost(&norm);
                let score = if !norm.contains(' ') && dist == 1 {
                    base_freq + (channel_cost(&self.spec, &lower, &norm) - 4.5) * 0.5
                } else {
                    base_freq
                };
                let shared = shared_prefix_suffix_len(&lower, &norm);
                RankedCand {
                    cand,
                    not_mapped,
                    dist,
                    score,
                    shared,
                }
            })
            .collect();

        ranked.sort_by(|a, b| {
            a.not_mapped
                .cmp(&b.not_mapped)
                .then_with(|| a.dist.cmp(&b.dist))
                .then_with(|| a.score.total_cmp(&b.score))
                .then_with(|| b.shared.cmp(&a.shared))
                .then_with(|| a.cand.cmp(&b.cand))
        });

        ranked
            .into_iter()
            .take(limit)
            .map(|r| polish_pronoun_i(&correction_style(word, &r.cand)))
            .collect()
    }

    pub fn suggest(
        &self,
        word: &str,
        limit: usize,
        opts: Option<&AnalyzeOpts>,
    ) -> Result<Vec<String>, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(self.suggest_inner(word, limit, &dicts))
    }

    fn pick_correction_inner(
        &self,
        word: &str,
        dicts: &[&HunspellDict],
    ) -> Option<(String, &'static str)> {
        if self.classify_inner(word, dicts) != "misspelled" {
            return None;
        }
        let lower = spelling_key(word);
        if let Some((to, src)) = self.lookup_autofix(&lower) {
            return if to.is_empty() {
                None
            } else {
                Some((correction_style(word, to), src))
            };
        }
        let raw = self.suggest_inner(word, 32, dicts);
        let single_words: Vec<String> = raw
            .into_iter()
            .filter(|s| {
                !s.contains(' ')
                    && is_valid_single_suggestion(s)
                    && self.dict_has_inner(&normalize_plain(s), dicts)
            })
            .collect();

        let mut best_single = usize::MAX;
        for s in &single_words {
            best_single = best_single.min(edit_distance(&lower, &spelling_key(s)));
        }

        let splits: Vec<SplitCand> = self
            .split_candidates(&lower, dicts)
            .into_iter()
            .filter(|sp| sp.dist == 1)
            .collect();
        let common_split_cost = if self.freq.is_some() {
            2001.0_f64.ln()
        } else {
            f64::INFINITY
        };
        let has_common_pure_split = splits.iter().any(|sp| {
            !sp.via_bottom_key
                && sp
                    .parts
                    .iter()
                    .all(|p| self.word_freq_cost(p) <= common_split_cost)
        });

        let wlen = word.chars().count();
        let max_single_dist = if wlen >= 5 { 2 } else { 1 };
        if wlen >= 4 && best_single <= max_single_dist {
            let tied: Vec<&String> = single_words
                .iter()
                .filter(|s| edit_distance(&lower, &spelling_key(s)) == best_single)
                .collect();
            if tied.len() == 1 {
                if best_single == 1 && has_common_pure_split {
                    return None;
                }
                return Some((correction_style(word, tied[0]), "single_word"));
            }
            if best_single == 1 {
                return None;
            }
        }

        if !splits.is_empty() {
            let max_auto_word_cost = if self.freq.is_some() {
                15_001.0_f64.ln()
            } else {
                f64::INFINITY
            };
            let good: Vec<&SplitCand> = splits
                .iter()
                .filter(|sp| {
                    sp.parts
                        .iter()
                        .all(|p| self.word_freq_cost(p) <= max_auto_word_cost)
                })
                .collect();
            if good.len() == 1 && (best_single > 1 || wlen < 4) {
                return Some((
                    polish_pronoun_i(&correction_style(word, &good[0].text)),
                    "single_word",
                ));
            }
            if good.len() >= 2 && best_single > 1 && (good[1].cost - good[0].cost) >= 4.0 {
                return Some((
                    polish_pronoun_i(&correction_style(word, &good[0].text)),
                    "single_word",
                ));
            }
        }

        None
    }

    pub fn pick_correction(
        &self,
        word: &str,
        opts: Option<&AnalyzeOpts>,
    ) -> Result<Option<String>, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(self.pick_correction_inner(word, &dicts).map(|(s, _)| s))
    }

    fn pick_region_fix_inner(
        &self,
        left: &str,
        right: &str,
        dicts: &[&HunspellDict],
    ) -> Option<String> {
        let original = format!("{left} {right}");
        let concat = format!("{left}{right}");
        if concat.chars().count() > MAX_SUGGEST_LEN {
            return None;
        }
        let original_lower = spelling_key(&original);
        let concat_lower = spelling_key(&concat);
        if !is_lower_ascii_word(&concat_lower) {
            return None;
        }

        let mut found: Vec<String> = Vec::with_capacity(4);
        let mut seen: HashSet<String> = HashSet::with_capacity(4);
        let mut consider = |candidate: String| {
            let key = spelling_key(&candidate);
            if key == original_lower || seen.contains(&key) {
                return;
            }
            if self.is_no_suggest_candidate(&key, dicts) {
                return;
            }
            if edit_distance(&original_lower, &key) > 1 {
                return;
            }
            seen.insert(key);
            found.push(candidate);
        };

        if self.token_ok_inner(&concat_lower, dicts) {
            consider(concat_lower.clone());
        }
        for i in 1..concat_lower.len() {
            let a = &concat_lower[..i];
            let b = &concat_lower[i..];
            if self.token_ok_inner(a, dicts) && self.token_ok_inner(b, dicts) {
                consider(format!("{a} {b}"));
            }
        }

        if found.is_empty() {
            return None;
        }
        let chosen = if found.len() == 1 {
            found[0].clone()
        } else {
            let joined: Vec<&String> = found.iter().filter(|c| !c.contains(' ')).collect();
            if joined.len() == 1 && found.len() == 2 {
                let other = if found[0] == *joined[0] {
                    &found[1]
                } else {
                    &found[0]
                };
                if self.candidate_freq_cost(joined[0]) + 1.0 < self.candidate_freq_cost(other) {
                    joined[0].clone()
                } else {
                    return None;
                }
            } else {
                return None;
            }
        };

        let left_starts_cap = left
            .as_bytes()
            .first()
            .map_or(false, |b| b.is_ascii_uppercase())
            && left
                .chars()
                .skip(1)
                .all(|c| c.is_ascii_lowercase() || c == '\'' || c == '\u{2019}');
        let styled = if left_starts_cap {
            with_first_capital(&chosen)
        } else {
            chosen
        };
        Some(polish_pronoun_i(&styled))
    }

    pub fn pick_region_fix(
        &self,
        left: &str,
        right: &str,
        opts: Option<&AnalyzeOpts>,
    ) -> Result<Option<String>, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(self.pick_region_fix_inner(left, right, &dicts))
    }

    // ---------- Contextual bigram rank & Viterbi beam decoder ----------

    fn contextual_rank(
        &self,
        word: &str,
        prev_lower: Option<&str>,
        next_lower: Option<&str>,
        dicts: &[&HunspellDict],
    ) -> Option<ContextualRankResult> {
        let bigrams = self.bigrams.as_ref()?;
        if bigrams.is_empty() {
            return None;
        }
        if prev_lower.is_none() && next_lower.is_none() {
            return None;
        }
        let lower = spelling_key(word);
        if self.lookup_autofix(&lower).is_some() {
            return None;
        }
        let raw = self.edit_distance_1_words(&lower, dicts);
        if raw.len() < 2 {
            return None;
        }

        struct Cand {
            text: String,
            norm: String,
            score: f64,
            hit_l: bool,
            hit_r: bool,
        }
        let mut cands = Vec::with_capacity(raw.len());
        let mut any_hit = false;
        for cand in raw {
            let norm = spelling_key(&cand);
            if !self.token_ok_inner(&norm, dicts) {
                continue;
            }
            let hit_l = self.has_bigram(prev_lower, &norm);
            let hit_r = next_lower.map_or(false, |n| self.has_bigram(Some(&norm), n));
            if hit_l || hit_r {
                any_hit = true;
            }
            let ch = channel_cost(&self.spec, &lower, &norm);
            let lm = self.lm_cost(prev_lower, &norm)
                + next_lower.map_or(0.0, |n| self.lm_cost(Some(&norm), n));
            cands.push(Cand {
                text: polish_pronoun_i(&correction_style(word, &cand)),
                norm,
                score: ch + lm,
                hit_l,
                hit_r,
            });
        }
        if !any_hit || cands.len() < 2 {
            return None;
        }
        cands.sort_by(|a, b| a.score.total_cmp(&b.score).then_with(|| a.norm.cmp(&b.norm)));
        let best = &cands[0];
        let second = &cands[1];
        let margin = second.score - best.score;
        let v = &self.spec.viterbi;
        let confident = (best.hit_l && best.hit_r && margin >= v.both_sides_margin_bits)
            || ((best.hit_l || best.hit_r) && margin >= v.one_side_margin_bits);
        Some(ContextualRankResult {
            suggestions: cands.iter().take(3).map(|c| c.text.clone()).collect(),
            best: best.text.clone(),
            margin,
            confident,
        })
    }

    pub fn decode_phrase_window_inner(
        &self,
        raw_phrase: &str,
        left_context: Option<&str>,
        right_context: Option<&str>,
        max_char_edits: usize,
        beam_width: usize,
        dicts: &[&HunspellDict],
    ) -> Vec<ViterbiHypothesis> {
        let trimmed = raw_phrase.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let mut chars = String::with_capacity(trimmed.len());
        let mut space_before: Vec<bool> = Vec::with_capacity(trimmed.len());
        for (t, tok_raw) in trimmed.split(' ').enumerate() {
            let tok = spelling_key(tok_raw);
            if tok.is_empty() || !is_lower_ascii_word(&tok) {
                return Vec::new();
            }
            for (c, b) in tok.bytes().enumerate() {
                space_before.push(t > 0 && c == 0);
                chars.push(b as char);
            }
        }
        let l = chars.len();
        if !(2..=44).contains(&l) {
            return Vec::new();
        }
        let mut space_prefix = vec![0usize; l + 1];
        for k in 0..l {
            space_prefix[k + 1] = space_prefix[k] + usize::from(space_before[k]);
        }

        let left_ctx = left_context.map(spelling_key);
        let right_ctx = right_context.map(spelling_key);
        let v = &self.spec.viterbi;
        let space_ins = v.space_insert_bits;
        let space_del = v.space_delete_bits;
        let space_shift = v.space_shift_bits;

        #[derive(Clone)]
        struct ChunkCand {
            word: String,
            edit_cost: f64,
            char_edits: usize,
        }
        let mut chunk_cache: HashMap<(String, bool), Vec<ChunkCand>> = HashMap::with_capacity(64);

        let mut get_cands = |chunk: &str, allow_edit: bool| -> Vec<ChunkCand> {
            let key = (chunk.to_string(), allow_edit);
            if let Some(cached) = chunk_cache.get(&key) {
                return cached.clone();
            }
            let mut out = Vec::with_capacity(8);
            let mut seen = HashSet::new();
            let mut add = |w: String, cost: f64, ce: usize| {
                if !w.is_empty() && seen.insert(w.clone()) {
                    out.push(ChunkCand {
                        word: w,
                        edit_cost: cost,
                        char_edits: ce,
                    });
                }
            };

            let chunk_ok = self.token_ok_inner(chunk, dicts);
            if chunk_ok {
                // Keep exact verbatim words even if NOSUGGEST, but never propose NOSUGGEST via edits/splits.
                add(chunk.to_string(), 0.0, 0);
            }
            if let Some((raw_mapped, src)) = self.lookup_autofix(chunk) {
                let mapped = spelling_key(raw_mapped);
                if !mapped.is_empty()
                    && !mapped.contains(' ')
                    && self.token_ok_inner(&mapped, dicts)
                    && (src == "personal_typo" || !self.is_no_suggest_candidate(&mapped, dicts))
                {
                    let c = channel_cost(&self.spec, chunk, &mapped).min(3.6);
                    add(mapped, c, 1);
                }
            }
            if (2..=10).contains(&chunk.len()) && !chunk.contains('\'') {
                for ap in 1..chunk.len() {
                    let with_ap = format!("{}'{}", &chunk[..ap], &chunk[ap..]);
                    if self.token_ok_inner(&with_ap, dicts)
                        && !self.is_no_suggest_candidate(&with_ap, dicts)
                    {
                        add(with_ap, 2.6, 1);
                    }
                }
            }
            if allow_edit && (2..=12).contains(&chunk.len()) && !chunk_ok {
                let ed1 = self.edit_distance_1_words(chunk, dicts);
                if !ed1.is_empty() {
                    let mut ranked: Vec<(String, f64, f64)> = ed1
                        .into_iter()
                        .filter_map(|raw_s| {
                            let s = spelling_key(&raw_s);
                            if !self.token_ok_inner(&s, dicts)
                                || self.is_no_suggest_candidate(&s, dicts)
                            {
                                return None;
                            }
                            let ec = channel_cost(&self.spec, chunk, &s);
                            let rk = ec + self.unigram_bits(&s);
                            Some((s, ec, rk))
                        })
                        .collect();
                    ranked.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
                    for (w, ec, _) in ranked.into_iter().take(8) {
                        add(w, ec, 1);
                    }
                }
            }
            chunk_cache.insert(key, out.clone());
            out
        };

        #[derive(Clone)]
        struct BeamState {
            score: f64,
            last_word: Option<String>,
            words: Vec<String>,
            char_edits: usize,
            space_edits: usize,
            /// True iff the previous chunk spanned across and deleted `space_before[pos - 1]`.
            prev_deleted_trailing_space: bool,
        }

        let mut beams: Vec<Vec<BeamState>> = vec![Vec::new(); l + 1];
        beams[0].push(BeamState {
            score: 0.0,
            last_word: left_ctx,
            words: Vec::new(),
            char_edits: 0,
            space_edits: 0,
            prev_deleted_trailing_space: false,
        });

        for pos in 0..l {
            if beams[pos].is_empty() {
                continue;
            }
            let mut states = std::mem::take(&mut beams[pos]);
            if states.len() > 1 {
                // Keep up to 2 best distinct hypotheses per Viterbi state key so genuine
                // second-best competing segmentations survive for margin computation.
                states.sort_by(|a, b| a.score.total_cmp(&b.score));
                let mut kept: Vec<BeamState> = Vec::with_capacity(states.len().min(beam_width * 2));
                let mut counts_by_key: HashMap<(Option<String>, usize, bool), usize> =
                    HashMap::with_capacity(states.len());
                let mut seen_paths: HashSet<Vec<String>> = HashSet::with_capacity(states.len());
                for st in states {
                    if !seen_paths.insert(st.words.clone()) {
                        continue;
                    }
                    let rk = (
                        st.last_word.clone(),
                        st.char_edits,
                        st.prev_deleted_trailing_space,
                    );
                    let cnt = counts_by_key.entry(rk).or_insert(0);
                    if *cnt < 2 {
                        *cnt += 1;
                        kept.push(st);
                        if kept.len() >= beam_width * 2 {
                            break;
                        }
                    }
                }
                states = kept;
            }

            let max_end = l.min(pos + 18);
            for end in (pos + 1)..=max_end {
                let chunk = &chars[pos..end];
                let internal_spaces = space_prefix[end] - space_prefix[pos + 1];
                let missing_boundary = pos > 0 && !space_before[pos];
                // A right-side shift credit applies ONLY when this chunk actually crosses and
                // deletes `space_before[pos + 1]` (i.e. `pos + 1 < end`, NOT merely `< l`).
                let shifted_from_right = pos + 1 < end && space_before[pos + 1];
                let step_space_edits = usize::from(missing_boundary) + internal_spaces;
                // Record whether this chunk deletes `space_before[end - 1]` so the next chunk
                // starting at `end` knows whether a left-side shift actually occurred.
                let chunk_deletes_trailing_space = end - pos >= 2 && space_before[end - 1];

                let cands_no_edit = get_cands(chunk, false);
                let mut cands_with_edit: Option<Vec<ChunkCand>> = None;

                for cur in &states {
                    let shifted_at_start = missing_boundary
                        && (cur.prev_deleted_trailing_space || shifted_from_right);
                    let boundary_cost = if !missing_boundary {
                        0.0
                    } else if shifted_at_start {
                        space_shift - space_del
                    } else {
                        space_ins
                    };
                    let step_space_cost = boundary_cost + (internal_spaces as f64) * space_del;

                    let allow_ce = cur.char_edits < max_char_edits && step_space_edits <= 2;
                    let list: &[ChunkCand] = if allow_ce {
                        cands_with_edit.get_or_insert_with(|| get_cands(chunk, true))
                    } else {
                        &cands_no_edit
                    };
                    if list.is_empty() {
                        continue;
                    }
                    for cand in list {
                        if cur.char_edits + cand.char_edits > max_char_edits {
                            continue;
                        }
                        // Never split a chunk into a NOSUGGEST word via space/boundary edits.
                        if (step_space_edits > 0 || cand.char_edits > 0)
                            && self.is_no_suggest_candidate(&cand.word, dicts)
                        {
                            continue;
                        }
                        let lm = self.lm_cost(cur.last_word.as_deref(), &cand.word);
                        let next_score = cur.score + lm + cand.edit_cost + step_space_cost;
                        let mut next_words = Vec::with_capacity(cur.words.len() + 1);
                        next_words.extend_from_slice(&cur.words);
                        next_words.push(cand.word.clone());
                        beams[end].push(BeamState {
                            score: next_score,
                            last_word: Some(cand.word.clone()),
                            words: next_words,
                            char_edits: cur.char_edits + cand.char_edits,
                            space_edits: cur.space_edits + step_space_edits,
                            prev_deleted_trailing_space: chunk_deletes_trailing_space,
                        });
                    }
                }
            }
        }

        let finals = std::mem::take(&mut beams[l]);
        if finals.is_empty() {
            return Vec::new();
        }
        let mut by_text: HashMap<String, ViterbiHypothesis> = HashMap::new();
        for f in finals {
            let total = f.score
                + right_ctx
                    .as_deref()
                    .map_or(0.0, |rc| self.lm_cost(f.last_word.as_deref(), rc));
            let phrase = f.words.join(" ");
            match by_text.get(&phrase) {
                Some(ex) if ex.score <= total => {}
                _ => {
                    by_text.insert(
                        phrase.clone(),
                        ViterbiHypothesis {
                            text: phrase,
                            words: f.words,
                            score: total,
                            char_edits: f.char_edits,
                            space_edits: f.space_edits,
                        },
                    );
                }
            }
        }
        let mut ranked: Vec<ViterbiHypothesis> = by_text.into_values().collect();
        ranked.sort_by(|a, b| a.score.total_cmp(&b.score).then_with(|| a.text.cmp(&b.text)));
        ranked.truncate(5);
        ranked
    }

    pub fn decode_phrase_window(
        &self,
        raw_phrase: &str,
        left_context: Option<&str>,
        right_context: Option<&str>,
        max_char_edits: usize,
        beam_width: Option<usize>,
        opts: Option<&AnalyzeOpts>,
    ) -> Result<Vec<ViterbiHypothesis>, String> {
        let dicts = self.dicts_for_opts(opts)?;
        let bw = beam_width.unwrap_or(self.spec.viterbi.beam_width);
        Ok(self.decode_phrase_window_inner(
            raw_phrase,
            left_context,
            right_context,
            max_char_edits,
            bw,
            &dicts,
        ))
    }

    // ---------- Analysis passes ----------

    fn attach_contextual_rules(
        &self,
        text: &str,
        words: &[TokenWord],
        issues: &mut Vec<RawIssueByte>,
        typing_span: Option<(usize, usize)>,
    ) {
        let has_bigrams = self.bigrams.as_ref().map_or(false, |b| !b.is_empty());
        for (i, tok) in words.iter().enumerate() {
            if let Some((ts, te)) = typing_span {
                if tok.start == ts && tok.end == te {
                    continue;
                }
            }
            let lower = spelling_key(&tok.value);
            if self.ignored_words.contains(&lower) || self.is_custom_or_extra(&lower) {
                continue;
            }
            if tok.value == "s" && has_bigrams {
                if i > 0 && i + 1 < words.len() {
                    let prev = &words[i - 1];
                    let next = &words[i + 1];
                    if &text[prev.end..tok.start] == " "
                        && &text[tok.end..next.start] == " "
                        && typing_span.map_or(true, |(_, te)| next.end != te)
                        && self.is_place_for_a(&spelling_key(&prev.value), &spelling_key(&next.value))
                    {
                        issues.push(RawIssueByte {
                            kind: "word".into(),
                            value: tok.value.clone(),
                            start: tok.start,
                            end: tok.end,
                            classification: "misspelled".into(),
                            expected: None,
                            collapse_to: None,
                            region_fix: None,
                            context_fix: Some(RawFixByte {
                                start: tok.start,
                                end: tok.end,
                                to: "a".into(),
                                automatic: true,
                                viterbi: false,
                                source: "contextual_rule",
                                from: Some(tok.value.clone()),
                            }),
                            context_suggestions: None,
                            norm: None,
                            distance: None,
                            phrase_words: None,
                            count: None,
                            caps_kind: None,
                            rule_id: None,
                            automatic: None,
                            message: None,
                        });
                    }
                }
            } else if tok.value == "id" && i + 1 < words.len() {
                let next = &words[i + 1];
                let gap_after = &text[tok.end..next.start];
                // Strictly require inline whitespace between `id` and the following verb so
                // punctuation/newlines (`id. like`, `id, like`, `id\nlike`) never cross clauses.
                let inline_ws_after =
                    !gap_after.is_empty() && gap_after.bytes().all(|b| b == b' ' || b == b'\t');
                if !inline_ws_after {
                    continue;
                }
                let prev_low = if i > 0 {
                    let prev = &words[i - 1];
                    let gap_before = &text[prev.end..tok.start];
                    if !gap_before.is_empty()
                        && gap_before.bytes().all(|b| b == b' ' || b == b'\t')
                    {
                        spelling_key(&prev.value)
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                let next_low = spelling_key(&next.value);
                if ID_CONTRACTION_NEXT_VERBS.contains(&next_low.as_str())
                    && !ID_LITERAL_PREV_WORDS.contains(&prev_low.as_str())
                {
                    issues.push(RawIssueByte {
                        kind: "word".into(),
                        value: tok.value.clone(),
                        start: tok.start,
                        end: tok.end,
                        classification: "misspelled".into(),
                        expected: None,
                        collapse_to: None,
                        region_fix: None,
                        context_fix: Some(RawFixByte {
                            start: tok.start,
                            end: tok.end,
                            to: "I'd".into(),
                            automatic: true,
                            viterbi: false,
                            source: "contextual_rule",
                            from: Some(tok.value.clone()),
                        }),
                        context_suggestions: None,
                        norm: None,
                        distance: None,
                        phrase_words: None,
                        count: None,
                        caps_kind: None,
                        rule_id: None,
                        automatic: None,
                        message: None,
                    });
                }
            }
        }
    }

    fn attach_region_fixes(
        &self,
        text: &str,
        words: &[TokenWord],
        issues: &mut [RawIssueByte],
        dicts: &[&HunspellDict],
        typing_span: Option<(usize, usize)>,
    ) {
        let mut by_start: HashMap<usize, usize> = HashMap::new();
        for (idx, iss) in issues.iter().enumerate() {
            if iss.kind == "word" && iss.classification == "misspelled" {
                if let Some((ts, te)) = typing_span {
                    if iss.start >= ts && iss.end <= te {
                        continue;
                    }
                }
                by_start.insert(iss.start, idx);
            }
        }
        if by_start.is_empty() {
            return;
        }

        let maybe_attach = |issues: &mut [RawIssueByte], idx: usize, fix: RawFixByte| {
            let cur = &mut issues[idx].region_fix;
            let replace = match cur {
                None => true,
                Some(ex) => {
                    (fix.automatic && !ex.automatic)
                        || (fix.automatic == ex.automatic
                            && self.candidate_freq_cost(&spelling_key(&fix.to))
                                < self.candidate_freq_cost(&spelling_key(&ex.to)))
                }
            };
            if replace {
                *cur = Some(fix);
            }
        };

        for i in 0..words.len().saturating_sub(1) {
            let left = &words[i];
            let right = &words[i + 1];
            if right.start != left.end + 1 || text.as_bytes().get(left.end) != Some(&b' ') {
                continue;
            }
            let left_key = spelling_key(&left.value);
            let right_key = spelling_key(&right.value);
            if self.ignored_words.contains(&left_key) || self.ignored_words.contains(&right_key) {
                continue;
            }

            let left_idx = if left.cls == "misspelled" {
                by_start.get(&left.start).copied()
            } else {
                None
            };
            let right_idx = if right.cls == "misspelled" {
                by_start.get(&right.start).copied()
            } else {
                None
            };
            if left_idx.is_none() && right_idx.is_none() {
                continue;
            }
            if left_idx.is_some() && self.lookup_autofix(&left_key).is_some() {
                continue;
            }
            if right_idx.is_some() && self.lookup_autofix(&right_key).is_some() {
                continue;
            }

            let pair_from = text[left.start..right.end].to_string();
            match (left_idx, right_idx) {
                (Some(li), Some(ri)) => {
                    if let Some(both_to) = self.pick_region_fix_inner(&left.value, &right.value, dicts)
                    {
                        let fix = RawFixByte {
                            start: left.start,
                            end: right.end,
                            to: both_to,
                            automatic: true,
                            viterbi: false,
                            source: "region_pair",
                            from: Some(pair_from),
                        };
                        maybe_attach(issues, li, fix.clone());
                        maybe_attach(issues, ri, fix);
                    }
                }
                (None, Some(ri)) if left.cls == "ok" => {
                    if let Some(back_to) = self.pick_region_fix_inner(&left.value, &right.value, dicts)
                    {
                        let auto = spelling_key(&format!("{} {}", left.value, right.value))
                            == "i fi"
                            || is_stray_single_letter(&left.value);
                        maybe_attach(
                            issues,
                            ri,
                            RawFixByte {
                                start: left.start,
                                end: right.end,
                                to: back_to,
                                automatic: auto,
                                viterbi: false,
                                source: "region_pair",
                                from: Some(pair_from),
                            },
                        );
                    }
                }
                (Some(li), None) if right.cls == "ok" => {
                    if let Some(fwd_to) = self.pick_region_fix_inner(&left.value, &right.value, dicts)
                    {
                        let auto = is_stray_single_letter(&right.value);
                        maybe_attach(
                            issues,
                            li,
                            RawFixByte {
                                start: left.start,
                                end: right.end,
                                to: fwd_to,
                                automatic: auto,
                                viterbi: false,
                                source: "region_pair",
                                from: Some(pair_from),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
    }

    fn attach_viterbi_fixes(
        &self,
        text: &str,
        words: &[TokenWord],
        issues: &mut [RawIssueByte],
        dicts: &[&HunspellDict],
        typing_span: Option<(usize, usize)>,
    ) {
        let mut by_start: HashMap<usize, usize> = HashMap::new();
        for (idx, iss) in issues.iter().enumerate() {
            if iss.kind == "word" && iss.classification == "misspelled" {
                if let Some((ts, te)) = typing_span {
                    if iss.start >= ts && iss.end <= te {
                        continue;
                    }
                }
                by_start.insert(iss.start, idx);
            }
        }
        if by_start.is_empty() {
            return;
        }

        let bw = self.spec.viterbi.beam_width;
        let mut visited: HashSet<usize> = HashSet::new();

        for i in 0..words.len() {
            if visited.contains(&i) || words[i].cls != "misspelled" || !by_start.contains_key(&words[i].start) {
                continue;
            }
            if self.ignored_words.contains(&spelling_key(&words[i].value)) {
                continue;
            }

            let c_start = i;
            let mut c_end = i;
            while c_end + 1 < words.len()
                && c_end - c_start < 3
                && words[c_end + 1].start == words[c_end].end + 1
                && text.as_bytes().get(words[c_end].end) == Some(&b' ')
                && words[c_end + 1].cls == "misspelled"
                && by_start.contains_key(&words[c_end + 1].start)
                && !self
                    .ignored_words
                    .contains(&spelling_key(&words[c_end + 1].value))
            {
                c_end += 1;
            }
            for v in c_start..=c_end {
                visited.insert(v);
            }

            if c_start == c_end
                && self
                    .lookup_autofix(&spelling_key(&words[c_start].value))
                    .is_some()
            {
                continue;
            }

            let left_ctx = if c_start > 0
                && words[c_start - 1].cls == "ok"
                && words[c_start].start == words[c_start - 1].end + 1
                && text.as_bytes().get(words[c_start - 1].end) == Some(&b' ')
            {
                Some(words[c_start - 1].value.as_str())
            } else {
                None
            };
            let right_ctx = if c_end + 1 < words.len()
                && words[c_end + 1].cls == "ok"
                && words[c_end + 1].start == words[c_end].end + 1
                && text.as_bytes().get(words[c_end].end) == Some(&b' ')
            {
                Some(words[c_end + 1].value.as_str())
            } else {
                None
            };

            let span_start = words[c_start].start;
            let span_end = words[c_end].end;
            let raw_span = &text[span_start..span_end];
            let raw_lower = spelling_key(raw_span);

            // Multi-token misspelling cluster
            if c_end > c_start {
                let any_autofix = (c_start..=c_end)
                    .any(|a| self.lookup_autofix(&spelling_key(&words[a].value)).is_some());
                if any_autofix {
                    continue;
                }
                let mut hyps = self.decode_phrase_window_inner(
                    raw_span, left_ctx, right_ctx, 0, bw, dicts,
                );
                if hyps.is_empty() {
                    hyps = self.decode_phrase_window_inner(
                        raw_span, left_ctx, right_ctx, 1, bw, dicts,
                    );
                }
                if !hyps.is_empty() && hyps[0].text != raw_lower {
                    let best = &hyps[0];
                    let margin = if hyps.len() > 1 {
                        hyps[1].score - best.score
                    } else {
                        10.0
                    };
                    let auto_ok = best.char_edits == 0 && margin >= 3.0;
                    let styled = style_phrase_rewrite(raw_span, &best.text);
                    let cluster_fix = RawFixByte {
                        start: span_start,
                        end: span_end,
                        to: styled,
                        automatic: auto_ok,
                        viterbi: true,
                        source: "viterbi_phrase",
                        from: Some(raw_span.to_string()),
                    };
                    for ci in c_start..=c_end {
                        if let Some(&iss_idx) = by_start.get(&words[ci].start) {
                            let replace = match &issues[iss_idx].region_fix {
                                None => true,
                                Some(rf) => (rf.end - rf.start) < (span_end - span_start),
                            };
                            if replace {
                                issues[iss_idx].region_fix = Some(cluster_fix.clone());
                            }
                        }
                    }
                }
                continue;
            }

            let Some(&iss_idx) = by_start.get(&span_start) else {
                continue;
            };

            // 2-token split contraction ("do nt" -> "don't")
            if issues[iss_idx].region_fix.is_none()
                && left_ctx.is_some()
                && words[c_start - 1].value.len() >= 2
            {
                let pair_span = format!("{} {}", words[c_start - 1].value, words[c_start].value);
                let pair_concat =
                    spelling_key(&format!("{}{}", words[c_start - 1].value, words[c_start].value));
                if pair_concat.len() <= 10
                    && pair_concat.ends_with("nt")
                    && pair_concat.len() > 2
                    && pair_concat.bytes().all(|b| b.is_ascii_lowercase())
                {
                    let contracted = format!("{}n't", &pair_concat[..pair_concat.len() - 2]);
                    if self.token_ok_inner(&contracted, dicts)
                        && !self
                            .ignored_words
                            .contains(&spelling_key(&words[c_start - 1].value))
                    {
                        issues[iss_idx].region_fix = Some(RawFixByte {
                            start: words[c_start - 1].start,
                            end: span_end,
                            to: style_phrase_rewrite(&pair_span, &contracted),
                            automatic: true,
                            viterbi: false,
                            source: "region_pair",
                            from: Some(pair_span),
                        });
                        continue;
                    }
                }
            }

            // Single long run-on token ("inthemiddle" -> "in the middle")
            if issues[iss_idx].region_fix.is_none()
                && raw_lower.len() >= 6
                && is_lower_ascii_word(&raw_lower)
            {
                let zero_hyps = self.decode_phrase_window_inner(
                    raw_span, left_ctx, right_ctx, 0, bw, dicts,
                );
                if !zero_hyps.is_empty() && zero_hyps[0].words.len() >= 2 {
                    let single_hyps = self.decode_phrase_window_inner(
                        raw_span, left_ctx, right_ctx, 1, bw, dicts,
                    );
                    if !single_hyps.is_empty()
                        && single_hyps[0].words.len() >= 2
                        && single_hyps[0].char_edits == 0
                    {
                        let s_best = &single_hyps[0];
                        let s_margin = if single_hyps.len() > 1 {
                            single_hyps[1].score - s_best.score
                        } else {
                            10.0
                        };
                        let all_common = s_best.words.iter().all(|w| {
                            w == "a"
                                || w == "i"
                                || (w.len() >= 2
                                    && (self.freq.is_none()
                                        || self.rank_of(w).map_or(false, |r| r <= 20_000)))
                        });
                        if all_common && s_margin >= 3.5 {
                            issues[iss_idx].region_fix = Some(RawFixByte {
                                start: span_start,
                                end: span_end,
                                to: style_phrase_rewrite(raw_span, &s_best.text),
                                automatic: true,
                                viterbi: true,
                                source: "viterbi_phrase",
                                from: Some(raw_span.to_string()),
                            });
                            continue;
                        }
                    }
                }
            }

            // 3b. Mobile thumb v/b/n-for-Space compound split ("oiecebof" -> "piece of")
            if issues[iss_idx].region_fix.is_none()
                && raw_lower.len() >= 6
                && is_lower_ascii_word(&raw_lower)
            {
                let splits = self.split_candidates(&raw_lower, dicts);
                if let Some(best_split) = splits.first() {
                    if best_split.via_bottom_key && best_split.parts.len() >= 2 {
                        let all_common = best_split.parts.iter().all(|pw| {
                            pw == "a"
                                || pw == "i"
                                || (pw.len() >= 2
                                    && self.rank_of(pw).map_or(false, |r| r <= 20_000))
                        });
                        let e1 = self.edit_distance_1_words(&raw_lower, dicts);
                        let margin = if splits.len() > 1 {
                            splits[1].cost - best_split.cost
                        } else {
                            10.0
                        };
                        if all_common && e1.is_empty() && margin >= 2.0 {
                            let styled = polish_pronoun_i(&correction_style(
                                &issues[iss_idx].value,
                                &best_split.text,
                            ));
                            issues[iss_idx].region_fix = Some(RawFixByte {
                                start: span_start,
                                end: span_end,
                                to: styled,
                                automatic: true,
                                viterbi: false,
                                source: "single_word",
                                from: Some(raw_span.to_string()),
                            });
                            continue;
                        }
                    }
                }
            }

            // Context-aware single-word disambiguation
            if issues[iss_idx].region_fix.is_none()
                && self.bigrams.as_ref().map_or(false, |b| !b.is_empty())
            {
                let prev_low = left_ctx.map(spelling_key);
                let next_low = right_ctx.map(spelling_key);
                let val = issues[iss_idx].value.clone();
                if let Some(ctx_rank) = self.contextual_rank(
                    &val,
                    prev_low.as_deref(),
                    next_low.as_deref(),
                    dicts,
                ) {
                    issues[iss_idx].context_suggestions = Some(ctx_rank.suggestions);
                    if ctx_rank.confident {
                        issues[iss_idx].context_fix = Some(RawFixByte {
                            start: span_start,
                            end: span_end,
                            to: ctx_rank.best,
                            automatic: true,
                            viterbi: false,
                            source: "contextual_bigram",
                            from: Some(val),
                        });
                    }
                }
            }
        }
    }

    pub fn compute_excluded_bytes(
        &self,
        text: &str,
        mapper: &SpanMapper,
        opts: &AnalyzeOpts,
    ) -> Vec<(usize, usize)> {
        let mut raw = Vec::new();
        let mode = opts.exclude_mode.as_deref().unwrap_or("core");
        let regexes: &[regex::Regex] = match mode {
            "none" => &[],
            "web" => &self.spec.web_exclusion_regexes[..],
            _ => &self.spec.core_exclusion_regexes[..],
        };
        for re in regexes {
            for m in re.find_iter(text) {
                if m.start() < m.end() {
                    raw.push((m.start(), m.end()));
                }
            }
        }
        if let Some(ref u16_ranges) = opts.exclude_ranges {
            let pairs: Vec<(usize, usize)> = u16_ranges.iter().map(|r| (r[0], r[1])).collect();
            raw.extend(mapper.u16_ranges_to_byte(&pairs));
        }
        merge_ranges(raw)
    }

    fn analyze_core_bytes(
        &self,
        text: &str,
        mapper: &SpanMapper,
        opts: &AnalyzeOpts,
        include_caps_obs: bool,
    ) -> Result<
        (
            Vec<RawIssueByte>,
            Vec<TokenWord>,
            Option<crate::caps::CapsObsBytes>,
            Vec<CheckerCatalogItem>,
            RulesMap,
            Option<String>,
        ),
        String,
    > {
        let checkers = self.resolve_checkers(opts)?;
        let rules = Self::rules_from_checkers(&checkers);
        let dicts = self.spell_dicts_of(&checkers);

        let mut echo_window_words = self.echo_window_words;
        let mut echo_common_rank = self.echo_common_rank;
        let mut obscure_rank = self.obscure_rank;
        for c in &checkers {
            if let Some(&v) = c.params.get("echoWindowWords") {
                echo_window_words = v as usize;
            }
            if let Some(&v) = c.params.get("echoCommonRank") {
                echo_common_rank = v as u32;
            }
            if let Some(&v) = c.params.get("obscureRank") {
                obscure_rank = v as u32;
            }
        }

        let excluded_bytes = self.compute_excluded_bytes(text, mapper, opts);
        let style_profile = opts
            .profile
            .as_deref()
            .filter(|p| self.spec.profiles.contains_key(*p))
            .unwrap_or(self.default_profile.as_str());

        let protected_spans = if !self.personal_form_index.is_empty() {
            self.personal_form_index
                .find_protected_spans_bytes(text, &excluded_bytes)
        } else {
            Vec::new()
        };
        let style_issues = if !self.personal_form_index.is_empty() {
            self.personal_form_index
                .find_style_issues_bytes(text, style_profile, &excluded_bytes)
        } else {
            Vec::new()
        };

        let mut token_excluded = excluded_bytes.clone();
        for ps in &protected_spans {
            if !is_plain_standard_token(&ps.text) {
                token_excluded.push((ps.start, ps.end));
            }
        }
        for st in &style_issues {
            token_excluded.push((st.start, st.end));
        }
        let token_excluded = merge_ranges(token_excluded);

        #[cfg(feature = "harper")]
        let harper_excluded = {
            let mut v = excluded_bytes.clone();
            for ps in &protected_spans {
                v.push((ps.start, ps.end));
            }
            for st in &style_issues {
                v.push((st.start, st.end));
            }
            merge_ranges(v)
        };

        let caps_obs = if rules.caps || rules.sentence_capitalization || include_caps_obs {
            Some(observe_caps_bytes(
                &self.spec,
                &self.culture_words,
                text,
                &excluded_bytes,
                |low| self.classify_inner(low, &dicts),
            ))
        } else {
            None
        };
        let starts = if rules.sentence_capitalization {
            caps_obs
                .as_ref()
                .map(|obs| strict_sentence_starts_bytes(&self.spec, text, obs, &excluded_bytes))
        } else {
            None
        };

        let mut issues: Vec<RawIssueByte> = Vec::new();
        let mut words: Vec<TokenWord> = Vec::new();

        for cap in token_re().captures_iter(text) {
            let full = cap.get(0).unwrap();
            let s = full.start();
            let e = full.end();
            if is_range_excluded(&token_excluded, s, e) {
                continue;
            }
            if let Some(m1) = cap.get(1) {
                let word_val = m1.as_str();
                let cls = self.classify_inner(word_val, &dicts);
                words.push(TokenWord {
                    value: word_val.to_string(),
                    start: s,
                    end: e,
                    cls,
                });
                let lower = spelling_key(word_val);
                if self.ignored_words.contains(&lower) {
                    continue;
                }
                let mut expected: Option<String> = None;
                if rules.culture
                    && word_val == lower
                    && !self.is_custom_or_extra(&lower)
                    && self.lookup_autofix(&lower).is_none()
                {
                    if self.culture_words.contains(&lower) {
                        expected = Some(title_case(&lower));
                    } else if let Some(ac) = self.spec.culture_allcaps.get(&lower) {
                        expected = Some(ac.clone());
                    } else if self.spec.culture_words.contains(&lower) {
                        expected = Some(title_case(&lower));
                    } else if let Some(cased) = self.spec.vocab_cased.get(&lower) {
                        // A cased vocabulary entry ("Walnut", "LED") never overrides a real lowercase
                        // dictionary word ("walnut", "led").
                        if !dicts.iter().any(|d| d.contains(&lower))
                            && !self.spec.vocab_lower.contains(&lower)
                        {
                            expected = Some(cased.clone());
                        }
                    }

                    if expected.is_none() && cls == "unknown" {
                        if let Some(name) = self.common_names_by_lower.get(&lower) {
                            expected = Some(name.clone());
                        } else {
                            let tc = title_case(&lower);
                            if self.dict_has_inner(&tc, &dicts) {
                                expected = Some(tc);
                            }
                        }
                    }
                    if expected.is_none() && cls == "misspelled" && lower.len() >= 3 {
                        let up = lower.to_ascii_uppercase();
                        if self.dict_has_inner(&up, &dicts) {
                            expected = Some(up);
                        }
                    }
                }

                if let Some(exp) = expected {
                    issues.push(RawIssueByte {
                        kind: "culture".into(),
                        value: word_val.to_string(),
                        start: s,
                        end: e,
                        classification: "culture".into(),
                        expected: Some(exp),
                        collapse_to: None,
                        region_fix: None,
                        context_fix: None,
                        context_suggestions: None,
                        norm: None,
                        distance: None,
                        phrase_words: None,
                        count: None,
                        caps_kind: None,
                        rule_id: None,
                        automatic: None,
                        message: None,
                    });
                } else if cls != "ok"
                    && ((cls == "misspelled" && rules.misspelled)
                        || (cls == "unknown" && rules.unknown))
                {
                    issues.push(RawIssueByte {
                        kind: "word".into(),
                        value: word_val.to_string(),
                        start: s,
                        end: e,
                        classification: cls.into(),
                        expected: None,
                        collapse_to: None,
                        region_fix: None,
                        context_fix: None,
                        context_suggestions: None,
                        norm: None,
                        distance: None,
                        phrase_words: None,
                        count: None,
                        caps_kind: None,
                        rule_id: None,
                        automatic: None,
                        message: None,
                    });
                } else if cls == "ok"
                    && starts
                        .as_ref()
                        .map_or(false, |st| st.contains(&s) || word_val == "i")
                {
                    issues.push(RawIssueByte {
                        kind: "capitalization".into(),
                        value: word_val.to_string(),
                        start: s,
                        end: e,
                        classification: "capitalization".into(),
                        expected: None,
                        collapse_to: None,
                        region_fix: None,
                        context_fix: None,
                        context_suggestions: None,
                        norm: None,
                        distance: None,
                        phrase_words: None,
                        count: None,
                        caps_kind: None,
                        rule_id: None,
                        automatic: None,
                        message: None,
                    });
                }
            } else if let Some(m2) = cap.get(2) {
                if rules.doublespace {
                    if let Some(collapse_to) = classify_space_run(text, s, m2.len()) {
                        issues.push(RawIssueByte {
                            kind: "doublespace".into(),
                            value: m2.as_str().to_string(),
                            start: s,
                            end: e,
                            classification: "doublespace".into(),
                            expected: None,
                            collapse_to: Some(collapse_to.to_string()),
                            region_fix: None,
                            context_fix: None,
                            context_suggestions: None,
                            norm: None,
                            distance: None,
                            phrase_words: None,
                            count: None,
                            caps_kind: None,
                            rule_id: None,
                            automatic: None,
                            message: None,
                        });
                    }
                }
            }
        }

        let include_fixes = opts.include_fixes.unwrap_or(true);
        let typing_span = opts
            .caret
            .and_then(|c_u16| word_at_caret_bytes(text, mapper.u16_to_byte(c_u16)))
            .map(|(s, e, _)| (s, e));

        #[allow(unused_mut)]
        let mut grammar_failure: Option<String> = None;

        if rules.misspelled && opts.enable_contextual_rules.unwrap_or(true) {
            self.attach_contextual_rules(text, &words, &mut issues, typing_span);
        }

        if rules.misspelled && include_fixes {
            self.attach_region_fixes(text, &words, &mut issues, &dicts, typing_span);
            self.attach_viterbi_fixes(text, &words, &mut issues, &dicts, typing_span);

            #[cfg(feature = "harper")]
            if opts.enable_harper.unwrap_or(false) && text.len() >= 4 {
                match crate::harper::lint_text_bytes(text, style_profile, mapper) {
                    Err(place) => grammar_failure = Some(place),
                    Ok(harper_issues) => {
                        let existing_spans: Vec<(usize, usize)> =
                            issues.iter().map(|it| (it.start, it.end)).collect();
                        for (hs, he, h) in harper_issues {
                            if h.suggestions.is_empty() {
                                continue;
                            }
                            if is_range_excluded(&harper_excluded, hs, he) {
                                continue;
                            }
                            if let Some((ts, te)) = typing_span {
                                if hs < te && he > ts {
                                    continue;
                                }
                            }
                            if existing_spans.iter().any(|&(s, e)| hs < e && he > s) {
                                continue;
                            }
                            let span_val = &text[hs..he];
                            let key = spelling_key(span_val);
                            if !key.is_empty() && self.ignored_words.contains(&key) {
                                continue;
                            }
                            if !span_val.chars().any(char::is_whitespace)
                                && self.is_custom_or_extra(&key)
                            {
                                continue;
                            }
                            let primary_text = &h.suggestions[0];
                            if primary_text == span_val {
                                continue;
                            }
                            let is_auto = crate::harper::is_harper_auto_rule(&h.rule);
                            issues.push(RawIssueByte {
                                kind: "grammar".into(),
                                value: span_val.to_string(),
                                start: hs,
                                end: he,
                                classification: "grammar".into(),
                                expected: None,
                                collapse_to: None,
                                region_fix: None,
                                context_fix: Some(RawFixByte {
                                    start: hs,
                                    end: he,
                                    to: primary_text.clone(),
                                    automatic: is_auto,
                                    viterbi: false,
                                    source: "harper_grammar",
                                    from: Some(span_val.to_string()),
                                }),
                                context_suggestions: Some(h.suggestions),
                                norm: None,
                                distance: None,
                                phrase_words: None,
                                count: None,
                                caps_kind: None,
                                rule_id: Some(h.rule),
                                automatic: Some(is_auto),
                                message: Some(h.message),
                            });
                        }
                    }
                }
            }
        }

        let existing_spans: Vec<(usize, usize)> =
            issues.iter().map(|it| (it.start, it.end)).collect();
        let (phrase_covered, phrase_issues) = if rules.echo {
            find_phrase_repetition_issues(
                text,
                &words,
                &excluded_bytes,
                &existing_spans,
                echo_window_words,
                &self.ignored_repeats,
            )
        } else {
            (HashSet::new(), Vec::new())
        };
        for pi in phrase_issues {
            issues.push(RawIssueByte {
                kind: pi.kind.into(),
                value: pi.value,
                start: pi.start,
                end: pi.end,
                classification: pi.kind.into(),
                expected: None,
                collapse_to: None,
                region_fix: None,
                context_fix: None,
                context_suggestions: None,
                norm: Some(pi.norm),
                distance: pi.distance,
                phrase_words: pi.phrase_words,
                count: pi.count,
                caps_kind: None,
                rule_id: None,
                automatic: None,
                message: None,
            });
        }

        if rules.echo || rules.obscure_repeat {
            let word_rep = find_word_repetition_issues(
                &self.spec,
                &words,
                rules.echo,
                rules.obscure_repeat,
                self.freq.is_some(),
                &phrase_covered,
                echo_window_words,
                echo_common_rank,
                obscure_rank,
                &self.repeat_exempt_words,
                &self.not_rare_words,
                &self.ignored_repeats,
                |n| self.rank_of(n),
            );
            for wr in word_rep {
                issues.push(RawIssueByte {
                    kind: wr.kind.into(),
                    value: wr.value,
                    start: wr.start,
                    end: wr.end,
                    classification: wr.kind.into(),
                    expected: None,
                    collapse_to: None,
                    region_fix: None,
                    context_fix: None,
                    context_suggestions: None,
                    norm: Some(wr.norm),
                    distance: wr.distance,
                    phrase_words: wr.phrase_words,
                    count: wr.count,
                    caps_kind: None,
                    rule_id: None,
                    automatic: None,
                    message: None,
                });
            }
        }

        if rules.terminal_punctuation {
            let trimmed = text.trim_end_matches(|c: char| {
                c.is_whitespace() || PLACEHOLDER_CHARS.contains(&c)
            });
            if !trimmed.is_empty() && !terminal_punct_re().is_match(trimmed) {
                if let Some((last_idx, last_ch)) = trimmed.char_indices().next_back() {
                    let last_end = last_idx + last_ch.len_utf8();
                    if !is_range_excluded(&token_excluded, last_idx, last_end) {
                        issues.push(RawIssueByte {
                            kind: "punctuation".into(),
                            value: last_ch.to_string(),
                            start: last_idx,
                            end: last_end,
                            classification: "punctuation".into(),
                            expected: None,
                            collapse_to: None,
                            region_fix: None,
                            context_fix: None,
                            context_suggestions: None,
                            norm: None,
                            distance: None,
                            phrase_words: None,
                            count: None,
                            caps_kind: None,
                            rule_id: None,
                            automatic: None,
                            message: None,
                        });
                    }
                }
            }
        }

        if rules.caps {
            if let Some(ref obs) = caps_obs {
                let flagged = merge_ranges(issues.iter().map(|it| (it.start, it.end)).collect());
                for dep in caps_departures_bytes(text, obs) {
                    if !is_range_excluded(&flagged, dep.start, dep.end) {
                        issues.push(RawIssueByte {
                            kind: "caps".into(),
                            value: dep.value,
                            start: dep.start,
                            end: dep.end,
                            classification: "caps".into(),
                            expected: Some(dep.expected),
                            collapse_to: None,
                            region_fix: None,
                            context_fix: None,
                            context_suggestions: None,
                            norm: None,
                            distance: None,
                            phrase_words: None,
                            count: None,
                            caps_kind: Some(dep.caps_kind.into()),
                            rule_id: None,
                            automatic: None,
                            message: None,
                        });
                    }
                }
            }
        }

        let had_style = !style_issues.is_empty();
        for st in style_issues {
            let src = if st.kind == KIND_STYLE_PREFERENCE {
                "style_preference"
            } else {
                "style_consistency"
            };
            issues.push(RawIssueByte {
                kind: st.kind.clone(),
                value: st.value.clone(),
                start: st.start,
                end: st.end,
                classification: st.classification,
                expected: Some(st.expected.clone()),
                collapse_to: None,
                region_fix: None,
                context_fix: Some(RawFixByte {
                    start: st.start,
                    end: st.end,
                    to: st.expected.clone(),
                    automatic: st.automatic,
                    viterbi: false,
                    source: src,
                    from: Some(st.value),
                }),
                context_suggestions: Some(vec![st.expected]),
                norm: None,
                distance: None,
                phrase_words: None,
                count: None,
                caps_kind: None,
                rule_id: Some(st.rule_id),
                automatic: Some(st.automatic),
                message: Some(st.message),
            });
        }
        if had_style {
            issues.sort_by_key(|it| (it.start, it.end));
        }

        if let Some((ts, te)) = typing_span {
            issues.retain(|it| {
                if it.start < ts || it.end > te {
                    return true;
                }
                !matches!(
                    it.kind.as_str(),
                    "word" | "grammar" | "culture" | "capitalization" | "caps"
                )
            });
        }

        Ok((issues, words, caps_obs, checkers, rules, grammar_failure))
    }

    // ---------- Canonical user-form styling & unified correction planner ----------

    fn apply_user_form_str(
        &self,
        text: &str,
        fix_start_byte: usize,
        to: &str,
        source: &str,
        dicts: &[&HunspellDict],
    ) -> String {
        if source == "personal_typo" || source == "PERSONAL_TYPO" {
            return to.to_string();
        }
        if self.custom_display.is_empty()
            && self.personal_form_index.custom_word_display.is_empty()
            && self.contact_display.is_empty()
        {
            return to.to_string();
        }
        let mut words_out = Vec::new();
        for w in to.split(' ') {
            let key = spelling_key(w);
            let form = self
                .custom_display
                .get(&key)
                .or_else(|| self.personal_form_index.custom_word_display.get(&key))
                .map(String::as_str)
                .or_else(|| {
                    if self.dict_has_inner(&key, dicts) {
                        None
                    } else {
                        self.contact_display
                            .get(&key)
                            .or_else(|| {
                                let letters: String =
                                    key.chars().filter(|c| c.is_ascii_alphabetic()).collect();
                                self.contact_by_letters.get(&letters)
                            })
                            .map(String::as_str)
                    }
                });
            match form {
                Some(f) => {
                    if w.contains('\u{2019}') && f.contains('\'') {
                        words_out.push(f.replace('\'', "\u{2019}"));
                    } else {
                        words_out.push(f.to_string());
                    }
                }
                None => words_out.push(w.to_string()),
            }
        }
        let phrase = words_out.join(" ");
        let orig_starts_upper = text
            .get(fix_start_byte..)
            .and_then(|s| s.chars().next())
            .map_or(false, char::is_uppercase);
        let fix_starts_upper = to.chars().next().map_or(false, char::is_uppercase);
        if orig_starts_upper && fix_starts_upper {
            with_first_capital(&phrase)
        } else {
            phrase
        }
    }

    fn plan_local_fix_bytes(
        &self,
        text: &str,
        opts: &AnalyzeOpts,
    ) -> Result<(String, Vec<PlannedEdit>, Vec<WordChangeDto>, usize, Option<String>), String> {
        let mut no_caret = opts.clone();
        no_caret.caret = None;
        no_caret.include_fixes = Some(true);
        let mapper = SpanMapper::new(text);
        let (raw, _, caps_obs, checkers, rules, grammar_failure) =
            self.analyze_core_bytes(text, &mapper, &no_caret, false)?;
        let dicts = self.spell_dicts_of(&checkers);
        let excluded_bytes = self.compute_excluded_bytes(text, &mapper, &no_caret);
        let starts: HashSet<usize> = if rules.sentence_capitalization {
            let obs = caps_obs.unwrap_or_else(|| {
                observe_caps_bytes(
                    &self.spec,
                    &self.culture_words,
                    text,
                    &excluded_bytes,
                    |low| self.classify_inner(low, &dicts),
                )
            });
            strict_sentence_starts_bytes(&self.spec, text, &obs, &excluded_bytes)
        } else {
            HashSet::new()
        };

        struct ByteEdit {
            start: usize,
            end: usize,
            to: String,
            spacing: bool,
            viterbi: bool,
            source: &'static str,
        }
        let mut edits: Vec<ByteEdit> = Vec::new();
        for issue in &raw {
            let mut edit: Option<ByteEdit> = None;
            if issue.kind == "word" && issue.classification == "misspelled" {
                if let Some(ref rf) = issue.region_fix {
                    if rf.automatic {
                        edit = Some(ByteEdit {
                            start: rf.start,
                            end: rf.end,
                            to: rf.to.clone(),
                            spacing: false,
                            viterbi: rf.viterbi,
                            source: rf.source,
                        });
                    }
                } else if let Some(ref cf) = issue.context_fix {
                    if cf.automatic {
                        edit = Some(ByteEdit {
                            start: cf.start,
                            end: cf.end,
                            to: cf.to.clone(),
                            spacing: false,
                            viterbi: cf.viterbi,
                            source: cf.source,
                        });
                    }
                } else if let Some((corr, src)) = self.pick_correction_inner(&issue.value, &dicts) {
                    edit = Some(ByteEdit {
                        start: issue.start,
                        end: issue.end,
                        to: corr,
                        spacing: false,
                        viterbi: false,
                        source: src,
                    });
                }
            } else if issue.kind == "grammar" {
                if let Some(ref cf) = issue.context_fix {
                    if cf.automatic {
                        edit = Some(ByteEdit {
                            start: cf.start,
                            end: cf.end,
                            to: cf.to.clone(),
                            spacing: false,
                            viterbi: false,
                            source: cf.source,
                        });
                    }
                }
            } else if issue.kind == "capitalization" {
                edit = Some(ByteEdit {
                    start: issue.start,
                    end: issue.end,
                    to: with_first_capital(&issue.value),
                    spacing: false,
                    viterbi: false,
                    source: "capitalization",
                });
            } else if issue.kind == "doublespace" {
                if let Some(ref ct) = issue.collapse_to {
                    edit = Some(ByteEdit {
                        start: issue.start,
                        end: issue.end,
                        to: ct.clone(),
                        spacing: true,
                        viterbi: false,
                        source: "double_space",
                    });
                }
            } else if issue.kind == KIND_STYLE_PREFERENCE
                && issue.automatic == Some(true)
                && issue.expected.is_some()
            {
                edit = Some(ByteEdit {
                    start: issue.start,
                    end: issue.end,
                    to: issue.expected.clone().unwrap(),
                    spacing: false,
                    viterbi: false,
                    source: "style_preference",
                });
            }

            if let Some(mut ed) = edit {
                if !ed.spacing && issue.kind == "word" {
                    ed.to = self.apply_user_form_str(text, ed.start, &ed.to, ed.source, &dicts);
                }
                if !ed.spacing && starts.contains(&ed.start) {
                    ed.to = with_first_capital(&ed.to);
                }
                edits.push(ed);
            }
        }

        edits.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
        let mut accepted: Vec<PlannedEdit> = Vec::new();
        let mut word_changes: Vec<WordChangeDto> = Vec::new();
        let mut space_runs = 0usize;
        let mut out_text = String::with_capacity(text.len());
        let mut end = 0usize;

        for ed in edits {
            if ed.start < end || ed.end <= ed.start || ed.end > text.len() {
                continue;
            }
            let slice = &text[ed.start..ed.end];
            if ed.to == slice {
                continue;
            }
            out_text.push_str(&text[end..ed.start]);
            out_text.push_str(&ed.to);
            let s16 = mapper.byte_to_u16(ed.start);
            let e16 = mapper.byte_to_u16(ed.end);
            if ed.spacing {
                space_runs += 1;
            } else {
                word_changes.push(WordChangeDto {
                    from: slice.to_string(),
                    to: ed.to.clone(),
                    offset: s16,
                });
            }
            accepted.push(PlannedEdit {
                start: s16,
                end: e16,
                to: ed.to,
                spacing: ed.spacing,
                viterbi: ed.viterbi,
                source: Some(ed.source.to_string()),
                from: Some(slice.to_string()),
            });
            end = ed.end;
        }
        out_text.push_str(&text[end..]);

        Ok((out_text, accepted, word_changes, space_runs, grammar_failure))
    }

    // ---------- Public Web-facing analysis & localFix ----------

    pub fn analyze_web(&self, text: &str, opts: &AnalyzeOpts) -> Result<Vec<WebIssueDto>, String> {
        let mapper = SpanMapper::new(text);
        let (raw, _, _, _, _, _) = self.analyze_core_bytes(text, &mapper, opts, false)?;
        Ok(raw
            .into_iter()
            .map(|it| WebIssueDto {
                kind: it.kind,
                value: it.value,
                start: mapper.byte_to_u16(it.start),
                end: mapper.byte_to_u16(it.end),
                classification: Some(it.classification),
                expected: it.expected,
                collapse_to: it.collapse_to,
                region_fix: it.region_fix.map(|rf| SpanFix {
                    start: mapper.byte_to_u16(rf.start),
                    end: mapper.byte_to_u16(rf.end),
                    to: rf.to,
                    automatic: rf.automatic,
                    viterbi: rf.viterbi,
                    source: Some(rf.source.to_string()),
                    from: rf.from,
                }),
                context_fix: it.context_fix.map(|cf| SpanFix {
                    start: mapper.byte_to_u16(cf.start),
                    end: mapper.byte_to_u16(cf.end),
                    to: cf.to,
                    automatic: cf.automatic,
                    viterbi: cf.viterbi,
                    source: Some(cf.source.to_string()),
                    from: cf.from,
                }),
                context_suggestions: it.context_suggestions,
                norm: it.norm,
                distance: it.distance,
                phrase_words: it.phrase_words,
                count: it.count,
                caps_kind: it.caps_kind,
                rule_id: it.rule_id,
                automatic: it.automatic,
                message: it.message,
            })
            .collect())
    }

    pub fn nearest_misspelling_behind(
        &self,
        text: &str,
        caret_u16: usize,
        opts: &AnalyzeOpts,
    ) -> Result<Option<WebIssueDto>, String> {
        let mut no_caret = opts.clone();
        no_caret.caret = None;
        let issues = self.analyze_web(text, &no_caret)?;
        let mut best: Option<WebIssueDto> = None;
        for iss in issues {
            if iss.kind != "word" || iss.classification.as_deref() != Some("misspelled") {
                continue;
            }
            if iss.start > caret_u16 {
                continue;
            }
            if best.as_ref().map_or(true, |b| iss.start > b.start) {
                best = Some(iss);
            }
        }
        Ok(best)
    }

    pub fn local_fix_web(&self, text: &str, opts: &AnalyzeOpts) -> Result<LocalFixResult, String> {
        let (out_text, edits, word_changes, space_runs, grammar_failure) =
            self.plan_local_fix_bytes(text, opts)?;
        Ok(LocalFixResult {
            text: out_text,
            word_changes,
            space_runs,
            edits,
            grammar_failure,
        })
    }

    // ---------- Android grouped analysis & IME helpers ----------

    #[cfg(feature = "android-api")]
    fn source_enum_name(src: &str) -> &'static str {
        match src {
            "common_typo" => "COMMON_TYPO",
            "personal_typo" => "PERSONAL_TYPO",
            "single_word" => "SINGLE_WORD",
            "region_pair" => "REGION_PAIR",
            "viterbi_phrase" => "VITERBI_PHRASE",
            "contextual_bigram" => "CONTEXTUAL_BIGRAM",
            "contextual_rule" => "CONTEXTUAL_RULE",
            "harper_grammar" => "HARPER_GRAMMAR",
            "culture" => "CULTURE",
            "capitalization" => "CAPITALIZATION",
            "double_space" => "DOUBLE_SPACE",
            "caps_style" => "CAPS_STYLE",
            "style_preference" => "STYLE_PREFERENCE",
            "style_consistency" => "STYLE_CONSISTENCY",
            _ => "UNKNOWN",
        }
    }

    #[cfg(feature = "android-api")]
    fn section_order_android(kind: &str, classification: &str) -> i32 {
        match (kind, classification) {
            ("word", "misspelled") => 0,
            ("grammar", _) => 1,
            (KIND_STYLE_PREFERENCE, _) | (KIND_STYLE_CONSISTENCY, _) => 2,
            ("word", "unknown") => 3,
            ("culture", _) => 3,
            ("echo", _) => 4,
            ("obscure", _) => 5,
            ("capitalization", _) => 6,
            ("punctuation", _) => 7,
            ("caps", _) => 8,
            ("doublespace", _) => 9,
            _ => 10,
        }
    }

    #[cfg(feature = "android-api")]
    fn apply_user_form(
        &self,
        text: &str,
        fix_start_byte: usize,
        fix: AndroidFix,
        dicts: &[&HunspellDict],
    ) -> AndroidFix {
        let final_to = self.apply_user_form_str(text, fix_start_byte, &fix.to, &fix.source, dicts);
        AndroidFix { to: final_to, ..fix }
    }

    #[cfg(feature = "android-api")]
    fn build_android_word_suggestions(
        &self,
        text: &str,
        mapper: &SpanMapper,
        issue: &RawIssueByte,
        dicts: &[&HunspellDict],
    ) -> (Option<AndroidFix>, Vec<AndroidFix>) {
        let mut list: Vec<(usize, AndroidFix)> = Vec::with_capacity(5);
        let mut seen: HashSet<String> = HashSet::with_capacity(8);

        let mut push = |start_b: usize,
                        end_b: usize,
                        to: String,
                        automatic: bool,
                        viterbi: bool,
                        src: &str,
                        from_opt: Option<String>| {
            if to.is_empty() || list.len() >= 5 {
                return;
            }
            let s16 = mapper.byte_to_u16(start_b);
            let e16 = mapper.byte_to_u16(end_b);
            let k = format!("{s16}:{e16}:{}", spelling_key(&to));
            if seen.insert(k) {
                let safe_from = from_opt.unwrap_or_else(|| {
                    if start_b <= end_b && end_b <= text.len() {
                        text[start_b..end_b].to_string()
                    } else {
                        issue.value.clone()
                    }
                });
                list.push((
                    start_b,
                    AndroidFix {
                        start: s16,
                        end: e16,
                        to,
                        automatic,
                        viterbi,
                        source: Self::source_enum_name(src).to_string(),
                        from: Some(safe_from),
                    },
                ));
            }
        };

        if let Some(ref rf) = issue.region_fix {
            push(
                rf.start,
                rf.end,
                rf.to.clone(),
                rf.automatic,
                rf.viterbi,
                rf.source,
                rf.from.clone(),
            );
        }
        if let Some(ref cf) = issue.context_fix {
            push(
                cf.start,
                cf.end,
                cf.to.clone(),
                cf.automatic,
                cf.viterbi,
                cf.source,
                cf.from.clone(),
            );
        }
        let ctx_src = issue
            .context_fix
            .as_ref()
            .map(|c| c.source)
            .unwrap_or("contextual_bigram");
        if let Some(ref cs_list) = issue.context_suggestions {
            for cs in cs_list {
                push(
                    issue.start,
                    issue.end,
                    cs.clone(),
                    false,
                    false,
                    ctx_src,
                    Some(issue.value.clone()),
                );
            }
        }

        let preferred = if issue.classification == "misspelled" {
            self.pick_correction_inner(&issue.value, dicts)
                .map(|(p, src)| {
                    push(
                        issue.start,
                        issue.end,
                        p.clone(),
                        true,
                        false,
                        src,
                        Some(issue.value.clone()),
                    );
                    (p, src)
                })
        } else {
            None
        };

        // Surface a 1-tap (non-automatic) v/b/n-for-Space split for TitleCase unknowns ("Onlybslight" -> "Only slight")
        let unknown_split_fix: Option<(usize, AndroidFix)> = if issue.classification == "unknown"
            && is_title_case(&issue.value)
        {
            let lower = spelling_key(&issue.value);
            let max_c = 15_001.0_f64.ln();
            let vbn_split = self
                .split_candidates(&lower, dicts)
                .into_iter()
                .find(|sp| {
                    sp.via_bottom_key
                        && sp.dist == 1
                        && sp.parts.len() == 2
                        && sp.parts.iter().all(|p| {
                            (p == "a"
                                || p == "i"
                                || (p.len() >= 2 && !TINY_SPLIT_FILLERS.contains(&p.as_str())))
                                && self.word_freq_cost(p) <= max_c
                        })
                });
            if let Some(sp) = vbn_split {
                if self.edit_distance_1_words(&lower, dicts).is_empty() {
                    let styled = polish_pronoun_i(&correction_style(&issue.value, &sp.text));
                    push(
                        issue.start,
                        issue.end,
                        styled.clone(),
                        false,
                        false,
                        "single_word",
                        Some(issue.value.clone()),
                    );
                    Some((
                        issue.start,
                        AndroidFix {
                            start: mapper.byte_to_u16(issue.start),
                            end: mapper.byte_to_u16(issue.end),
                            to: styled,
                            automatic: false,
                            viterbi: false,
                            source: "SINGLE_WORD".into(),
                            from: Some(issue.value.clone()),
                        },
                    ))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        for raw_s in self.suggest_inner(&issue.value, 5, dicts) {
            push(
                issue.start,
                issue.end,
                raw_s,
                false,
                false,
                "single_word",
                Some(issue.value.clone()),
            );
        }

        drop(push);
        if list.is_empty() && issue.value.chars().count() > 1 && issue.value == issue.value.to_uppercase() {
            let mut chars = issue.value.chars();
            if let Some(first) = chars.next() {
                let title = format!("{first}{}", chars.as_str().to_lowercase());
                let s16 = mapper.byte_to_u16(issue.start);
                let e16 = mapper.byte_to_u16(issue.end);
                list.push((
                    issue.start,
                    AndroidFix {
                        start: s16,
                        end: e16,
                        to: title,
                        automatic: false,
                        viterbi: false,
                        source: "SINGLE_WORD".to_string(),
                        from: Some(issue.value.clone()),
                    },
                ));
            }
        }

        let best_raw: Option<(usize, AndroidFix)> = if issue.classification == "misspelled" {
            if let Some(ref rf) = issue.region_fix {
                if rf.automatic {
                    Some((
                        rf.start,
                        AndroidFix {
                            start: mapper.byte_to_u16(rf.start),
                            end: mapper.byte_to_u16(rf.end),
                            to: rf.to.clone(),
                            automatic: true,
                            viterbi: rf.viterbi,
                            source: Self::source_enum_name(rf.source).to_string(),
                            from: rf.from.clone(),
                        },
                    ))
                } else {
                    None
                }
            } else if let Some(ref cf) = issue.context_fix {
                if cf.automatic {
                    Some((
                        cf.start,
                        AndroidFix {
                            start: mapper.byte_to_u16(cf.start),
                            end: mapper.byte_to_u16(cf.end),
                            to: cf.to.clone(),
                            automatic: true,
                            viterbi: cf.viterbi,
                            source: Self::source_enum_name(cf.source).to_string(),
                            from: cf.from.clone(),
                        },
                    ))
                } else {
                    None
                }
            } else {
                preferred.map(|(p, src)| {
                    (
                        issue.start,
                        AndroidFix {
                            start: mapper.byte_to_u16(issue.start),
                            end: mapper.byte_to_u16(issue.end),
                            to: p,
                            automatic: true,
                            viterbi: false,
                            source: Self::source_enum_name(src).to_string(),
                            from: Some(issue.value.clone()),
                        },
                    )
                })
            }
        } else {
            unknown_split_fix
        };

        let best_final = best_raw.map(|(sb, f)| self.apply_user_form(text, sb, f, dicts));
        let suggs_final = list
            .into_iter()
            .map(|(sb, f)| self.apply_user_form(text, sb, f, dicts))
            .collect();
        (best_final, suggs_final)
    }

    #[cfg(feature = "android-api")]
    pub fn analyze_android(
        &self,
        text: &str,
        profile: &str,
        caret: Option<usize>,
        include_fixes: bool,
        include_caps: bool,
    ) -> Result<AndroidAnalysis, String> {
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            caret,
            include_fixes: Some(include_fixes),
            exclude_mode: Some("core".to_string()),
            enable_harper: Some(true),
            enable_contextual_rules: Some(true),
            ..AnalyzeOpts::default()
        };
        let mapper = SpanMapper::new(text);
        let (raw, words, caps_obs, checkers, _, grammar_failure) =
            self.analyze_core_bytes(text, &mapper, &opts, include_caps)?;
        let dicts = self.spell_dicts_of(&checkers);

        let mut counts = AndroidIssueCounts::default();
        let mut out: Vec<AndroidIssue> = Vec::with_capacity(raw.len());
        let mut repeat_order: Vec<String> = Vec::new();
        let mut repeat_groups: HashMap<String, Vec<RawIssueByte>> = HashMap::new();
        let mut seen_region_fixes: HashSet<String> = HashSet::new();

        for issue in raw {
            let sec_order = Self::section_order_android(&issue.kind, &issue.classification);
            match issue.kind.as_str() {
                "echo" | "obscure" => {
                    let norm_k = issue
                        .norm
                        .clone()
                        .unwrap_or_else(|| spelling_key(&issue.value));
                    let r_key = format!("{}:{norm_k}", issue.kind);
                    if !repeat_groups.contains_key(&r_key) {
                        repeat_order.push(r_key.clone());
                    }
                    repeat_groups.entry(r_key).or_default().push(issue);
                }
                "word" => {
                    let cls = issue.classification.clone();
                    let mut span_start_b = issue.start;
                    let mut span_end_b = issue.end;
                    let mut display_val = issue.value.clone();
                    if let Some(ref rf) = issue.region_fix {
                        if rf.end > rf.start {
                            let rf_key = format!("{}:{}:{}", rf.start, rf.end, rf.to);
                            if !seen_region_fixes.insert(rf_key) {
                                continue;
                            }
                            span_start_b = rf.start;
                            span_end_b = rf.end;
                            display_val = text[span_start_b..span_end_b].to_string();
                        }
                    }
                    if cls == "misspelled" {
                        counts.misspelled += 1;
                    } else {
                        counts.unknown += 1;
                    }
                    let (best_fix, suggestions) = if include_fixes {
                        self.build_android_word_suggestions(text, &mapper, &issue, &dicts)
                    } else {
                        (None, Vec::new())
                    };
                    let s16 = mapper.byte_to_u16(span_start_b);
                    let e16 = mapper.byte_to_u16(span_end_b);
                    out.push(AndroidIssue {
                        id: format!("{cls}:{s16}:{e16}:{display_val}"),
                        kind: "word".into(),
                        classification: cls,
                        norm: Some(spelling_key(&display_val)),
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: display_val.clone(),
                        }],
                        value: display_val,
                        start: s16,
                        end: e16,
                        best_fix,
                        suggestions,
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                "grammar" => {
                    counts.grammar += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    let primary = issue.context_fix.as_ref().map(|cf| AndroidFix {
                        start: s16,
                        end: e16,
                        to: cf.to.clone(),
                        automatic: cf.automatic,
                        viterbi: false,
                        source: "HARPER_GRAMMAR".into(),
                        from: Some(issue.value.clone()),
                    });
                    let mut all_suggs = Vec::with_capacity(4);
                    let mut seen_s = HashSet::new();
                    if let Some(ref p) = primary {
                        seen_s.insert(p.to.clone());
                        all_suggs.push(p.clone());
                    }
                    if let Some(ref cs) = issue.context_suggestions {
                        for s in cs {
                            if all_suggs.len() >= 4 {
                                break;
                            }
                            if seen_s.insert(s.clone()) {
                                all_suggs.push(AndroidFix {
                                    start: s16,
                                    end: e16,
                                    to: s.clone(),
                                    automatic: false,
                                    viterbi: false,
                                    source: "HARPER_GRAMMAR".into(),
                                    from: Some(issue.value.clone()),
                                });
                            }
                        }
                    }
                    out.push(AndroidIssue {
                        id: format!("grammar:{s16}:{e16}:{}", issue.value),
                        kind: "grammar".into(),
                        classification: "grammar".into(),
                        norm: Some(spelling_key(&issue.value)),
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: primary,
                        suggestions: all_suggs,
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: issue.message,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                KIND_STYLE_PREFERENCE | KIND_STYLE_CONSISTENCY => {
                    counts.style += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    let fix = issue.context_fix.as_ref().map(|cf| AndroidFix {
                        start: s16,
                        end: e16,
                        to: cf.to.clone(),
                        automatic: cf.automatic,
                        viterbi: false,
                        source: Self::source_enum_name(cf.source).into(),
                        from: Some(issue.value.clone()),
                    });
                    let suggs = fix.iter().cloned().collect();
                    out.push(AndroidIssue {
                        id: format!("{}:{s16}:{e16}:{}", issue.kind, issue.value),
                        kind: issue.kind,
                        classification: issue.classification,
                        norm: Some(spelling_key(&issue.value)),
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: fix,
                        suggestions: suggs,
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: issue.message,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                "culture" => {
                    counts.culture += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    let exp = issue
                        .expected
                        .unwrap_or_else(|| title_case(&issue.value));
                    let fix = AndroidFix {
                        start: s16,
                        end: e16,
                        to: exp,
                        automatic: true,
                        viterbi: false,
                        source: "CULTURE".into(),
                        from: Some(issue.value.clone()),
                    };
                    out.push(AndroidIssue {
                        id: format!("culture:{s16}:{e16}:{}", issue.value),
                        kind: "culture".into(),
                        classification: "culture".into(),
                        norm: Some(spelling_key(&issue.value)),
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: Some(fix.clone()),
                        suggestions: vec![fix],
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                "capitalization" => {
                    counts.capitalization += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    let fix = AndroidFix {
                        start: s16,
                        end: e16,
                        to: with_first_capital(&issue.value),
                        automatic: true,
                        viterbi: false,
                        source: "CAPITALIZATION".into(),
                        from: Some(issue.value.clone()),
                    };
                    out.push(AndroidIssue {
                        id: format!("capitalization:{s16}:{e16}"),
                        kind: "capitalization".into(),
                        classification: "capitalization".into(),
                        norm: Some(spelling_key(&issue.value)),
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: Some(fix.clone()),
                        suggestions: vec![fix],
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                "doublespace" => {
                    counts.doublespace += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    let to = issue.collapse_to.unwrap_or_else(|| " ".into());
                    let fix = AndroidFix {
                        start: s16,
                        end: e16,
                        to,
                        automatic: true,
                        viterbi: false,
                        source: "DOUBLE_SPACE".into(),
                        from: Some(issue.value.clone()),
                    };
                    out.push(AndroidIssue {
                        id: format!("doublespace:{s16}:{e16}"),
                        kind: "doublespace".into(),
                        classification: "doublespace".into(),
                        norm: None,
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: Some(fix.clone()),
                        suggestions: vec![fix],
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                "caps" => {
                    counts.caps += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    let fix = issue.expected.map(|exp| AndroidFix {
                        start: s16,
                        end: e16,
                        to: exp,
                        automatic: true,
                        viterbi: false,
                        source: "CAPS_STYLE".into(),
                        from: Some(issue.value.clone()),
                    });
                    let suggs = fix.iter().cloned().collect();
                    out.push(AndroidIssue {
                        id: format!("caps:{s16}:{e16}"),
                        kind: "caps".into(),
                        classification: "caps".into(),
                        norm: None,
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: fix,
                        suggestions: suggs,
                        distance: None,
                        phrase_words: None,
                        caps_kind: issue.caps_kind,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                "punctuation" => {
                    counts.punctuation += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    out.push(AndroidIssue {
                        id: format!("punctuation:{s16}:{e16}"),
                        kind: "punctuation".into(),
                        classification: "punctuation".into(),
                        norm: None,
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: None,
                        suggestions: Vec::new(),
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
                _ => {
                    counts.other += 1;
                    let s16 = mapper.byte_to_u16(issue.start);
                    let e16 = mapper.byte_to_u16(issue.end);
                    out.push(AndroidIssue {
                        id: format!("{}:{s16}:{e16}", issue.kind),
                        kind: issue.kind,
                        classification: issue.classification,
                        norm: None,
                        occurrences: vec![AndroidSpan {
                            start: s16,
                            end: e16,
                            value: issue.value.clone(),
                        }],
                        value: issue.value,
                        start: s16,
                        end: e16,
                        best_fix: None,
                        suggestions: Vec::new(),
                        distance: None,
                        phrase_words: None,
                        caps_kind: None,
                        message: None,
                        count: 1,
                        section_order: sec_order,
                    });
                }
            }
        }

        for r_key in repeat_order {
            let Some(group) = repeat_groups.remove(&r_key) else {
                continue;
            };
            let Some(first) = group.first() else {
                continue;
            };
            if first.kind == "echo" {
                counts.echo += 1;
            } else {
                counts.obscure += 1;
            }
            let s16 = mapper.byte_to_u16(first.start);
            let e16 = mapper.byte_to_u16(first.end);
            let occs: Vec<AndroidSpan> = group
                .iter()
                .map(|g| AndroidSpan {
                    start: mapper.byte_to_u16(g.start),
                    end: mapper.byte_to_u16(g.end),
                    value: g.value.clone(),
                })
                .collect();
            let sec = Self::section_order_android(&first.kind, &first.classification);
            out.push(AndroidIssue {
                id: r_key,
                kind: first.kind.clone(),
                classification: first.classification.clone(),
                value: first.value.clone(),
                norm: Some(
                    first
                        .norm
                        .clone()
                        .unwrap_or_else(|| spelling_key(&first.value)),
                ),
                start: s16,
                end: e16,
                best_fix: None,
                suggestions: Vec::new(),
                occurrences: occs,
                distance: first.distance,
                phrase_words: first.phrase_words,
                caps_kind: None,
                message: None,
                count: group.len(),
                section_order: sec,
            });
        }

        out.sort_by_key(|it| (it.section_order, it.start));

        let caps = if include_caps {
            match caps_obs {
                Some(ref obs) => build_caps_report(&self.spec, text, &mapper, obs),
                None => CapsReport {
                    starts: crate::caps::CapsStartsCount {
                        upper: 0,
                        lower: 0,
                        neutral: 0,
                    },
                    gaps: crate::caps::CapsGapsCount {
                        one: 0,
                        two: 0,
                        more: 0,
                    },
                    start_case: None,
                    gap_width: None,
                    consistent: true,
                    styles: Vec::new(),
                },
            }
        } else {
            CapsReport {
                starts: crate::caps::CapsStartsCount {
                    upper: 0,
                    lower: 0,
                    neutral: 0,
                },
                gaps: crate::caps::CapsGapsCount {
                    one: 0,
                    two: 0,
                    more: 0,
                },
                start_case: None,
                gap_width: None,
                consistent: true,
                styles: Vec::new(),
            }
        };

        Ok(AndroidAnalysis {
            issues: out,
            caps,
            counts,
            word_count: words.len(),
            grammar_failure,
        })
    }

    #[cfg(feature = "android-api")]
    pub fn backward_fix_from_android_issues(
        text: &str,
        issues: &[AndroidIssue],
        backward_caret_u16: usize,
    ) -> AndroidBackwardFix {
        let empty = || AndroidBackwardFix {
            found: false,
            issue_id: None,
            start: 0,
            end: 0,
            from: String::new(),
            to: String::new(),
            automatic: false,
            viterbi: false,
            source: "UNKNOWN".into(),
            alternatives: Vec::new(),
        };
        if text.is_empty() || issues.is_empty() {
            return empty();
        }
        let mut best: Option<&AndroidIssue> = None;
        for iss in issues {
            if iss.kind != "word" && iss.kind != "grammar" {
                continue;
            }
            if iss.classification != "misspelled" && iss.best_fix.is_none() {
                continue;
            }
            if iss.start > backward_caret_u16 {
                continue;
            }
            if best.map_or(true, |b| iss.start > b.start) {
                best = Some(iss);
            }
        }
        let Some(target) = best else { return empty() };
        let Some(primary) = target.best_fix.as_ref().or_else(|| target.suggestions.first()) else {
            return empty();
        };
        let mapper = SpanMapper::new(text);
        let bs = mapper.u16_to_byte(primary.start);
        let be = mapper.u16_to_byte(primary.end);
        let from_str = if bs <= be && be <= text.len() {
            text[bs..be].to_string()
        } else {
            target.value.clone()
        };
        let primary_key = format!(
            "{}:{}:{}",
            primary.start,
            primary.end,
            spelling_key(&primary.to)
        );
        let mut alternatives = Vec::with_capacity(4);
        for cand in &target.suggestions {
            if alternatives.len() >= 4 {
                break;
            }
            let k = format!("{}:{}:{}", cand.start, cand.end, spelling_key(&cand.to));
            if k != primary_key {
                alternatives.push(cand.clone());
            }
        }
        AndroidBackwardFix {
            found: true,
            issue_id: Some(target.id.clone()),
            start: primary.start,
            end: primary.end,
            from: from_str,
            to: primary.to.clone(),
            automatic: primary.automatic,
            viterbi: primary.viterbi,
            source: primary.source.clone(),
            alternatives,
        }
    }

    #[cfg(feature = "android-api")]
    pub fn analyze_for_ime(
        &self,
        text: &str,
        profile: &str,
        caret: Option<usize>,
        backward_caret: usize,
        include_caps: bool,
    ) -> Result<AndroidImeCheck, String> {
        let analysis = self.analyze_android(text, profile, caret, true, include_caps)?;
        let backward_fix =
            Self::backward_fix_from_android_issues(text, &analysis.issues, backward_caret);
        Ok(AndroidImeCheck {
            analysis,
            backward_fix,
        })
    }

    /// Projects the canonical byte-coordinate correction plan into `AndroidLocalFixPlan`,
    /// preserving `grammar_failure` so callers know when Harper grammar checking was incomplete.
    #[cfg(feature = "android-api")]
    pub fn plan_local_fix_android(
        &self,
        text: &str,
        profile: &str,
    ) -> Result<AndroidLocalFixPlan, String> {
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            exclude_mode: Some("core".to_string()),
            enable_harper: Some(true),
            enable_contextual_rules: Some(true),
            ..AnalyzeOpts::default()
        };
        let (out_text, planned, word_changes, space_runs, grammar_failure) =
            self.plan_local_fix_bytes(text, &opts)?;
        let edits = planned
            .into_iter()
            .map(|ed| AndroidFix {
                start: ed.start,
                end: ed.end,
                to: ed.to,
                automatic: true,
                viterbi: ed.viterbi,
                source: Self::source_enum_name(ed.source.as_deref().unwrap_or("")).to_string(),
                from: ed.from,
            })
            .collect();
        Ok(AndroidLocalFixPlan {
            text: out_text,
            edits,
            word_change_count: word_changes.len(),
            space_runs,
            grammar_failure,
        })
    }

    // ---------- Caps, Repetition, Origins, Thesaurus, Style, Snippets ----------

    pub fn caps_start_case(&self, word: &str, opts: Option<&AnalyzeOpts>) -> Result<&'static str, String> {
        let dicts = self.dicts_for_opts(opts)?;
        Ok(caps_start_case(
            &self.spec,
            &self.culture_words,
            word,
            |low| self.classify_inner(low, &dicts),
        ))
    }

    pub fn caps_observations(&self, text: &str, opts: &AnalyzeOpts) -> Result<CapsObservationsDto, String> {
        let dicts = self.dicts_for_opts(Some(opts))?;
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        let obs = observe_caps_bytes(&self.spec, &self.culture_words, text, &excluded, |low| {
            self.classify_inner(low, &dicts)
        });
        Ok(obs_to_dto(&obs, &mapper))
    }

    pub fn caps_report(&self, text: &str, opts: &AnalyzeOpts) -> Result<CapsReport, String> {
        let dicts = self.dicts_for_opts(Some(opts))?;
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        let obs = observe_caps_bytes(&self.spec, &self.culture_words, text, &excluded, |low| {
            self.classify_inner(low, &dicts)
        });
        Ok(build_caps_report(&self.spec, text, &mapper, &obs))
    }

    pub fn caps_changes(
        &self,
        text: &str,
        style_id: &str,
        opts: &AnalyzeOpts,
    ) -> Result<Vec<CapsChange>, String> {
        let style = caps_style(&self.spec, style_id)?;
        let dicts = self.dicts_for_opts(Some(opts))?;
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        let obs = observe_caps_bytes(&self.spec, &self.culture_words, text, &excluded, |low| {
            self.classify_inner(low, &dicts)
        });
        Ok(caps_changes_u16(text, &mapper, &obs, style))
    }

    pub fn apply_caps_changes(text: &str, changes: &[CapsChange]) -> Result<String, String> {
        apply_caps_changes_u16(text, changes)
    }

    pub fn convert_caps(
        &self,
        text: &str,
        style_id: &str,
        opts: &AnalyzeOpts,
    ) -> Result<(String, Vec<CapsChange>), String> {
        let changes = self.caps_changes(text, style_id, opts)?;
        let converted = apply_caps_changes_u16(text, &changes)?;
        Ok((converted, changes))
    }

    pub fn caps_departures(&self, text: &str, opts: &AnalyzeOpts) -> Result<Vec<WebIssueDto>, String> {
        let dicts = self.dicts_for_opts(Some(opts))?;
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        let obs = observe_caps_bytes(&self.spec, &self.culture_words, text, &excluded, |low| {
            self.classify_inner(low, &dicts)
        });
        Ok(caps_departures_bytes(text, &obs)
            .into_iter()
            .map(|c| WebIssueDto {
                kind: "caps".into(),
                value: c.value,
                start: mapper.byte_to_u16(c.start),
                end: mapper.byte_to_u16(c.end),
                classification: Some("caps".into()),
                expected: Some(c.expected),
                collapse_to: None,
                region_fix: None,
                context_fix: None,
                context_suggestions: None,
                norm: None,
                distance: None,
                phrase_words: None,
                count: None,
                caps_kind: Some(c.caps_kind.into()),
                rule_id: None,
                automatic: None,
                message: None,
            })
            .collect())
    }

    pub fn concordance(&self, text: &str, word: &str, opts: &AnalyzeOpts) -> ConcordanceResult {
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        build_concordance(text, word, &mapper, &excluded)
    }

    pub fn repetition_report(
        &self,
        text: &str,
        min_length: usize,
        limit: usize,
        opts: &AnalyzeOpts,
    ) -> RepetitionReport {
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        build_repetition_report(
            text,
            &mapper,
            &excluded,
            min_length,
            limit,
            self.freq.is_some(),
            self.obscure_rank,
            &self.repeat_exempt_words,
            &self.not_rare_words,
            &self.ignored_repeats,
            |k| self.rank_of(k),
        )
    }

    pub fn word_origin(&self, word: &str) -> Option<OriginMeta> {
        self.origins
            .as_ref()
            .and_then(|o| o.word_origin(&self.spec, word))
            .cloned()
    }

    pub fn anglo_suggestions(&self, word: &str) -> Vec<String> {
        self.origins
            .as_ref()
            .map(|o| o.anglo_suggestions(word))
            .unwrap_or_default()
    }

    pub fn origin_report(&self, text: &str, opts: &AnalyzeOpts) -> OriginReport {
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        build_origin_report(
            &self.spec,
            self.origins.as_ref(),
            text,
            &mapper,
            &excluded,
            &self.ignored_origin_suggestions,
            &self.custom_words,
            &self.extra_words,
        )
    }

    pub fn origin_marks(
        &self,
        text: &str,
        opts: &AnalyzeOpts,
        existing_issue_u16_spans: Option<&[[usize; 2]]>,
    ) -> Result<Vec<OriginMark>, String> {
        if self.origins.is_none() {
            return Ok(Vec::new());
        }
        let checkers = self.resolve_checkers(opts)?;
        let rules = Self::rules_from_checkers(&checkers);
        if !rules.origin && !opts.force.unwrap_or(false) {
            return Ok(Vec::new());
        }
        let mapper = SpanMapper::new(text);
        let occupied_bytes = if let Some(spans) = existing_issue_u16_spans {
            let pairs: Vec<(usize, usize)> = spans.iter().map(|s| (s[0], s[1])).collect();
            merge_ranges(mapper.u16_ranges_to_byte(&pairs))
        } else {
            let mut no_fix = opts.clone();
            no_fix.include_fixes = Some(false);
            let (raw, _, _, _, _, _) = self.analyze_core_bytes(text, &mapper, &no_fix, false)?;
            merge_ranges(raw.into_iter().map(|it| (it.start, it.end)).collect())
        };
        let excluded_bytes = self.compute_excluded_bytes(text, &mapper, opts);
        let dicts = self.spell_dicts_of(&checkers);
        let origins = self.origins.as_ref().unwrap();
        let filter_groups = opts.origin_groups.as_deref();

        let mut marks = Vec::new();
        for m in word_re().find_iter(text) {
            let s = m.start();
            let e = m.end();
            if is_range_excluded(&excluded_bytes, s, e) || is_range_excluded(&occupied_bytes, s, e)
            {
                continue;
            }
            if self.classify_inner(m.as_str(), &dicts) != "ok" {
                continue;
            }
            let Some(info) = origins.word_origin(&self.spec, m.as_str()) else {
                continue;
            };
            if let Some(fg) = filter_groups {
                if !fg.is_empty() && !fg.iter().any(|g| g == &info.group) {
                    continue;
                }
            }
            marks.push(OriginMark {
                kind: "origin".into(),
                value: m.as_str().to_string(),
                start: mapper.byte_to_u16(s),
                end: mapper.byte_to_u16(e),
                origin_code: info.code.clone(),
                origin_label: info.label.clone(),
                origin_group: info.group.clone(),
                germanic: info.germanic,
            });
        }
        Ok(marks)
    }

    pub fn word_ancestry(&self, word: &str) -> Option<WordAncestry> {
        if let Some(ref thes) = self.thesaurus {
            return thes.word_ancestry(&self.spec, self.origins.as_ref(), word);
        }
        let info = self.word_origin(word)?;
        Some(WordAncestry {
            code: info.code.clone(),
            label: info.label.clone(),
            group: info.group.clone(),
            germanic: info.germanic,
            deep_code: info.code,
            deep_label: info.label,
            ancestry: String::new(),
        })
    }

    pub fn lookup_synonyms(
        &self,
        word: &str,
        prev_word: &str,
    ) -> Result<Option<SynonymLookupResult>, String> {
        let Some(ref thes) = self.thesaurus else {
            return Err("McPhee: thesaurus is not loaded yet; call loadThesaurus() first".into());
        };
        Ok(thes.lookup_synonyms(&self.spec, self.origins.as_ref(), word, prev_word, |w| {
            self.rank_of(w)
        }))
    }

    pub fn normalize_contextual_synonyms_raw(
        &self,
        target_word: &str,
        raw_llm_text: &str,
    ) -> Result<Option<Vec<SynonymGroup>>, String> {
        let Some(ref thes) = self.thesaurus else {
            return Err("McPhee: thesaurus is not loaded yet; call loadThesaurus() first".into());
        };
        let Some(payload) = parse_json_block_from_llm_text(raw_llm_text) else {
            return Ok(None);
        };
        Ok(Some(thes.normalize_contextual_synonyms(
            &self.spec,
            self.origins.as_ref(),
            target_word,
            &payload,
        )))
    }

    pub fn normalize_contextual_synonyms_value(
        &self,
        target_word: &str,
        payload: &serde_json::Value,
    ) -> Result<Vec<SynonymGroup>, String> {
        let Some(ref thes) = self.thesaurus else {
            return Err("McPhee: thesaurus is not loaded yet; call loadThesaurus() first".into());
        };
        Ok(thes.normalize_contextual_synonyms(
            &self.spec,
            self.origins.as_ref(),
            target_word,
            payload,
        ))
    }

    pub fn find_protected_spans(&self, text: &str, opts: &AnalyzeOpts) -> Vec<ProtectedFormSpan> {
        let mapper = SpanMapper::new(text);
        let excluded = self.compute_excluded_bytes(text, &mapper, opts);
        self.personal_form_index
            .find_protected_spans_bytes(text, &excluded)
            .into_iter()
            .map(|s| ProtectedFormSpan {
                start: mapper.byte_to_u16(s.start),
                end: mapper.byte_to_u16(s.end),
                text: s.text,
                form: s.form,
            })
            .collect()
    }

    pub fn validate_style(bundle: &PersonalStyleBundle) -> StyleValidationResult {
        validate_personal_style(bundle)
    }

    pub fn match_snippets(&self, prefix: &str, allow_private: bool) -> Vec<SnippetEntry> {
        let key = spelling_key(prefix.trim());
        if key.is_empty() {
            return Vec::new();
        }
        let mut matched: Vec<(String, SnippetEntry)> = self
            .snippets
            .iter()
            .filter_map(|s| {
                if s.is_private && !allow_private {
                    return None;
                }
                let tk = spelling_key(&s.trigger);
                if tk == key || tk.starts_with(&key) {
                    Some((tk, s.clone()))
                } else {
                    None
                }
            })
            .collect();
        matched.sort_by(|(ka, _), (kb, _)| {
            let ea = usize::from(*ka != key);
            let eb = usize::from(*kb != key);
            ea.cmp(&eb)
                .then_with(|| ka.len().cmp(&kb.len()))
                .then_with(|| ka.cmp(kb))
        });
        matched.into_iter().map(|(_, s)| s).collect()
    }

    pub fn ignore_repeat(&mut self, value: &str) {
        let k = repeat_key(value);
        if !k.is_empty() {
            self.ignored_repeats.insert(k);
        }
    }

    pub fn mark_not_rare(&mut self, word: &str) {
        let k = plural_key(&norm_word(word));
        if !k.is_empty() {
            self.not_rare_words.insert(k);
        }
    }

    pub fn unmark_not_rare(&mut self, word: &str) {
        let k = plural_key(&norm_word(word));
        self.not_rare_words.remove(&k);
    }

    pub fn mark_repeat_exempt(&mut self, word: &str) {
        let k = plural_key(&norm_word(word));
        if !k.is_empty() {
            self.repeat_exempt_words.insert(k);
        }
    }

    pub fn unmark_repeat_exempt(&mut self, word: &str) {
        let k = plural_key(&norm_word(word));
        self.repeat_exempt_words.remove(&k);
    }
}
