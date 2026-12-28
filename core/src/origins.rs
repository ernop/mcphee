use crate::spec::{McPheeSpec, OriginMeta};
use crate::text::{correction_style, is_range_excluded, spelling_key, word_re};
use crate::utf16::SpanMapper;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct OriginsData {
    pub word_to_origin: HashMap<String, String>,
    pub anglo: HashMap<String, Vec<String>>,
}

impl OriginsData {
    pub fn parse(text: &str, spec: &McPheeSpec) -> Self {
        let mut word_to_origin = HashMap::with_capacity(65_536);
        let mut anglo = HashMap::with_capacity(4_096);
        let mut section = "";
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "[origins]" {
                section = "origins";
                continue;
            }
            if line == "[anglo]" {
                section = "anglo";
                continue;
            }
            if section == "origins" {
                if let Some((code, rest)) = line.split_once(' ') {
                    if spec.origin_meta.contains_key(code) {
                        for w in rest.split(' ') {
                            if !w.is_empty() {
                                word_to_origin.insert(w.to_string(), code.to_string());
                            }
                        }
                    }
                }
            } else if section == "anglo" {
                if let Some((w, rest)) = line.split_once('=') {
                    if !w.is_empty() {
                        let alts: Vec<String> = rest
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                        if !alts.is_empty() {
                            anglo.insert(w.to_string(), alts);
                        }
                    }
                }
            }
        }
        Self {
            word_to_origin,
            anglo,
        }
    }

    pub fn word_origin<'a>(&self, spec: &'a McPheeSpec, word: &str) -> Option<&'a OriginMeta> {
        let lower = spelling_key(word);
        if lower.is_empty() {
            return None;
        }
        if let Some(code) = self.word_to_origin.get(&lower) {
            return spec.origin_meta.get(code);
        }
        for stem in spec.origin_stem_candidates(&lower) {
            if let Some(code) = self.word_to_origin.get(&stem) {
                return spec.origin_meta.get(code);
            }
        }
        None
    }

    pub fn anglo_suggestions(&self, word: &str) -> Vec<String> {
        let lower = spelling_key(word);
        match self.anglo.get(&lower) {
            Some(alts) => alts.iter().map(|alt| correction_style(word, alt)).collect(),
            None => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginGroupCount {
    pub id: String,
    pub label: String,
    pub germanic: bool,
    pub count: usize,
    pub percent: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginSuggestion {
    pub word: String,
    pub key: String,
    pub origin: OriginMeta,
    pub alternatives: Vec<String>,
    pub count: usize,
    pub start: usize,
    pub spans: Vec<[usize; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginReport {
    pub total_words: usize,
    pub known_words: usize,
    pub unknown_words: usize,
    pub germanic_count: usize,
    pub germanic_percent: Option<usize>,
    pub groups: Vec<OriginGroupCount>,
    pub suggestions: Vec<OriginSuggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginMark {
    pub kind: String,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub origin_code: String,
    pub origin_label: String,
    pub origin_group: String,
    pub germanic: bool,
}

pub fn build_origin_report(
    spec: &McPheeSpec,
    origins: Option<&OriginsData>,
    text: &str,
    mapper: &SpanMapper,
    excluded_bytes: &[(usize, usize)],
    ignored_origin_suggestions: &HashSet<String>,
    custom_words: &HashSet<String>,
    extra_words: &HashSet<String>,
) -> OriginReport {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for g in &spec.origin_groups {
        counts.insert(g.id.as_str(), 0);
    }
    let Some(origins) = origins else {
        return OriginReport {
            total_words: 0,
            known_words: 0,
            unknown_words: 0,
            germanic_count: 0,
            germanic_percent: None,
            groups: spec
                .origin_groups
                .iter()
                .map(|g| OriginGroupCount {
                    id: g.id.clone(),
                    label: g.label.clone(),
                    germanic: g.germanic,
                    count: 0,
                    percent: 0,
                })
                .collect(),
            suggestions: Vec::new(),
        };
    };

    let mut total_words = 0usize;
    let mut known_words = 0usize;
    let mut germanic_count = 0usize;
    let mut sugg_map: HashMap<String, OriginSuggestion> = HashMap::new();

    for m in word_re().find_iter(text) {
        let start = m.start();
        let end = m.end();
        let token = m.as_str();
        if is_range_excluded(excluded_bytes, start, end) {
            continue;
        }
        if token.chars().any(|c| c.is_numeric() || c == '_')
            || !token.chars().any(char::is_alphabetic)
        {
            continue;
        }
        total_words += 1;
        let Some(info) = origins.word_origin(spec, token) else {
            continue;
        };
        known_words += 1;
        if let Some(c) = counts.get_mut(info.group.as_str()) {
            *c += 1;
        }
        if info.germanic {
            germanic_count += 1;
        }
        let lower = spelling_key(token);
        if !info.germanic
            && !ignored_origin_suggestions.contains(&lower)
            && !custom_words.contains(&lower)
            && !extra_words.contains(&lower)
        {
            if let Some(alts) = origins.anglo.get(&lower) {
                if !alts.is_empty() {
                    let s16 = mapper.byte_to_u16(start);
                    let e16 = mapper.byte_to_u16(end);
                    if let Some(existing) = sugg_map.get_mut(&lower) {
                        existing.count += 1;
                        existing.spans.push([s16, e16]);
                    } else {
                        sugg_map.insert(
                            lower.clone(),
                            OriginSuggestion {
                                word: token.to_string(),
                                key: lower,
                                origin: info.clone(),
                                alternatives: alts.clone(),
                                count: 1,
                                start: s16,
                                spans: vec![[s16, e16]],
                            },
                        );
                    }
                }
            }
        }
    }

    let groups = spec
        .origin_groups
        .iter()
        .map(|g| {
            let count = counts.get(g.id.as_str()).copied().unwrap_or(0);
            let percent = if known_words > 0 {
                ((count as f64 / known_words as f64) * 100.0).round() as usize
            } else {
                0
            };
            OriginGroupCount {
                id: g.id.clone(),
                label: g.label.clone(),
                germanic: g.germanic,
                count,
                percent,
            }
        })
        .collect();

    let mut suggestions: Vec<OriginSuggestion> = sugg_map.into_values().collect();
    suggestions.sort_by_key(|s| s.start);

    let germanic_percent = if known_words > 0 {
        Some(((germanic_count as f64 / known_words as f64) * 100.0).round() as usize)
    } else {
        None
    };

    OriginReport {
        total_words,
        known_words,
        unknown_words: total_words - known_words,
        germanic_count,
        germanic_percent,
        groups,
        suggestions,
    }
}
