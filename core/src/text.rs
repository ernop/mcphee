use regex::Regex;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

pub const SENTENCE_ENDS: &[char] = &['.', '!', '?', '\u{2026}'];
pub const TRAILING_CLOSERS: &[char] = &['"', '\'', '\u{2019}', '\u{201d}', ')', ']'];
pub const CAPS_OPENERS: &[char] = &['"', '\'', '\u{201c}', '\u{2018}', '(', '['];
/// Invisible / object-replacement placeholder characters placed in editors for images or ghosts.
pub const PLACEHOLDER_CHARS: &[char] = &['\u{200B}', '\u{200C}', '\u{200D}', '\u{FEFF}', '\u{FFFC}'];

pub fn word_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"[\p{L}\p{M}\p{N}_]+(?:['\u{2019}][\p{L}\p{M}\p{N}_]+)*").unwrap()
    })
}

pub fn token_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"([\p{L}\p{M}\p{N}_]+(?:['\u{2019}][\p{L}\p{M}\p{N}_]+)*)|( {2,})").unwrap()
    })
}

pub fn terminal_punct_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"[.!?\u{2026}:;"'\u{2019}\u{201d})\]]$"#).unwrap())
}

#[inline]
pub fn normalize_plain(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let nfc: String = s.nfc().collect();
    if nfc.contains('\u{2019}') {
        nfc.replace('\u{2019}', "'")
    } else {
        nfc
    }
}

#[inline]
pub fn spelling_key(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    normalize_plain(s).to_lowercase()
}

#[inline]
pub fn norm_word(word: &str) -> String {
    let mut n = spelling_key(word);
    if n.ends_with("'s") && n.len() > 2 {
        n.truncate(n.len() - 2);
    }
    n
}

#[inline]
pub fn plural_key(norm: &str) -> String {
    if norm.chars().count() > 4 && norm.ends_with('s') && !norm.ends_with("ss") {
        norm[..norm.len() - 1].to_string()
    } else {
        norm.to_string()
    }
}

pub fn repeat_key(value: &str) -> String {
    let tokens: Vec<String> = word_re()
        .find_iter(value)
        .map(|m| spelling_key(m.as_str()))
        .collect();
    if tokens.len() > 1 {
        tokens.join(" ")
    } else {
        plural_key(&norm_word(value))
    }
}

#[inline]
pub fn has_inner_capital(word: &str) -> bool {
    let mut chars = word.chars();
    let _ = chars.next();
    chars.any(|c| c.is_uppercase())
}

pub fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out = String::with_capacity(s.len());
            for c in first.to_uppercase() {
                out.push(c);
            }
            out.push_str(chars.as_str());
            out
        }
    }
}

/// Capitalizes the first word unless it has an inner capital (e.g. `iPhone`, `eBay`).
pub fn with_first_capital(phrase: &str) -> String {
    let first_word = phrase.split(' ').next().unwrap_or("");
    if has_inner_capital(first_word) {
        phrase.to_string()
    } else {
        title_case(phrase)
    }
}

pub fn is_title_case(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_uppercase() {
        return false;
    }
    let mut chars = s.chars();
    chars.next();
    chars.all(|c| c.is_ascii_lowercase() || c == '\'' || c == '\u{2019}')
}

