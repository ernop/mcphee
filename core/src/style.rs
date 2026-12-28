use crate::text::spelling_key;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const VALID_STYLE_PROFILES: [&str; 3] = ["casual", "standard", "strict"];
pub const KIND_STYLE_PREFERENCE: &str = "style_preference";
pub const KIND_STYLE_CONSISTENCY: &str = "style_consistency";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersonalCustomWordRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub form: String,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersonalTypoRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub wrong: String,
    #[serde(default)]
    pub right: String,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersonalShorthandRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub expansion: String,
    #[serde(default = "default_chip")]
    pub activation: String,
    #[serde(default)]
    pub profiles: Vec<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted_at_ms: Option<i64>,
}

fn default_chip() -> String {
    "chip".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PreferredFormRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub profiles: Vec<String>,
    #[serde(default = "default_suggest")]
    pub mode: String,
    #[serde(default)]
    pub context_dependent: bool,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted_at_ms: Option<i64>,
}

fn default_suggest() -> String {
    "suggest".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub forms: Vec<String>,
    #[serde(default)]
    pub preferred_form: Option<String>,
    #[serde(default = "default_warn_mixed")]
    pub mode: String,
    #[serde(default)]
    pub profiles: Vec<String>,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted_at_ms: Option<i64>,
}

