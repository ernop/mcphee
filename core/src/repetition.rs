use crate::spec::McPheeSpec;
use crate::text::{
    is_range_excluded, merge_ranges, norm_word, plural_key, spelling_key, word_re,
};
use crate::utf16::SpanMapper;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct TokenWord {
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub cls: &'static str,
}

#[derive(Debug, Clone)]
pub struct RepetitionIssueByte {
    pub kind: &'static str,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub norm: String,
    pub distance: Option<usize>,
    pub phrase_words: Option<usize>,
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcordanceOccurrence {
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub word_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcordanceResult {
    pub word: String,
    pub key: String,
    pub count: usize,
    pub total_words: usize,
    pub occurrences: Vec<ConcordanceOccurrence>,
    pub gaps: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepetitionReportRow {
    pub value: String,
    pub key: String,
    pub count: usize,
    pub min_gap: usize,
    pub expected_gap: usize,
    pub rank: Option<u32>,
    pub rare: bool,
    pub score: f64,
    pub first_start: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepetitionReport {
    pub total_words: usize,
    pub rows: Vec<RepetitionReportRow>,
}

pub fn find_phrase_repetition_issues(
    text: &str,
    words: &[TokenWord],
    excluded_bytes: &[(usize, usize)],
    existing_issue_spans: &[(usize, usize)],
    echo_window_words: usize,
    custom_words: &HashSet<String>,
    extra_words: &HashSet<String>,
    ignored_repeats: &HashSet<String>,
) -> (HashSet<usize>, Vec<RepetitionIssueByte>) {
    let mut covered = HashSet::new();
    let mut out = Vec::new();
    if words.len() < 4 {
        return (covered, out);
    }

    let mut norms = Vec::with_capacity(words.len());
    let mut valid = Vec::with_capacity(words.len());
    for w in words {
        let norm = spelling_key(&w.value);
        let ok = w.cls == "ok" && !custom_words.contains(&norm) && !extra_words.contains(&norm);
        norms.push(norm);
        valid.push(ok);
    }

    let mut segments = vec![0usize; words.len()];
    let mut segment = 0usize;
    for i in 1..words.len() {
        let gap_start = words[i - 1].end;
        let gap_end = words[i].start;
        let crosses_excluded = is_range_excluded(excluded_bytes, gap_start, gap_end);
        let only_ws = !text[gap_start..gap_end].is_empty()
            && text[gap_start..gap_end].chars().all(char::is_whitespace);
        if crosses_excluded || !only_ws {
            segment += 1;
        }
        segments[i] = segment;
    }

    struct CandGroup {
        key: String,
        word_count: usize,
        indexes: HashSet<usize>,
        min_distance: usize,
    }
    let mut candidates: HashMap<String, CandGroup> = HashMap::new();
    for i in 0..words.len() {
        if !valid[i] {
            continue;
        }
        let j_max = (i + echo_window_words + 1).min(words.len());
        for j in (i + 2)..j_max {
            if !valid[j] || norms[i] != norms[j] {
                continue;
            }
            if i > 0
                && valid[i - 1]
                && valid[j - 1]
                && segments[i - 1] == segments[i]
                && segments[j - 1] == segments[j]
                && norms[i - 1] == norms[j - 1]
            {
                continue;
            }
            let mut length = 0usize;
            let max_length = j - i;
            while length < max_length
                && i + length < words.len()
                && j + length < words.len()
                && valid[i + length]
                && valid[j + length]
                && segments[i + length] == segments[i]
                && segments[j + length] == segments[j]
                && norms[i + length] == norms[j + length]
            {
                length += 1;
            }
            if length < 2 {
                continue;
            }
            let key = norms[i..i + length].join(" ");
            let entry = candidates.entry(key.clone()).or_insert_with(|| CandGroup {
                key,
                word_count: length,
                indexes: HashSet::new(),
                min_distance: j - i,
            });
            entry.indexes.insert(i);
            entry.indexes.insert(j);
            entry.min_distance = entry.min_distance.min(j - i);
        }
    }

    let occupied = merge_ranges(existing_issue_spans.to_vec());

    struct UsableGroup {
        key: String,
        word_count: usize,
        indexes: Vec<usize>,
        min_distance: usize,
        coverage: usize,
    }
    let mut groups: Vec<UsableGroup> = Vec::new();
    for (_, entry) in candidates {
        let mut idxs: Vec<usize> = entry.indexes.into_iter().collect();
        idxs.sort_unstable();
        let mut usable = Vec::new();
        let mut last_end_index = 0usize;
        for index in idxs {
            if index < last_end_index {
                continue;
            }
            let end_index = index + entry.word_count - 1;
            let start = words[index].start;
            let end = words[end_index].end;
            if is_range_excluded(&occupied, start, end) {
                continue;
            }
            usable.push(index);
            last_end_index = index + entry.word_count;
        }
        if usable.len() >= 2 {
            let coverage = usable.len() * entry.word_count;
            groups.push(UsableGroup {
                key: entry.key,
                word_count: entry.word_count,
                indexes: usable,
                min_distance: entry.min_distance,
                coverage,
            });
        }
    }

    groups.sort_by(|a, b| {
        b.coverage
            .cmp(&a.coverage)
            .then_with(|| b.indexes.len().cmp(&a.indexes.len()))
            .then_with(|| b.word_count.cmp(&a.word_count))
            .then_with(|| a.min_distance.cmp(&b.min_distance))
            .then_with(|| a.indexes[0].cmp(&b.indexes[0]))
    });

    for entry in groups {
        let available: Vec<usize> = entry
            .indexes
            .into_iter()
            .filter(|&index| (index..index + entry.word_count).all(|k| !covered.contains(&k)))
            .collect();
        if available.len() < 2 {
            continue;
        }
        let mut min_distance = usize::MAX;
        for pair in available.windows(2) {
            min_distance = min_distance.min(pair[1] - pair[0]);
        }
        for &index in &available {
            for k in index..index + entry.word_count {
                covered.insert(k);
            }
        }
        if ignored_repeats.contains(&entry.key) {
            continue;
        }
        for index in available {
            let end_index = index + entry.word_count - 1;
            let s = words[index].start;
            let e = words[end_index].end;
            out.push(RepetitionIssueByte {
                kind: "echo",
                value: text[s..e].to_string(),
                start: s,
                end: e,
                norm: entry.key.clone(),
                distance: Some(min_distance),
                phrase_words: Some(entry.word_count),
                count: None,
            });
        }
    }

    (covered, out)
}

#[allow(clippy::too_many_arguments)]
pub fn find_word_repetition_issues<F>(
    spec: &McPheeSpec,
    words: &[TokenWord],
    echo_enabled: bool,
    obscure_enabled: bool,
    has_freq: bool,
    phrase_covered: &HashSet<usize>,
    echo_window_words: usize,
    echo_common_rank: u32,
    obscure_rank: u32,
    custom_words: &HashSet<String>,
    extra_words: &HashSet<String>,
    repeat_exempt: &HashSet<String>,
    not_rare: &HashSet<String>,
    ignored_repeats: &HashSet<String>,
    rank_of: F,
) -> Vec<RepetitionIssueByte>
where
    F: Fn(&str) -> Option<u32>,
{
    let mut norms: Vec<Option<String>> = Vec::with_capacity(words.len());
    for (i, w) in words.iter().enumerate() {
        if w.cls != "ok" || phrase_covered.contains(&i) {
            norms.push(None);
            continue;
        }
        let n = norm_word(&w.value);
        let pk = plural_key(&n);
        if n.chars().count() < 4
            || spec.stopwords.contains(&n)
            || custom_words.contains(&n)
            || extra_words.contains(&n)
            || repeat_exempt.contains(&pk)
            || not_rare.contains(&pk)
            || ignored_repeats.contains(&pk)
        {
            norms.push(None);
            continue;
        }
        norms.push(Some(n));
    }

    let mut out = Vec::new();
    let mut echo_flagged: HashSet<usize> = HashSet::new();

    if echo_enabled {
        let mut last_seen: HashMap<String, usize> = HashMap::new();
        for (i, norm_opt) in norms.iter().enumerate() {
            let Some(norm) = norm_opt else { continue };
            if has_freq {
                if let Some(rank) = rank_of(norm) {
                    if rank < echo_common_rank {
                        continue;
                    }
                }
            }
            let key = plural_key(norm);
            if let Some(&prev) = last_seen.get(&key) {
                if i - prev <= echo_window_words {
                    let dist = i - prev;
                    if echo_flagged.insert(prev) {
                        out.push(RepetitionIssueByte {
                            kind: "echo",
                            value: words[prev].value.clone(),
                            start: words[prev].start,
                            end: words[prev].end,
                            norm: key.clone(),
                            distance: Some(dist),
                            phrase_words: None,
                            count: None,
                        });
                    }
                    echo_flagged.insert(i);
                    out.push(RepetitionIssueByte {
                        kind: "echo",
                        value: words[i].value.clone(),
                        start: words[i].start,
                        end: words[i].end,
                        norm: key.clone(),
                        distance: Some(dist),
                        phrase_words: None,
                        count: None,
                    });
                }
            }
            last_seen.insert(key, i);
        }
    }

    if obscure_enabled && has_freq {
        let mut occ_order: Vec<String> = Vec::new();
        let mut occurrences: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, norm_opt) in norms.iter().enumerate() {
            let Some(n2) = norm_opt else { continue };
            if echo_flagged.contains(&i) {
                continue;
            }
            if let Some(rank) = rank_of(n2) {
                if rank < obscure_rank {
                    continue;
                }
            }
            let k2 = plural_key(n2);
            if !occurrences.contains_key(&k2) {
                occ_order.push(k2.clone());
            }
            occurrences.entry(k2).or_default().push(i);
        }
        for key in occ_order {
            let idxs = &occurrences[&key];
            if idxs.len() < 2 {
                continue;
            }
            for &wi in idxs {
                out.push(RepetitionIssueByte {
                    kind: "obscure",
                    value: words[wi].value.clone(),
                    start: words[wi].start,
                    end: words[wi].end,
                    norm: key.clone(),
                    distance: None,
                    phrase_words: None,
                    count: Some(idxs.len()),
                });
            }
        }
    }

    out
}

pub fn build_concordance(
    text: &str,
    word: &str,
    mapper: &SpanMapper,
    excluded_bytes: &[(usize, usize)],
) -> ConcordanceResult {
    let target = plural_key(&norm_word(word));
    let mut occurrences = Vec::new();
    let mut total = 0usize;
    for m in word_re().find_iter(text) {
        if is_range_excluded(excluded_bytes, m.start(), m.end()) {
            continue;
        }
        if plural_key(&norm_word(m.as_str())) == target {
            occurrences.push(ConcordanceOccurrence {
                value: m.as_str().to_string(),
                start: mapper.byte_to_u16(m.start()),
                end: mapper.byte_to_u16(m.end()),
                word_index: total,
            });
        }
        total += 1;
    }
    let gaps: Vec<usize> = occurrences
        .windows(2)
        .map(|w| w[1].word_index - w[0].word_index)
        .collect();
    ConcordanceResult {
        word: word.to_string(),
        key: target,
        count: occurrences.len(),
        total_words: total,
        occurrences,
        gaps,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_repetition_report<F>(
    text: &str,
    mapper: &SpanMapper,
    excluded_bytes: &[(usize, usize)],
    min_length: usize,
    limit: usize,
    has_freq: bool,
    obscure_rank: u32,
    custom_words: &HashSet<String>,
    extra_words: &HashSet<String>,
    not_rare: &HashSet<String>,
    ignored_repeats: &HashSet<String>,
    rank_of: F,
) -> RepetitionReport
where
    F: Fn(&str) -> Option<u32>,
{
    struct Entry {
        value: String,
        indexes: Vec<usize>,
        first_start: usize,
    }
    let mut by_key: HashMap<String, Entry> = HashMap::new();
    let mut total = 0usize;
    for m in word_re().find_iter(text) {
        if is_range_excluded(excluded_bytes, m.start(), m.end()) {
            continue;
        }
        let norm = norm_word(m.as_str());
        if norm.chars().count() >= min_length
            && !custom_words.contains(&norm)
            && !extra_words.contains(&norm)
        {
            let key = plural_key(&norm);
            if !ignored_repeats.contains(&key) {
                let entry = by_key.entry(key).or_insert_with(|| Entry {
                    value: m.as_str().to_string(),
                    indexes: Vec::new(),
                    first_start: mapper.byte_to_u16(m.start()),
                });
                entry.indexes.push(total);
            }
        }
        total += 1;
    }

    let mut rows = Vec::new();
    for (key, entry) in by_key {
        let k = entry.indexes.len();
        if k < 2 {
            continue;
        }
        let mut min_gap = usize::MAX;
        for pair in entry.indexes.windows(2) {
            min_gap = min_gap.min(pair[1] - pair[0]);
        }
        let expected_gap = total as f64 / k as f64;
        let rank = if has_freq { rank_of(&key) } else { None };
        let is_not_rare = not_rare.contains(&plural_key(&key));
        let rare = if is_not_rare || !has_freq {
            false
        } else {
            rank.map_or(true, |r| r >= obscure_rank)
        };
        rows.push(RepetitionReportRow {
            value: entry.value,
            key,
            count: k,
            min_gap,
            expected_gap: expected_gap.round() as usize,
            rank,
            rare,
            score: expected_gap / (min_gap.max(1) as f64),
            first_start: entry.first_start,
        });
    }

    rows.sort_by(|a, b| {
        b.rare
            .cmp(&a.rare)
            .then_with(|| b.score.total_cmp(&a.score))
    });
    rows.truncate(limit);

    RepetitionReport {
        total_words: total,
        rows,
    }
}
