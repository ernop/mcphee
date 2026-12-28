use crate::spec::{CapsStyleDef, McPheeSpec};
use crate::text::{
    has_inner_capital, is_range_excluded, spelling_key, CAPS_OPENERS, SENTENCE_ENDS,
    TRAILING_CLOSERS,
};
use crate::utf16::SpanMapper;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;

fn caps_line_prefix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^ *(?:(?:[-*+>\u{2022}]|\d+[.)]) +)*").unwrap())
}

fn caps_gap_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"([.!?]+)(["'\u{2019}\u{201d})\]]*)( +)"#).unwrap())
}

fn caps_word_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[\p{L}\p{M}\p{N}_]+(?:['\u{2019}][\p{L}\p{M}\p{N}_]+)*").unwrap()
    })
}

fn pronoun_i_cap_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^I(?:['\u{2019}](?:m|ve|d|ll))?$").unwrap())
}

#[derive(Debug, Clone)]
pub struct CapsStartByte {
    pub start: usize,
    pub end: usize,
    pub value: String,
    pub start_case: &'static str,
    pub from_line_start: bool,
}

#[derive(Debug, Clone)]
pub struct CapsGapByte {
    pub start: usize,
    pub end: usize,
    pub width: usize,
}

#[derive(Debug, Clone, Default)]
pub struct CapsObsBytes {
    pub starts: Vec<CapsStartByte>,
    pub gaps: Vec<CapsGapByte>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsStartDto {
    pub start: usize,
    pub end: usize,
    pub value: String,
    pub start_case: String,
    pub from_line_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsGapDto {
    pub start: usize,
    pub end: usize,
    pub width: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsObservationsDto {
    pub starts: Vec<CapsStartDto>,
    pub gaps: Vec<CapsGapDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsStartsCount {
    pub upper: usize,
    pub lower: usize,
    pub neutral: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsGapsCount {
    pub one: usize,
    pub two: usize,
    pub more: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsStyleMatch {
    pub id: String,
    pub label: String,
    pub relevant: usize,
    pub changes: usize,
    pub match_percent: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsReport {
    pub starts: CapsStartsCount,
    pub gaps: CapsGapsCount,
    pub start_case: Option<String>,
    pub gap_width: Option<String>,
    pub consistent: bool,
    pub styles: Vec<CapsStyleMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsChange {
    pub kind: String,
    pub start: usize,
    pub end: usize,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsDepartureByte {
    pub caps_kind: &'static str,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub expected: String,
}

pub fn caps_style<'a>(spec: &'a McPheeSpec, id: &str) -> Result<&'a CapsStyleDef, String> {
    spec.caps_styles
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("McPhee: unknown caps style '{id}'"))
}

pub fn abbreviation_before(spec: &McPheeSpec, line: &str, dot_byte: usize) -> bool {
    let prefix = &line[..dot_byte];
    let mut start = dot_byte;
    for (idx, ch) in prefix.char_indices().rev() {
        if ch.is_ascii_alphabetic() || ch == '.' {
            start = idx;
        } else {
            break;
        }
    }
    let tok = &line[start..dot_byte];
    if tok.is_empty() {
        return false;
    }
    if tok.len() == 1 {
        let b = tok.as_bytes()[0];
        if b.is_ascii_uppercase() && b != b'I' {
            return true;
        }
    }
    if tok.contains('.') {
        return true;
    }
    spec.non_terminal_abbrevs.contains(&tok.to_ascii_lowercase())
}

pub fn caps_start_to(word: &str, start_case: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(word.len());
    if start_case == "upper" {
        for c in first.to_uppercase() {
            out.push(c);
        }
    } else {
        for c in first.to_lowercase() {
            out.push(c);
        }
    }
    out.push_str(chars.as_str());
    out
}

pub fn caps_start_case<F>(
    spec: &McPheeSpec,
    extra_culture_words: &HashSet<String>,
    word: &str,
    classify_lower: F,
) -> &'static str
where
    F: Fn(&str) -> &'static str,
{
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return "neutral";
    };
    if chars.any(|c| c.is_uppercase()) {
        return "neutral";
    }
    let first_str = first.to_string();
    if first_str == first_str.to_lowercase() {
        return "lower";
    }
    if pronoun_i_cap_re().is_match(word) {
        return "neutral";
    }
    let lower = spelling_key(word);
    if spec.culture_expected_static(&lower).is_some() || extra_culture_words.contains(&lower) {
        return "neutral";
    }
    if classify_lower(&lower) != "ok" {
        return "neutral";
    }
    "upper"
}

pub fn observe_caps_bytes<F>(
    spec: &McPheeSpec,
    extra_culture_words: &HashSet<String>,
    text: &str,
    excluded_bytes: &[(usize, usize)],
    classify_lower: F,
) -> CapsObsBytes
where
    F: Fn(&str) -> &'static str,
{
    let mut starts = Vec::new();
    let mut gaps = Vec::new();

    let mut add_start = |mut pos: usize, line_end: usize, from_line_start: bool| {
        while pos < line_end {
            let ch = text[pos..line_end].chars().next().unwrap();
            if CAPS_OPENERS.contains(&ch) {
                pos += ch.len_utf8();
            } else {
                break;
            }
        }
        if pos >= line_end {
            return;
        }
        let Some(m) = caps_word_re().find(&text[pos..line_end]) else {
            return;
        };
        let end = pos + m.end();
        if is_range_excluded(excluded_bytes, pos, end) {
            return;
        }
        let val = m.as_str();
        let sc = caps_start_case(spec, extra_culture_words, val, &classify_lower);
        starts.push(CapsStartByte {
            start: pos,
            end,
            value: val.to_string(),
            start_case: sc,
            from_line_start,
        });
    };

    let mut line_start = 0usize;
    loop {
        let nl_rel = text[line_start..].find('\n');
        let line_end = match nl_rel {
            Some(off) => line_start + off,
            None => text.len(),
        };
        let line = &text[line_start..line_end];
        if !line.trim().is_empty() && !line.starts_with('\t') && !line.starts_with("    ") {
            let prefix_len = caps_line_prefix_re()
                .find(line)
                .map(|m| m.end())
                .unwrap_or(0);
            add_start(line_start + prefix_len, line_end, true);
            for cap in caps_gap_re().captures_iter(&line[prefix_len..]) {
                let m1 = cap.get(1).unwrap();
                let m2 = cap.get(2).unwrap();
                let m3 = cap.get(3).unwrap();
                let punct = m1.as_str();
                if punct.len() > 1 && !punct.contains('!') && !punct.contains('?') {
                    continue;
                }
                let g_index = prefix_len + m1.start();
                let gap_start = line_start + g_index + m1.len() + m2.len();
                let gap_end = gap_start + m3.len();
                if gap_end == line_end {
                    continue;
                }
                if punct == "." && abbreviation_before(spec, line, g_index) {
                    continue;
                }
                if is_range_excluded(excluded_bytes, line_start + g_index, gap_end) {
                    continue;
                }
                gaps.push(CapsGapByte {
                    start: gap_start,
                    end: gap_end,
                    width: gap_end - gap_start,
                });
                add_start(gap_end, line_end, false);
            }
        }
        match nl_rel {
            Some(_) => line_start = line_end + 1,
            None => break,
        }
    }

    CapsObsBytes { starts, gaps }
}

/// Derives strict-mode sentence start byte offsets from shared caps observations.
/// Respects abbreviations, ellipses, paragraph breaks, and inner-capital brand words (`iPhone`).
pub fn strict_sentence_starts_bytes(
    spec: &McPheeSpec,
    text: &str,
    obs: &CapsObsBytes,
    excluded_bytes: &[(usize, usize)],
) -> HashSet<usize> {
    let mut offsets = HashSet::new();
    for s in &obs.starts {
        let first_ascii_lower = s
            .value
            .as_bytes()
            .first()
            .map_or(false, |b| b.is_ascii_lowercase());
        if !first_ascii_lower || has_inner_capital(&s.value) {
            continue;
        }
        if !s.from_line_start {
            offsets.insert(s.start);
            continue;
        }
        let line_start = text[..s.start].rfind('\n').map_or(0, |idx| idx + 1);
        if line_start == 0 {
            offsets.insert(s.start);
            continue;
        }
        let prev_line_end = line_start - 1;
        let prev_line_start = text[..prev_line_end].rfind('\n').map_or(0, |idx| idx + 1);
        let prev_line = text[prev_line_start..prev_line_end].trim_end_matches([' ', '\t', '\r']);
        if prev_line.is_empty() {
            offsets.insert(s.start);
            continue;
        }
        let mut last_idx_char = None;
        for (idx, ch) in prev_line.char_indices().rev() {
            if !TRAILING_CLOSERS.contains(&ch) {
                last_idx_char = Some((idx, ch));
                break;
            }
        }
        if let Some((k, ch)) = last_idx_char {
            if SENTENCE_ENDS.contains(&ch)
                && !(ch == '.' && abbreviation_before(spec, prev_line, k))
                && !is_range_excluded(
                    excluded_bytes,
                    prev_line_start + k,
                    prev_line_start + k + ch.len_utf8(),
                )
            {
                offsets.insert(s.start);
            }
        }
    }
    offsets
}

pub fn caps_changes_u16(
    text: &str,
    mapper: &SpanMapper,
    obs: &CapsObsBytes,
    style: &CapsStyleDef,
) -> Vec<CapsChange> {
    let mut changes = Vec::new();
    for s in &obs.starts {
        if s.start_case == "neutral" || s.start_case == style.start_case {
            continue;
        }
        changes.push(CapsChange {
            kind: "start".to_string(),
            start: mapper.byte_to_u16(s.start),
            end: mapper.byte_to_u16(s.end),
            from: s.value.clone(),
            to: caps_start_to(&s.value, &style.start_case),
        });
    }
    if let Some(ref wanted_gap) = style.sentence_gap {
        for g in &obs.gaps {
            let from = &text[g.start..g.end];
            if from == wanted_gap {
                continue;
            }
            changes.push(CapsChange {
                kind: "gap".to_string(),
                start: mapper.byte_to_u16(g.start),
                end: mapper.byte_to_u16(g.end),
                from: from.to_string(),
                to: wanted_gap.clone(),
            });
        }
    }
    changes.sort_by_key(|c| c.start);
    changes
}

pub fn apply_caps_changes_u16(text: &str, changes: &[CapsChange]) -> Result<String, String> {
    let mapper = SpanMapper::new(text);
    let mut sorted = changes.to_vec();
    sorted.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| b.end.cmp(&a.end)));

    // Validate every span and expected substring BEFORE mutating the output buffer.
    let mut validated: Vec<(usize, usize, String)> = Vec::with_capacity(sorted.len());
    let mut floor = usize::MAX;
    for c in sorted {
        let (bs, be) = mapper
            .checked_u16_range_to_byte(c.start, c.end)
            .map_err(|e| format!("McPhee: invalid caps change range {}..{}: {e}", c.start, c.end))?;
        let actual = &text[bs..be];
        if actual != c.from {
            return Err(format!(
                "McPhee: caps change at {} expects {:?} but the text has {:?}",
                c.start, c.from, actual
            ));
        }
        if c.end > floor {
            return Err(format!("McPhee: overlapping caps changes at {}", c.start));
        }
        floor = c.start;
        validated.push((bs, be, c.to));
    }

    let mut out = text.to_string();
    for (bs, be, to) in validated {
        out.replace_range(bs..be, &to);
    }
    Ok(out)
}

pub fn build_caps_report(
    spec: &McPheeSpec,
    text: &str,
    mapper: &SpanMapper,
    obs: &CapsObsBytes,
) -> CapsReport {
    let mut starts = CapsStartsCount {
        upper: 0,
        lower: 0,
        neutral: 0,
    };
    for s in &obs.starts {
        match s.start_case {
            "upper" => starts.upper += 1,
            "lower" => starts.lower += 1,
            _ => starts.neutral += 1,
        }
    }
    let mut gaps = CapsGapsCount {
        one: 0,
        two: 0,
        more: 0,
    };
    for g in &obs.gaps {
        match g.width {
            1 => gaps.one += 1,
            2 => gaps.two += 1,
            _ => gaps.more += 1,
        }
    }
    let start_case = if starts.upper > 0 && starts.lower > 0 {
        Some("mixed".to_string())
    } else if starts.upper > 0 {
        Some("upper".to_string())
    } else if starts.lower > 0 {
        Some("lower".to_string())
    } else {
        None
    };
    let mut gap_kinds = Vec::new();
    if gaps.one > 0 {
        gap_kinds.push("one");
    }
    if gaps.two > 0 {
        gap_kinds.push("two");
    }
    if gaps.more > 0 {
        gap_kinds.push("more");
    }
    let gap_width = if gap_kinds.len() > 1 {
        Some("mixed".to_string())
    } else {
        gap_kinds.first().map(|s| s.to_string())
    };

    let styles = spec
        .caps_styles
        .iter()
        .map(|style| {
            let relevant = starts.upper
                + starts.lower
                + if style.sentence_gap.is_some() {
                    obs.gaps.len()
                } else {
                    0
                };
            let changes = caps_changes_u16(text, mapper, obs, style).len();
            let match_percent = if relevant > 0 {
                Some((100 * relevant.saturating_sub(changes)) / relevant)
            } else {
                None
            };
            CapsStyleMatch {
                id: style.id.clone(),
                label: style.label.clone(),
                relevant,
                changes,
                match_percent,
            }
        })
        .collect();

    CapsReport {
        consistent: start_case.as_deref() != Some("mixed")
            && gap_width.as_deref() != Some("mixed"),
        starts,
        gaps,
        start_case,
        gap_width,
        styles,
    }
}

pub fn caps_departures_bytes(text: &str, obs: &CapsObsBytes) -> Vec<CapsDepartureByte> {
    let mut issues = Vec::new();
    let mut upper = 0usize;
    let mut lower = 0usize;
    for s in &obs.starts {
        match s.start_case {
            "upper" => upper += 1,
            "lower" => lower += 1,
            _ => {}
        }
    }
    if upper > 0 && lower > 0 && upper != lower {
        let majority = if upper > lower { "upper" } else { "lower" };
        for s in &obs.starts {
            if s.start_case == "neutral" || s.start_case == majority {
                continue;
            }
            issues.push(CapsDepartureByte {
                caps_kind: "start",
                value: s.value.clone(),
                start: s.start,
                end: s.end,
                expected: caps_start_to(&s.value, majority),
            });
        }
    }
    let mut one = 0usize;
    let mut two = 0usize;
    for g in &obs.gaps {
        if g.width == 1 {
            one += 1;
        } else if g.width == 2 {
            two += 1;
        }
    }
    if one > 0 && two > 0 && one != two {
        let gap = if one > two { " " } else { "  " };
        for g in &obs.gaps {
            if g.width > 2 || g.width == gap.len() {
                continue;
            }
            issues.push(CapsDepartureByte {
                caps_kind: "gap",
                value: text[g.start..g.end].to_string(),
                start: g.start,
                end: g.end,
                expected: gap.to_string(),
            });
        }
    }
    issues.sort_by_key(|c| c.start);
    issues
}

pub fn obs_to_dto(obs: &CapsObsBytes, mapper: &SpanMapper) -> CapsObservationsDto {
    CapsObservationsDto {
        starts: obs
            .starts
            .iter()
            .map(|s| CapsStartDto {
                start: mapper.byte_to_u16(s.start),
                end: mapper.byte_to_u16(s.end),
                value: s.value.clone(),
                start_case: s.start_case.to_string(),
                from_line_start: s.from_line_start,
            })
            .collect(),
        gaps: obs
            .gaps
            .iter()
            .map(|g| CapsGapDto {
                start: mapper.byte_to_u16(g.start),
                end: mapper.byte_to_u16(g.end),
                width: g.width,
            })
            .collect(),
    }
}