fn default_warn_mixed() -> String {
    "warn_mixed".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalStyleBundle {
    #[serde(default)]
    pub schema_version: Option<i32>,
    #[serde(default)]
    pub exported_at_ms: i64,
    #[serde(default)]
    pub custom_words: Vec<PersonalCustomWordRule>,
    #[serde(default)]
    pub personal_typos: Vec<PersonalTypoRule>,
    #[serde(default)]
    pub shorthands: Vec<PersonalShorthandRule>,
    #[serde(default)]
    pub preferred_forms: Vec<PreferredFormRule>,
    #[serde(default)]
    pub consistency_rules: Vec<ConsistencyRule>,
}

impl Default for PersonalStyleBundle {
    fn default() -> Self {
        Self {
            schema_version: Some(1),
            exported_at_ms: 0,
            custom_words: Vec::new(),
            personal_typos: Vec::new(),
            shorthands: Vec::new(),
            preferred_forms: Vec::new(),
            consistency_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleValidationError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleValidationResult {
    pub valid: bool,
    pub errors: Vec<StyleValidationError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectedFormSpan {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub form: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalStyleIssue {
    pub kind: String,
    pub classification: String,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub expected: String,
    pub automatic: bool,
    pub rule_id: String,
    pub message: String,
}

pub fn style_norm(s: &str) -> String {
    spelling_key(s.trim())
}

pub fn is_plain_standard_token(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut prev_apos = true;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_alphanumeric() || c == '_' {
            prev_apos = false;
        } else if c == '\'' || c == '\u{2019}' {
            if prev_apos || chars.peek().is_none() {
                return false;
            }
            prev_apos = true;
        } else {
            return false;
        }
    }
    true
}

pub fn normalize_profiles(profiles: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(3);
    for raw in profiles {
        let p = raw.trim().to_ascii_lowercase();
        if VALID_STYLE_PROFILES.contains(&p.as_str()) && seen.insert(p.clone()) {
            out.push(p);
        }
    }
    out
}

pub fn validate_personal_style(bundle: &PersonalStyleBundle) -> StyleValidationResult {
    let mut errors = Vec::new();
    match bundle.schema_version {
        Some(1) => {}
        Some(v) => {
            errors.push(StyleValidationError {
                code: "UNSUPPORTED_SCHEMA".to_string(),
                message: format!("Unsupported schemaVersion: {v}"),
                id: None,
            });
        }
        None => {
            errors.push(StyleValidationError {
                code: "UNSUPPORTED_SCHEMA".to_string(),
                message: "Missing required schemaVersion (expected 1).".to_string(),
                id: None,
            });
        }
    }

    let mut shorthand_by_profile: HashMap<String, String> = HashMap::new();
    for sh in bundle.shorthands.iter().filter(|s| s.deleted_at_ms.is_none()) {
        let trig_norm = style_norm(&sh.trigger);
        let exp = sh.expansion.trim();
        let profs = normalize_profiles(&sh.profiles);
        let opt_id = if sh.id.is_empty() { None } else { Some(sh.id.clone()) };
        if trig_norm.chars().count() < 2 || exp.is_empty() {
            errors.push(StyleValidationError {
                code: "INVALID_SHORTHAND".to_string(),
                message: "Shorthand requires trigger length >= 2 and non-empty expansion.".to_string(),
                id: opt_id,
            });
            continue;
        }
        if sh.activation != "chip" && sh.activation != "auto" {
            errors.push(StyleValidationError {
                code: "INVALID_ACTIVATION".to_string(),
                message: "Shorthand activation must be 'chip' or 'auto'.".to_string(),
                id: opt_id.clone(),
            });
        }
        if profs.is_empty() {
            errors.push(StyleValidationError {
                code: "INVALID_PROFILES".to_string(),
                message: "Shorthand must specify at least one valid profile.".to_string(),
                id: opt_id,
            });
            continue;
        }
        for prof in profs {
            let key = format!("{prof}:{trig_norm}");
            if shorthand_by_profile.contains_key(&key) {
                errors.push(StyleValidationError {
                    code: "DUPLICATE_SHORTHAND".to_string(),
                    message: format!("Duplicate shorthand trigger '{}' in profile '{prof}'.", sh.trigger),
                    id: opt_id.clone(),
                });
            } else {
                shorthand_by_profile.insert(
                    key,
                    if sh.id.is_empty() { trig_norm.clone() } else { sh.id.clone() },
                );
            }
        }
    }

    let mut edges_by_profile: HashMap<&'static str, HashMap<String, String>> = HashMap::new();
    for &p in &VALID_STYLE_PROFILES {
        edges_by_profile.insert(p, HashMap::new());
    }
    for pf in bundle.preferred_forms.iter().filter(|p| p.deleted_at_ms.is_none()) {
        let from_norm = style_norm(&pf.from);
        let to_norm = style_norm(&pf.to);
        let profs = normalize_profiles(&pf.profiles);
        let opt_id = if pf.id.is_empty() { None } else { Some(pf.id.clone()) };
        if from_norm.is_empty() || to_norm.is_empty() {
            errors.push(StyleValidationError {
                code: "INVALID_PREFERRED_RULE".to_string(),
                message: "Preferred form rule requires non-empty from and to.".to_string(),
                id: opt_id,
            });
            continue;
        }
        if from_norm == to_norm {
            errors.push(StyleValidationError {
                code: "SELF_MAPPING".to_string(),
                message: format!("Preferred form cannot map '{}' to itself.", pf.from),
                id: opt_id,
            });
            continue;
        }
        if pf.mode != "suggest" && pf.mode != "enforce" {
            errors.push(StyleValidationError {
                code: "INVALID_MODE".to_string(),
                message: "Preferred form mode must be 'suggest' or 'enforce'.".to_string(),
                id: opt_id.clone(),
            });
        }
        if pf.context_dependent && pf.mode == "enforce" {
            errors.push(StyleValidationError {
                code: "CONTEXT_DEPENDENT_ENFORCE".to_string(),
                message: format!(
                    "Context-dependent preferred form '{}' -> '{}' may only use mode='suggest'.",
                    pf.from, pf.to
                ),
                id: opt_id.clone(),
            });
        }
        if profs.is_empty() {
            errors.push(StyleValidationError {
                code: "INVALID_PROFILES".to_string(),
                message: "Preferred form rule must specify at least one valid profile.".to_string(),
                id: opt_id,
            });
            continue;
        }
        for prof in profs {
            let graph = edges_by_profile.get_mut(prof.as_str()).unwrap();
            if graph.contains_key(&from_norm) {
                errors.push(StyleValidationError {
                    code: "DUPLICATE_FROM".to_string(),
                    message: format!("Conflicting preferred form for '{}' in profile '{prof}'.", pf.from),
                    id: opt_id.clone(),
                });
            } else {
                graph.insert(from_norm.clone(), to_norm.clone());
            }
        }
    }

    // Cycle detection per profile on preferredForms directed graph.
    for &g_prof in &VALID_STYLE_PROFILES {
        let g = &edges_by_profile[g_prof];
        let mut state: HashMap<&str, u8> = HashMap::new();
        let mut nodes: Vec<&str> = g.keys().map(String::as_str).collect();
        nodes.sort_unstable();
        let mut found_cycle = false;
        for start_node in nodes {
            if found_cycle {
                break;
            }
            if state.contains_key(start_node) {
                continue;
            }
            let mut path_set: HashSet<&str> = HashSet::new();
            let mut cur = Some(start_node);
            while let Some(c) = cur {
                if !g.contains_key(c) {
                    break;
                }
                if path_set.contains(c) {
                    errors.push(StyleValidationError {
                        code: "CYCLE".to_string(),
                        message: format!(
                            "Preferred form rules form a cycle involving '{c}' in profile '{g_prof}'."
                        ),
                        id: None,
                    });
                    found_cycle = true;
                    break;
                }
                if state.get(c) == Some(&2) {
                    break;
                }
                path_set.insert(c);
                state.insert(c, 1);
                cur = g.get(c).map(String::as_str);
            }
            for k in path_set {
                state.insert(k, 2);
            }
        }
    }

    for cr in bundle.consistency_rules.iter().filter(|c| c.deleted_at_ms.is_none()) {
        let opt_id = if cr.id.is_empty() { None } else { Some(cr.id.clone()) };
        let mut form_set = HashSet::new();
        for f in &cr.forms {
            let fn_norm = style_norm(f);
            if !fn_norm.is_empty() {
                form_set.insert(fn_norm);
            }
        }
        if form_set.len() < 2 {
            errors.push(StyleValidationError {
                code: "INVALID_CONSISTENCY_FORMS".to_string(),
                message: "Consistency rule requires at least two distinct forms.".to_string(),
                id: opt_id.clone(),
            });
        }
        if cr.mode != "off" && cr.mode != "warn_mixed" && cr.mode != "require_preferred" {
            errors.push(StyleValidationError {
                code: "INVALID_MODE".to_string(),
                message: "Consistency rule mode must be 'off', 'warn_mixed', or 'require_preferred'."
                    .to_string(),
                id: opt_id.clone(),
            });
        }
        if cr.mode == "require_preferred" {
            let pref_norm = cr.preferred_form.as_deref().map(style_norm).unwrap_or_default();
            if pref_norm.is_empty() || !form_set.contains(&pref_norm) {
                errors.push(StyleValidationError {
                    code: "INVALID_PREFERRED_FORM".to_string(),
                    message: "Consistency rule with mode='require_preferred' must specify preferredForm listed in forms."
                        .to_string(),
                    id: opt_id,
                });
            }
        }
    }

    StyleValidationResult {
        valid: errors.is_empty(),
        errors,
    }
}

/// Finds single-line double-quoted spans (`"..."` and `“...”`) in UTF-8 byte offsets.
pub fn find_quoted_spans_bytes(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let (byte_i, ch) = chars[i];
        if ch == '"' || ch == '\u{201c}' {
            let close = if ch == '\u{201c}' { '\u{201d}' } else { '"' };
            let mut j = i + 1;
            while j < n && chars[j].1 != close && chars[j].1 != '\n' && chars[j].1 != '\r' {
                j += 1;
            }
            if j < n && chars[j].1 == close {
                let end_byte = chars[j].0 + chars[j].1.len_utf8();
                spans.push((byte_i, end_byte));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    spans
}

pub fn preserve_style_case(observed: &str, replacement: &str) -> String {
    if observed.is_empty() || replacement.is_empty() {
        return replacement.to_string();
    }
    let rep_has_upper = replacement.chars().any(char::is_uppercase);
    let rep_has_lower = replacement.chars().any(char::is_lowercase);
    if rep_has_upper && rep_has_lower {
        return replacement.to_string();
    }
    let obs_letters: Vec<char> = observed.chars().filter(|c| c.is_alphabetic()).collect();
    if obs_letters.len() >= 2 && obs_letters.iter().all(|c| c.is_uppercase()) && !rep_has_upper {
        return replacement.to_uppercase();
    }
    if observed.chars().next().map_or(false, char::is_uppercase) && !rep_has_upper {
        let mut chars = replacement.chars();
        if let Some(first) = chars.next() {
            let mut out = String::with_capacity(replacement.len());
            for c in first.to_uppercase() {
                out.push(c);
            }
            out.push_str(chars.as_str());
            return out;
        }
    }
    replacement.to_string()
}

#[derive(Debug, Clone)]
struct IndexedForm {
    norm: String,
    norm_chars: Vec<char>,
    form: String,
    to: String,
    automatic: bool,
    rule_id: String,
}

#[derive(Debug, Clone)]
struct CompiledConsistencyRule {
    rule_id: String,
    name: String,
    mode: String,
    preferred_norm: Option<String>,
    preferred_form: Option<String>,
    variants: Vec<IndexedForm>,
}

#[derive(Debug, Clone)]
struct MatchedSpan<'a> {
    start: usize,
    end: usize,
    text: String,
    entry: &'a IndexedForm,
}

#[inline]
fn is_unicode_word_char(ch: char) -> bool {
    ch.is_alphanumeric()
        || ch == '_'
        || unicode_normalization::char::canonical_combining_class(ch) != 0
}

fn ranges_overlap(list: &[(usize, usize)], start: usize, end: usize) -> bool {
    list.iter().any(|&(s, e)| s < end && e > start)
}

fn sort_indexed_forms(forms: &mut [IndexedForm]) {
    forms.sort_by(|a, b| {
        b.norm_chars
            .len()
            .cmp(&a.norm_chars.len())
            .then_with(|| a.norm.cmp(&b.norm))
    });
}

fn match_forms_boundary_aware<'a>(
    text: &str,
    sorted_forms: &'a [IndexedForm],
    skip_ranges: &[(usize, usize)],
) -> Vec<MatchedSpan<'a>> {
    if text.is_empty() || sorted_forms.is_empty() {
        return Vec::new();
    }

    let mut lookup_chars: Vec<char> = Vec::with_capacity(text.len());
    let mut lookup_byte_spans: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    for (b_idx, ch) in text.char_indices() {
        let span = (b_idx, b_idx + ch.len_utf8());
        if ch.is_ascii_uppercase() {
            lookup_chars.push(ch.to_ascii_lowercase());
            lookup_byte_spans.push(span);
        } else if ch == '\u{2019}' {
            lookup_chars.push('\'');
            lookup_byte_spans.push(span);
        } else if ch.is_ascii() {
            lookup_chars.push(ch);
            lookup_byte_spans.push(span);
        } else {
            for lc in ch.to_lowercase() {
                lookup_chars.push(lc);
                lookup_byte_spans.push(span);
            }
        }
    }
    let n = lookup_chars.len();

    let mut occupied: Vec<(usize, usize)> = Vec::new();
    let mut matches: Vec<MatchedSpan<'a>> = Vec::new();

    for entry in sorted_forms {
        let needle = &entry.norm_chars;
        let len = needle.len();
        if len == 0 || len > n {
            continue;
        }
        let mut idx = 0usize;
        while idx <= n - len {
            if lookup_chars[idx..idx + len] == needle[..] {
                let end_c = idx + len;
                // Do not split inside a 1-to-many Unicode lowercase expansion.
                let start_b = lookup_byte_spans[idx].0;
                let end_b = lookup_byte_spans[end_c - 1].1;
                let mut ok = (idx == 0 || lookup_byte_spans[idx - 1].0 != start_b)
                    && (end_c == n || lookup_byte_spans[end_c].1 != end_b)
                    && !ranges_overlap(skip_ranges, start_b, end_b)
                    && !ranges_overlap(&occupied, start_b, end_b);

                if ok && start_b > 0 {
                    if let Some(prev) = text[..start_b].chars().next_back() {
                        if is_unicode_word_char(prev) {
                            ok = false;
                        } else if needle[0] != '/' && prev == '/' {
                            ok = false;
                        } else if needle[len - 1] == '\'' && (prev == '\'' || prev == '\u{2018}') {
                            ok = false;
                        }
                    }
                }
                if ok && end_b < text.len() {
                    let mut after = text[end_b..].chars();
                    if let Some(next) = after.next() {
                        if is_unicode_word_char(next) {
                            ok = false;
                        } else if needle[len - 1] == '/' && next == '/' {
                            ok = false;
                        } else if needle[len - 1] != '\''
                            && (next == '\'' || next == '\u{2019}')
                            && after.next().map_or(false, is_unicode_word_char)
                        {
                            ok = false;
                        }
                    }
                }
                if ok {
                    occupied.push((start_b, end_b));
                    matches.push(MatchedSpan {
                        start: start_b,
                        end: end_b,
                        text: text[start_b..end_b].to_string(),
                        entry,
                    });
                }
            }
            idx += 1;
        }
    }

    matches.sort_by_key(|m| (m.start, m.end));
    matches
}

#[derive(Debug, Clone, Default)]
pub struct PersonalFormIndex {
    pub custom_words: Vec<PersonalCustomWordRule>,
    pub shorthands: Vec<PersonalShorthandRule>,
    pub preferred_forms: Vec<PreferredFormRule>,
    pub consistency_rules: Vec<ConsistencyRule>,
    pub custom_word_keys: HashSet<String>,
    pub custom_word_display: HashMap<String, String>,
    pub bundle_typos: HashMap<String, String>,
    exact_protected_by_norm: HashMap<String, String>,
    punctuated_by_skeleton: HashMap<String, Vec<String>>,
    punctuated_forms: Vec<String>,
    protected_entries: Vec<IndexedForm>,
    preferred_by_profile: HashMap<String, Vec<IndexedForm>>,
    consistency_by_profile: HashMap<String, Vec<CompiledConsistencyRule>>,
}

impl PersonalFormIndex {
    pub fn from_bundle(bundle: &PersonalStyleBundle, extra_custom_words: &HashSet<String>) -> Self {
        let mut custom_words: Vec<PersonalCustomWordRule> = bundle
            .custom_words
            .iter()
            .filter(|c| c.deleted_at_ms.is_none())
            .cloned()
            .collect();
        let mut custom_word_keys: HashSet<String> = HashSet::new();
        let mut custom_word_display: HashMap<String, String> = HashMap::new();
        for cw in &custom_words {
            let trimmed = cw.form.trim();
            let norm = style_norm(trimmed);
            if !norm.is_empty() {
                custom_word_keys.insert(norm.clone());
                custom_word_display
                    .entry(norm)
                    .or_insert_with(|| trimmed.to_string());
            }
        }
        let mut seen_custom = custom_word_keys.clone();
        for w in extra_custom_words {
            let norm = style_norm(w);
            if !norm.is_empty() && seen_custom.insert(norm.clone()) {
                custom_words.push(PersonalCustomWordRule {
                    id: format!("cw:{norm}"),
                    form: w.clone(),
                    updated_at_ms: 0,
                    deleted_at_ms: None,
                });
            }
        }
        let mut bundle_typos: HashMap<String, String> = HashMap::new();
        for pt in bundle.personal_typos.iter().filter(|t| t.deleted_at_ms.is_none()) {
            let wrong = style_norm(&pt.wrong);
            let right = pt.right.trim().to_string();
            if !wrong.is_empty() && !right.is_empty() && wrong != style_norm(&right) {
                bundle_typos.insert(wrong, right);
            }
        }
        let shorthands: Vec<PersonalShorthandRule> = bundle
            .shorthands
            .iter()
            .filter(|s| s.deleted_at_ms.is_none())
            .cloned()
            .collect();
        let preferred_forms: Vec<PreferredFormRule> = bundle
            .preferred_forms
            .iter()
            .filter(|p| p.deleted_at_ms.is_none())
            .cloned()
            .collect();
        let consistency_rules: Vec<ConsistencyRule> = bundle
            .consistency_rules
            .iter()
            .filter(|c| c.deleted_at_ms.is_none())
            .cloned()
            .collect();

        let mut prot_map: HashMap<String, IndexedForm> = HashMap::new();
        let mut prot_order: Vec<String> = Vec::new();
        let mut add_protected = |raw: &str| {
            let trimmed = raw.trim();
            let norm = style_norm(trimmed);
            if !norm.is_empty() && !prot_map.contains_key(&norm) {
                let norm_chars: Vec<char> = norm.chars().collect();
                prot_order.push(norm.clone());
                prot_map.insert(
                    norm.clone(),
                    IndexedForm {
                        norm,
                        norm_chars,
                        form: trimmed.to_string(),
                        to: trimmed.to_string(),
                        automatic: false,
                        rule_id: String::new(),
                    },
                );
            }
        };
        for cw in &custom_words {
            add_protected(&cw.form);
        }
        for pf in &preferred_forms {
            add_protected(&pf.to);
        }
        for sh in &shorthands {
            if sh.trigger.chars().any(|c| !c.is_alphanumeric()) {
                add_protected(&sh.trigger);
            }
        }
        let mut exact_protected_by_norm: HashMap<String, String> =
            HashMap::with_capacity(prot_order.len());
        let mut punctuated_forms: Vec<String> = Vec::new();
        let mut punctuated_by_skeleton: HashMap<String, Vec<String>> = HashMap::new();
        for key in &prot_order {
            if let Some(entry) = prot_map.get(key) {
                exact_protected_by_norm.insert(key.clone(), entry.form.clone());
                if !is_plain_standard_token(&entry.form) {
                    punctuated_forms.push(entry.form.clone());
                    let skel: String = key.chars().filter(|c| c.is_ascii_lowercase()).collect();
                    if skel.len() >= 2 {
                        punctuated_by_skeleton
                            .entry(skel)
                            .or_default()
                            .push(entry.form.clone());
                    }
                }
            }
        }
        let mut protected_entries: Vec<IndexedForm> = prot_order
            .into_iter()
            .filter_map(|k| prot_map.remove(&k))
            .collect();
        sort_indexed_forms(&mut protected_entries);

        let mut preferred_by_profile: HashMap<String, Vec<IndexedForm>> = HashMap::new();
        for &prof in &VALID_STYLE_PROFILES {
            let mut active_prefs = Vec::new();
            for (i, pf) in preferred_forms.iter().enumerate() {
                if normalize_profiles(&pf.profiles).iter().any(|p| p == prof) {
                    let from_norm = style_norm(&pf.from);
                    if !from_norm.is_empty() {
                        active_prefs.push(IndexedForm {
                            norm_chars: from_norm.chars().collect(),
                            norm: from_norm,
                            form: pf.from.trim().to_string(),
                            to: pf.to.trim().to_string(),
                            automatic: pf.mode == "enforce" && !pf.context_dependent,
                            rule_id: if pf.id.is_empty() {
                                format!("pf_{i}")
                            } else {
                                pf.id.clone()
                            },
                        });
                    }
                }
            }
            sort_indexed_forms(&mut active_prefs);
            preferred_by_profile.insert(prof.to_string(), active_prefs);
        }

        let mut consistency_by_profile: HashMap<String, Vec<CompiledConsistencyRule>> = HashMap::new();
        for &prof in &VALID_STYLE_PROFILES {
            let mut rules_for_prof = Vec::new();
            for (ci, cr) in consistency_rules.iter().enumerate() {
                if cr.mode == "off" {
                    continue;
                }
                if !normalize_profiles(&cr.profiles).iter().any(|p| p == prof) {
                    continue;
                }
                let mut variants: Vec<IndexedForm> = cr
                    .forms
                    .iter()
                    .filter_map(|f| {
                        let trimmed = f.trim();
                        let norm = style_norm(trimmed);
                        if norm.is_empty() {
                            None
                        } else {
                            Some(IndexedForm {
                                norm_chars: norm.chars().collect(),
                                norm,
                                form: trimmed.to_string(),
                                to: trimmed.to_string(),
                                automatic: false,
                                rule_id: String::new(),
                            })
                        }
                    })
                    .collect();
                if variants.len() < 2 {
                    continue;
                }
                sort_indexed_forms(&mut variants);
                let (preferred_norm, preferred_form) = if cr.mode == "require_preferred" {
                    match cr.preferred_form.as_deref() {
                        Some(pref) => {
                            let trimmed = pref.trim();
                            let pn = style_norm(trimmed);
                            if pn.is_empty() {
                                (None, None)
                            } else {
                                (Some(pn), Some(trimmed.to_string()))
                            }
                        }
                        None => (None, None),
                    }
                } else {
                    (None, None)
                };
                rules_for_prof.push(CompiledConsistencyRule {
                    rule_id: if cr.id.is_empty() {
                        format!("cr_{ci}")
                    } else {
                        cr.id.clone()
                    },
                    name: cr.name.clone(),
                    mode: cr.mode.clone(),
                    preferred_norm,
                    preferred_form,
                    variants,
                });
            }
            consistency_by_profile.insert(prof.to_string(), rules_for_prof);
        }

        Self {
            custom_words,
            shorthands,
            preferred_forms,
            consistency_rules,
            custom_word_keys,
            custom_word_display,
            bundle_typos,
            exact_protected_by_norm,
            punctuated_by_skeleton,
            punctuated_forms,
            protected_entries,
            preferred_by_profile,
            consistency_by_profile,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.exact_protected_by_norm.is_empty()
            && self.preferred_forms.is_empty()
            && self.consistency_rules.is_empty()
            && self.shorthands.is_empty()
    }

    /// Exact canonical form if `raw_word` matches a registered protected personal form (handles `'`/`’`).
    pub fn exact_protected_display(&self, raw_word: &str) -> Option<&str> {
        let norm = style_norm(raw_word);
        if norm.is_empty() {
            None
        } else {
            self.exact_protected_by_norm.get(&norm).map(String::as_str)
        }
    }

    /// Returns punctuated personal forms (e.g. `w/o`, `to'`) matching a pure-letter skeleton (`wo`, `to`).
    pub fn punctuated_forms_for_skeleton(&self, letter_skeleton_lower: &str) -> &[String] {
        self.punctuated_by_skeleton
            .get(letter_skeleton_lower)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// All punctuated protected forms (e.g. `to'`, `w/`, `w/o`) for merged-key & prefix decoding.
    pub fn punctuated_protected_forms(&self) -> &[String] {
        &self.punctuated_forms
    }

    /// Returns shorthands matching `prefix` in `profile`.
    pub fn match_shorthands(
        &self,
        prefix: &str,
        profile: &str,
        allow_private: bool,
        limit: usize,
    ) -> Vec<&PersonalShorthandRule> {
        let key = style_norm(prefix);
        let prof = profile.to_ascii_lowercase();
        if key.chars().count() < 2 || limit == 0 || self.shorthands.is_empty() {
            return Vec::new();
        }
        let mut matched: Vec<(&PersonalShorthandRule, String)> = self
            .shorthands
            .iter()
            .filter_map(|sh| {
                if (!allow_private && sh.is_private)
                    || !normalize_profiles(&sh.profiles).iter().any(|p| p == &prof)
                {
                    return None;
                }
                let trig = style_norm(&sh.trigger);
                if trig.starts_with(&key) {
                    Some((sh, trig))
                } else {
                    None
                }
            })
            .collect();
        matched.sort_by(|(a, a_trig), (b, b_trig)| {
            (b_trig == &key)
                .cmp(&(a_trig == &key))
                .then_with(|| b.pinned.cmp(&a.pinned))
                .then_with(|| a.trigger.chars().count().cmp(&b.trigger.chars().count()))
                .then_with(|| a_trig.cmp(b_trig))
        });
        matched.into_iter().take(limit).map(|(sh, _)| sh).collect()
    }

    /// Exact opt-in `activation == "auto"` shorthand expansion for `raw_word` in `profile`, or None.
    pub fn auto_shorthand_for_exact(
        &self,
        raw_word: &str,
        profile: &str,
        allow_private: bool,
    ) -> Option<&PersonalShorthandRule> {
        let key = style_norm(raw_word);
        let prof = profile.to_ascii_lowercase();
        if key.chars().count() < 2 || self.shorthands.is_empty() {
            return None;
        }
        self.shorthands.iter().find(|sh| {
            sh.activation == "auto"
                && (allow_private || !sh.is_private)
                && style_norm(&sh.trigger) == key
                && normalize_profiles(&sh.profiles).iter().any(|p| p == &prof)
        })
    }

    /// Returns protected spans in UTF-8 byte offsets.
    pub fn find_protected_spans_bytes(
        &self,
        text: &str,
        excluded_byte_ranges: &[(usize, usize)],
    ) -> Vec<ProtectedFormSpan> {
        if text.is_empty() || self.protected_entries.is_empty() {
            return Vec::new();
        }
        match_forms_boundary_aware(text, &self.protected_entries, excluded_byte_ranges)
            .into_iter()
            .map(|m| ProtectedFormSpan {
                start: m.start,
                end: m.end,
                text: m.text,
                form: m.entry.form.clone(),
            })
            .collect()
    }

    /// Returns style issues in UTF-8 byte offsets.
    pub fn find_style_issues_bytes(
        &self,
        text: &str,
        profile: &str,
        excluded_byte_ranges: &[(usize, usize)],
    ) -> Vec<PersonalStyleIssue> {
        if text.is_empty() {
            return Vec::new();
        }
        let prof = profile.to_ascii_lowercase();
        let active_prefs = self
            .preferred_by_profile
            .get(&prof)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let active_consistency = self
            .consistency_by_profile
            .get(&prof)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if active_prefs.is_empty() && active_consistency.is_empty() {
            return Vec::new();
        }

        let mut skip = excluded_byte_ranges.to_vec();
        skip.extend(find_quoted_spans_bytes(text));
        let mut issues = Vec::new();
        let mut claimed: Vec<(usize, usize)> = Vec::new();

        // 1. Profile-scoped preferred forms (pre-indexed & pre-sorted)
        if !active_prefs.is_empty() {
            let pref_matches = match_forms_boundary_aware(text, active_prefs, &skip);
            for m in pref_matches {
                let target = preserve_style_case(&m.text, &m.entry.to);
                if target == m.text {
                    continue;
                }
                claimed.push((m.start, m.end));
                issues.push(PersonalStyleIssue {
                    kind: KIND_STYLE_PREFERENCE.to_string(),
                    classification: KIND_STYLE_PREFERENCE.to_string(),
                    value: m.text.clone(),
                    start: m.start,
                    end: m.end,
                    expected: target.clone(),
                    automatic: m.entry.automatic,
                    rule_id: m.entry.rule_id.clone(),
                    message: format!("Preferred style form: '{target}' instead of '{}'", m.text),
                });
            }
        }

        // 2. Document-level consistency rules (pre-indexed & pre-sorted)
        if !active_consistency.is_empty() {
            let mut skip_consistency = skip;
            skip_consistency.extend(claimed);
            for cr in active_consistency {
                let hits = match_forms_boundary_aware(text, &cr.variants, &skip_consistency);
                if hits.is_empty() {
                    continue;
                }

                let mut preferred_norm = cr.preferred_norm.clone();
                let mut preferred_form = cr.preferred_form.clone();
                if cr.mode == "warn_mixed" {
                    let mut counts: HashMap<String, usize> = HashMap::new();
                    let mut first_pos: HashMap<String, usize> = HashMap::new();
                    let mut form_by_norm: HashMap<String, String> = HashMap::new();
                    for h in &hits {
                        let hn = &h.entry.norm;
                        *counts.entry(hn.clone()).or_insert(0) += 1;
                        first_pos.entry(hn.clone()).or_insert(h.start);
                        form_by_norm
                            .entry(hn.clone())
                            .or_insert_with(|| h.entry.form.clone());
                    }
                    if counts.len() >= 2 {
                        let mut distinct: Vec<String> = counts.keys().cloned().collect();
                        distinct.sort_by(|a, b| {
                            counts[b]
                                .cmp(&counts[a])
                                .then_with(|| first_pos[a].cmp(&first_pos[b]))
                        });
                        let winner = distinct.remove(0);
                        preferred_form = form_by_norm.get(&winner).cloned();
                        preferred_norm = Some(winner);
                    }
                }

                let (Some(pref_norm), Some(pref_form)) = (preferred_norm, preferred_form) else {
                    continue;
                };
                for h in hits {
                    if h.entry.norm == pref_norm {
                        continue;
                    }
                    let fix_to = preserve_style_case(&h.text, &pref_form);
                    if fix_to == h.text {
                        continue;
                    }
                    issues.push(PersonalStyleIssue {
                        kind: KIND_STYLE_CONSISTENCY.to_string(),
                        classification: KIND_STYLE_CONSISTENCY.to_string(),
                        value: h.text,
                        start: h.start,
                        end: h.end,
                        expected: fix_to.clone(),
                        automatic: false,
                        rule_id: cr.rule_id.clone(),
                        message: format!(
                            "Mixed style variants ({}): use '{}' consistently",
                            cr.name, fix_to
                        ),
                    });
                }
            }
        }

        issues.sort_by_key(|it| (it.start, it.end));
        issues
    }
}