pub fn is_all_caps_word(s: &str) -> bool {
    let mut letter_count = 0usize;
    let mut prev_apos = true;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_uppercase() {
            letter_count += 1;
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
    letter_count >= 2
}

pub fn is_ascii_word(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut prev_apos = true;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_alphabetic() {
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

pub fn is_lower_ascii_word(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
}

pub fn is_valid_single_suggestion(s: &str) -> bool {
    let plain = normalize_plain(s);
    if plain.is_empty() {
        return false;
    }
    if let Some(rest) = plain.strip_prefix("I'") {
        return !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_lowercase());
    }
    is_lower_ascii_word(&plain) && !plain.starts_with('\'') && !plain.ends_with('\'')
}

pub fn correction_style(word: &str, correction: &str) -> String {
    let mut out = if is_title_case(word) {
        with_first_capital(correction)
    } else {
        correction.to_string()
    };
    if word.contains('\u{2019}') && out.contains('\'') {
        out = out.replace('\'', "\u{2019}");
    }
    out
}

pub fn match_word_case(original: &str, replacement: &str) -> String {
    if is_all_caps_word(original) {
        let mut out = replacement.to_uppercase();
        if original.contains('\u{2019}') && out.contains('\'') {
            out = out.replace('\'', "\u{2019}");
        }
        return out;
    }
    correction_style(original, replacement)
}

pub fn pronoun_i_form(lower: &str) -> Option<String> {
    match lower {
        "i'm" => Some("I'm".to_string()),
        "i've" => Some("I've".to_string()),
        "i'll" => Some("I'll".to_string()),
        "i'd" => Some("I'd".to_string()),
        _ => None,
    }
}

/// Capitalizes standalone lowercase pronoun `i` and contractions `i'm`/`i've`/`i'll`/`i'd`.
pub fn polish_pronoun_i(phrase: &str) -> String {
    if !phrase.contains('i') {
        return phrase.to_string();
    }
    let bytes = phrase.as_bytes();
    let mut out = String::with_capacity(phrase.len());
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        if bytes[i] == b'i' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let tail = &phrase[i + 1..];
            let next_is_end = tail.is_empty()
                || tail.chars().next().map_or(false, |c| c.is_whitespace());
            let contraction_rest = tail
                .strip_prefix('\'')
                .or_else(|| tail.strip_prefix('\u{2019}'))
                .and_then(|after_ap| {
                    for suf in ["m", "ve", "ll", "d"] {
                        if let Some(after_suf) = after_ap.strip_prefix(suf) {
                            if after_suf.is_empty()
                                || after_suf.chars().next().map_or(false, |c| c.is_whitespace())
                            {
                                return Some(());
                            }
                        }
                    }
                    None
                });
            if next_is_end || contraction_rest.is_some() {
                out.push('I');
                i += 1;
                continue;
            }
        }
        let ch = phrase[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn is_stray_single_letter(word: &str) -> bool {
    word.len() == 1
        && word.as_bytes()[0].is_ascii_alphabetic()
        && !matches!(word, "a" | "A" | "i" | "I")
}

/// Optimal-string-alignment distance capped at 3 (matches JS `editDistance`).
pub fn edit_distance(a: &str, b: &str) -> usize {
    if a.is_ascii() && b.is_ascii() {
        return osa_distance_max2_bytes(a.as_bytes(), b.as_bytes()) as usize;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let la = ac.len();
    let lb = bc.len();
    if la.abs_diff(lb) > 2 {
        return 3;
    }
    let mut d = vec![vec![0usize; lb + 1]; la + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=lb {
        d[0][j] = j;
    }
    for i in 1..=la {
        for j in 1..=lb {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            let mut v = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && ac[i - 1] == bc[j - 2] && ac[i - 2] == bc[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[la][lb]
}

/// Fast zero-allocation banded OSA distance capped at 3 for ASCII byte slices.
#[inline]
pub fn osa_distance_max2_bytes(a: &[u8], b: &[u8]) -> u8 {
    let m = a.len();
    let n = b.len();
    if m.abs_diff(n) > 2 {
        return 3;
    }
    if m == 0 {
        return n.min(3) as u8;
    }
    if n == 0 {
        return m.min(3) as u8;
    }
    if n > 60 {
        // Long fallback (rare)
        let mut prev2 = vec![0u8; n + 1];
        let mut prev1: Vec<u8> = (0..=n).map(|j| j.min(3) as u8).collect();
        let mut curr = vec![0u8; n + 1];
        return osa_inner(a, b, &mut prev2, &mut prev1, &mut curr);
    }
    let mut prev2 = [0u8; 62];
    let mut prev1 = [0u8; 62];
    let mut curr = [0u8; 62];
    for j in 0..=n {
        prev1[j] = j.min(3) as u8;
    }
    osa_inner(a, b, &mut prev2[..=n], &mut prev1[..=n], &mut curr[..=n])
}

#[inline]
fn osa_inner(a: &[u8], b: &[u8], prev2: &mut [u8], prev1: &mut [u8], curr: &mut [u8]) -> u8 {
    let m = a.len();
    let n = b.len();
    for i in 1..=m {
        let j_min = i.saturating_sub(2).max(1);
        let j_max = (i + 2).min(n);
        curr[0] = i.min(3) as u8;
        if j_min > 1 {
            curr[j_min - 1] = 3;
        }
        let mut row_min = curr[0];
        let ca = a[i - 1];
        for j in j_min..=j_max {
            let cb = b[j - 1];
            let cost = u8::from(ca != cb);
            let mut v = prev1[j - 1] + cost;
            let del = prev1[j] + 1;
            if del < v {
                v = del;
            }
            let ins = curr[j - 1] + 1;
            if ins < v {
                v = ins;
            }
            if i > 1 && j > 1 && ca == b[j - 2] && a[i - 2] == cb {
                let tr = prev2[j - 2] + 1;
                if tr < v {
                    v = tr;
                }
            }
            if v > 3 {
                v = 3;
            }
            curr[j] = v;
            if v < row_min {
                row_min = v;
            }
        }
        if j_max < n {
            curr[j_max + 1] = 3;
        }
        if row_min > 2 {
            return 3;
        }
        prev2.copy_from_slice(prev1);
        prev1.copy_from_slice(curr);
    }
    prev1[n]
}

pub fn is_adjacent_transposition(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() || ab == bb {
        return false;
    }
    for i in 0..ab.len().saturating_sub(1) {
        if ab[i] != bb[i] {
            return ab[i] == bb[i + 1] && ab[i + 1] == bb[i] && ab[i + 2..] == bb[i + 2..];
        }
    }
    false
}

pub fn shared_prefix_suffix_len(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let mut prefix = 0usize;
    while prefix < ac.len() && prefix < bc.len() && ac[prefix] == bc[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < ac.len() - prefix
        && suffix < bc.len() - prefix
        && ac[ac.len() - 1 - suffix] == bc[bc.len() - 1 - suffix]
    {
        suffix += 1;
    }
    prefix + suffix
}

pub fn merge_ranges(mut raw: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if raw.len() <= 1 {
        return raw;
    }
    raw.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(raw.len());
    for (s, e) in raw {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                if e > last.1 {
                    last.1 = e;
                }
                continue;
            }
        }
        merged.push((s, e));
    }
    merged
}

#[inline]
pub fn is_range_excluded(ranges: &[(usize, usize)], start: usize, end: usize) -> bool {
    if ranges.is_empty() {
        return false;
    }
    let mut lo = 0usize;
    let mut hi = ranges.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (s, e) = ranges[mid];
        if e <= start {
            lo = mid + 1;
        } else if s >= end {
            hi = mid;
        } else {
            return true;
        }
    }
    false
}

pub fn word_at_caret_bytes(text: &str, caret_byte: usize) -> Option<(usize, usize, &str)> {
    for m in word_re().find_iter(text) {
        let s = m.start();
        let e = m.end();
        if caret_byte >= s && caret_byte <= e {
            return Some((s, e, m.as_str()));
        }
        if s > caret_byte {
            break;
        }
    }
    None
}

/// Classifies a run of 2+ ASCII spaces at UTF-8 byte range `[start, start + len)`.
pub fn classify_space_run(text: &str, start: usize, len: usize) -> Option<&'static str> {
    if start == 0 || text.as_bytes()[start - 1] == b'\n' {
        return None;
    }
    let after = &text[start + len..];
    if after.is_empty() || after.starts_with('\n') || after.starts_with("\r\n") {
        return None;
    }
    let mut prev_chars = text[..start].chars().rev();
    let mut last_non_closer = None;
    for ch in prev_chars.by_ref() {
        if !TRAILING_CLOSERS.contains(&ch) {
            last_non_closer = Some(ch);
            break;
        }
    }
    let after_sentence = last_non_closer.map_or(false, |c| SENTENCE_ENDS.contains(&c));
    if after_sentence && len == 2 {
        return None;
    }
    Some(if after_sentence { "  " } else { " " })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polish_pronoun_handles_standalone_and_contractions() {
        assert_eq!(polish_pronoun_i("i am here"), "I am here");
        assert_eq!(polish_pronoun_i("if i can"), "if I can");
        assert_eq!(polish_pronoun_i("going to i'm"), "going to I'm");
        assert_eq!(polish_pronoun_i("in the"), "in the");
        assert_eq!(polish_pronoun_i("i'd love it"), "I'd love it");
    }

    #[test]
    fn with_first_capital_keeps_inner_capitals() {
        assert_eq!(with_first_capital("iPhone"), "iPhone");
        assert_eq!(with_first_capital("hello world"), "Hello world");
    }
}
