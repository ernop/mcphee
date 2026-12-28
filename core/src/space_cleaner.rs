use crate::spec::McPheeSpec;
use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

const SENTENCE_ENDS: &[char] = &['.', '!', '?', '\u{2026}'];
const TRAILING_CLOSERS: &[char] = &['"', '\'', '\u{2019}', '\u{201d}', ')', ']'];

const ESC_CHAR: char = '\u{E000}';
const SPAN_MARKER: char = '\u{E001}';
const LITERAL_ESC_MARKER: char = '\u{E002}';
const SPAN_END: char = '\u{E003}';
const NIBBLE_BASE: u32 = 0xE010;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanResult {
    pub text: String,
    pub change_count: usize,
}

fn symbol_other_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\p{So}$").unwrap())
}

#[inline]
fn is_symbol_other(c: char) -> bool {
    if c.is_ascii() {
        return false;
    }
    let mut buf = [0u8; 4];
    symbol_other_re().is_match(c.encode_utf8(&mut buf))
}

#[inline]
fn is_after_word(c: char) -> bool {
    !c.is_whitespace()
        && !matches!(
            c,
            '(' | '[' | '{' | '/' | '|' | '=' | '\u{2013}' | '\u{2014}' | '-'
        )
}

#[inline]
fn is_unattached(opt: Option<char>) -> bool {
    match opt {
        None => true,
        Some(c) => c.is_whitespace() || is_symbol_other(c),
    }
}

fn encode_span_token(index: usize, out: &mut String) {
    out.push(ESC_CHAR);
    out.push(SPAN_MARKER);
    let mut v = index;
    let start_len = out.len();
    loop {
        let nibble = (v & 0xF) as u32;
        out.push(char::from_u32(NIBBLE_BASE + nibble).unwrap());
        v >>= 4;
        if v == 0 {
            break;
        }
    }
    if out.len() == start_len {
        out.push(char::from_u32(NIBBLE_BASE).unwrap());
    }
    out.push(SPAN_END);
}

fn append_escaped_segment(segment: &str, out: &mut String) {
    for ch in segment.chars() {
        if ch == ESC_CHAR {
            out.push(ESC_CHAR);
            out.push(LITERAL_ESC_MARKER);
        } else {
            out.push(ch);
        }
    }
}

fn restore_protected_spans(encoded: &str, protected: &[String]) -> String {
    let chars: Vec<char> = encoded.chars().collect();
    let mut out = String::with_capacity(encoded.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == ESC_CHAR && i + 1 < chars.len() {
            match chars[i + 1] {
                LITERAL_ESC_MARKER => {
                    out.push(ESC_CHAR);
                    i += 2;
                    continue;
                }
                SPAN_MARKER => {
                    let mut j = i + 2;
                    let mut idx: usize = 0;
                    let mut shift: u32 = 0;
                    let mut valid = true;
                    while j < chars.len() && chars[j] != SPAN_END {
                        let code = chars[j] as u32;
                        if code < NIBBLE_BASE || code >= NIBBLE_BASE + 16 || shift >= 60 {
                            valid = false;
                            break;
                        }
                        idx |= ((code - NIBBLE_BASE) as usize) << shift;
                        shift += 4;
                        j += 1;
                    }
                    if valid && j < chars.len() && chars[j] == SPAN_END {
                        if let Some(span) = protected.get(idx) {
                            out.push_str(span);
                            i = j + 1;
                            continue;
                        }
                    }
                }
                _ => {}
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn collapse_multi_spaces(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < n {
        if chars[i] == ' ' {
            let run_start = i;
            while i < n && chars[i] == ' ' {
                i += 1;
            }
            let run_len = i - run_start;
            if run_len == 1 {
                out.push(' ');
            } else {
                let mut idx = run_start;
                while idx > 0 && TRAILING_CLOSERS.contains(&chars[idx - 1]) {
                    idx -= 1;
                }
                let after_sentence = idx > 0 && SENTENCE_ENDS.contains(&chars[idx - 1]);
                if after_sentence && run_len == 2 {
                    out.push_str("  ");
                } else {
                    *changes += 1;
                    if after_sentence {
                        out.push_str("  ");
                    } else {
                        out.push(' ');
                    }
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn remove_space_before_punct(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        if chars[i] == ' ' && out.last().copied().map_or(false, is_after_word) {
            let space_start = i;
            while i < n && chars[i] == ' ' {
                i += 1;
            }
            if i < n {
                let prev_before_last_space = if i - space_start == 1 {
                    out.last().copied()
                } else {
                    Some(' ')
                };
                let c = chars[i];
                let mut matched_len = 0usize;
                if c == ',' {
                    matched_len = 1;
                } else if c == ')' || c == ']' {
                    let is_face = match (chars.get(i + 1).copied(), chars.get(i + 2).copied()) {
                        (Some(':'), _) => true,
                        (Some('-'), Some(':')) => true,
                        _ => false,
                    };
                    if !is_face {
                        matched_len = 1;
                    }
                } else if matches!(c, '.' | '!' | '?') {
                    let after_sep_space =
                        matches!(prev_before_last_space, Some(',' | ';' | ':'));
                    let is_dots = c == '.' && chars.get(i + 1) == Some(&'.');
                    if !after_sep_space && !is_dots {
                        let mut end = i;
                        while end < n && matches!(chars[end], '.' | '!' | '?') {
                            end += 1;
                        }
                        let mut look = end;
                        while look < n
                            && matches!(
                                chars[look],
                                ')' | ']'
                                    | '}'
                                    | '"'
                                    | '\''
                                    | '\u{2019}'
                                    | '\u{201d}'
                                    | '*'
                                    | '_'
                                    | ','
                                    | ';'
                                    | ':'
                            )
                        {
                            look += 1;
                        }
                        if is_unattached(chars.get(look).copied()) {
                            matched_len = end - i;
                        }
                    }
                } else if c == ';' || c == ':' {
                    let mut look = i + 1;
                    while look < n && matches!(chars[look], '"' | '\'' | '\u{2019}' | '\u{201d}') {
                        look += 1;
                    }
                    if is_unattached(chars.get(look).copied()) {
                        matched_len = 1;
                    }
                }

                if matched_len > 0 {
                    *changes += 1;
                    out.extend_from_slice(&chars[i..i + matched_len]);
                    i += matched_len;
                    continue;
                }
            }
            out.extend_from_slice(&chars[space_start..i]);
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn remove_space_before_close_in_brackets(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(n);
    let mut in_open_bracket = false;
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c == '(' || c == '[' {
            in_open_bracket = true;
            out.push(c);
            i += 1;
        } else if c == ')' || c == ']' {
            in_open_bracket = false;
            out.push(c);
            i += 1;
        } else if in_open_bracket
            && c == ' '
            && out.last().copied().map_or(false, is_after_word)
        {
            let space_start = i;
            while i < n && chars[i] == ' ' {
                i += 1;
            }
            if i < n && (chars[i] == ')' || chars[i] == ']') {
                *changes += 1;
                // Do not emit spaces; next iteration emits closer and resets in_open_bracket.
            } else {
                out.extend_from_slice(&chars[space_start..i]);
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn move_sentence_end_after_space(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        if chars[i] == ' ' && out.last().copied().map_or(false, is_after_word) {
            let space_start = i;
            while i < n && chars[i] == ' ' {
                i += 1;
            }
            if i < n && matches!(chars[i], '.' | '!' | '?') {
                let next1 = chars.get(i + 1).copied();
                let next2 = chars.get(i + 2).copied();
                let starts_sentence = match (next1, next2) {
                    (Some(a), Some(b)) if a.is_ascii_uppercase() && b.is_ascii_lowercase() => true,
                    (Some('I'), next_after_i) => !next_after_i
                        .map_or(false, |c| c.is_ascii_alphanumeric() || c == '_'),
                    _ => false,
                };
                if starts_sentence {
                    *changes += 1;
                    out.push(chars[i]);
                    out.push(' ');
                    i += 1;
                    continue;
                }
            }
            out.extend_from_slice(&chars[space_start..i]);
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn remove_space_after_open(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if (c == '(' || c == '[') && chars.get(i + 1) == Some(&' ') {
            // Check whether preceded by emoticon eyes `[:;=][-']?[(\[]*`
            let mut k = out.len();
            while k > 0 && matches!(out[k - 1], '(' | '[') {
                k -= 1;
            }
            if k > 0 && matches!(out[k - 1], '-' | '\'') {
                k -= 1;
            }
            let is_face = k > 0 && matches!(out[k - 1], ':' | ';' | '=');

            let mut j = i + 1;
            while j < n && chars[j] == ' ' {
                j += 1;
            }
            let empty_box = j < n && matches!(chars[j], ')' | ']');

            out.push(c);
            if !is_face && !empty_box {
                *changes += 1;
                i = j;
            } else {
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn insert_missing_space_after_clause(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(n + 8);
    let mut i = 0;
    while i < n {
        if matches!(chars[i], ',' | '!' | '?' | ';') {
            let start = i;
            while i < n && matches!(chars[i], ',' | '!' | '?' | ';') {
                i += 1;
            }
            let followed_by_ascii_letter = i < n && chars[i].is_ascii_alphabetic();
            let valid_before = if let Some(&prev) = out.last() {
                if !prev.is_whitespace()
                    && !matches!(
                        prev,
                        '(' | '['
                            | '{'
                            | '"'
                            | '\''
                            | '\u{2018}'
                            | '\u{201c}'
                            | ','
                            | '!'
                            | '?'
                            | ';'
                    )
                {
                    true
                } else if matches!(prev, '"' | '\'') && out.len() >= 2 {
                    let prev2 = out[out.len() - 2];
                    !prev2.is_whitespace() && !matches!(prev2, '(' | '[' | '{')
                } else {
                    false
                }
            } else {
                false
            };
            out.extend_from_slice(&chars[start..i]);
            if valid_before && followed_by_ascii_letter {
                *changes += 1;
                out.push(' ');
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn insert_missing_space_after_period(line: &str, changes: &mut usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(n + 8);
    let mut i = 0;
    while i < n {
        if chars[i] == '.'
            && i + 2 < n
            && chars[i + 1].is_ascii_uppercase()
            && chars[i + 2].is_ascii_lowercase()
        {
            let before_ok = match out.last().copied() {
                Some(')' | ']' | '"' | '\'' | '\u{201d}') => true,
                Some(c) if c.is_ascii_lowercase() => {
                    out.len() >= 2 && out[out.len() - 2].is_ascii_lowercase()
                }
                _ => false,
            };
            out.push('.');
            if before_ok {
                *changes += 1;
                out.push(' ');
            }
            i += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out.into_iter().collect()
}

/// Full-block spacing hygiene pass (canonical Rust port of Android `SpaceCleaner`).
pub fn clean_spaces(input: &str) -> CleanResult {
    clean_spaces_with_spec(input, McPheeSpec::default_spec())
}

pub fn clean_spaces_with_spec(input: &str, spec: &McPheeSpec) -> CleanResult {
    if input.is_empty() {
        return CleanResult {
            text: String::new(),
            change_count: 0,
        };
    }
    let mut changes: usize = 0;

    // 1. Preserve URLs, www., emails, and inline backtick code verbatim via collision-free PUA tokens.
    let mut protected: Vec<String> = Vec::new();
    let mut encoded = String::with_capacity(input.len() + 16);
    let mut cursor = 0usize;
    for (s, e) in spec.core_exclusion_byte_ranges(input) {
        if s > cursor {
            append_escaped_segment(&input[cursor..s], &mut encoded);
        }
        let idx = protected.len();
        protected.push(input[s..e].to_string());
        encode_span_token(idx, &mut encoded);
        cursor = e;
    }
    if cursor < input.len() {
        append_escaped_segment(&input[cursor..], &mut encoded);
    }

    // 2. Strip ZWSP/BOM while keeping ZWJ/ZWNJ intact; replace NBSP/tabs runs with a space.
    let mut working = String::with_capacity(encoded.len());
    let mut in_nbsp_tab = false;
    for ch in encoded.chars() {
        if ch == '\u{200B}' || ch == '\u{FEFF}' {
            changes += 1;
            continue;
        }
        if ch == '\u{00A0}' || ch == '\t' {
            if !in_nbsp_tab {
                changes += 1;
                working.push(' ');
                in_nbsp_tab = true;
            }
        } else {
            in_nbsp_tab = false;
            working.push(ch);
        }
    }

    // 3. Per-line spacing and punctuation normalization.
    let mut cleaned_lines: Vec<String> = Vec::new();
    for raw_line in working.split('\n') {
        let trimmed_end = raw_line.trim_end_matches(' ');
        if trimmed_end.len() != raw_line.len() {
            changes += 1;
        }
        let trimmed_start = trimmed_end.trim_start_matches(' ');
        if trimmed_start.len() != trimmed_end.len() {
            changes += 1;
        }
        let mut line = collapse_multi_spaces(trimmed_start, &mut changes);
        line = remove_space_before_punct(&line, &mut changes);
        line = remove_space_before_close_in_brackets(&line, &mut changes);
        line = move_sentence_end_after_space(&line, &mut changes);
        line = remove_space_after_open(&line, &mut changes);
        line = insert_missing_space_after_clause(&line, &mut changes);
        line = insert_missing_space_after_period(&line, &mut changes);
        cleaned_lines.push(line);
    }

    let out = restore_protected_spans(&cleaned_lines.join("\n"), &protected);
    let change_count = if out == input { 0 } else { changes.max(1) };
    CleanResult {
        text: out,
        change_count,
    }
}

#[cfg(test)]
mod tests {
    use super::{clean_spaces, CleanResult};

    #[test]
    fn cleans_repeated_spaces_nbsp_stray_and_missing_punctuation_spaces() {
        let messy = "  Hello\u{00A0}\u{00A0},   world ! This  is ( nice ) .Next line,here\u{200B}  \n  Second\t\tline . ";
        let res = clean_spaces(messy);
        assert_eq!(
            res.text,
            "Hello, world! This is (nice). Next line, here\nSecond line."
        );
        assert!(res.change_count > 0);
    }

    #[test]
    fn preserves_urls_emails_decimals_ellipses_and_filenames() {
        let clean = "Check https://github.com/ernop/mcphee-keyboard and KeyboardView.kt or test@example.com for 3.14 ... ok.";
        let res = clean_spaces(clean);
        assert_eq!(res.text, clean);
        assert_eq!(res.change_count, 0);
    }

    #[test]
    fn preserves_zwj_emoji_and_zwnj_while_stripping_zwsp_and_bom() {
        let with_emoji = "\u{FEFF}Hello  👩\u{200D}💻 and 👨\u{200D}👩\u{200D}👧\u{200D}👦 and می\u{200C}خواهم\u{200B} !";
        let res = clean_spaces(with_emoji);
        assert_eq!(
            res.text,
            "Hello 👩\u{200D}💻 and 👨\u{200D}👩\u{200D}👧\u{200D}👦 and می\u{200C}خواهم!"
        );
        assert!(res.change_count > 0);
    }

    #[test]
    fn preserves_literal_pua_alongside_protected_urls() {
        let text = "Marker \u{E000}0\u{E001} and \u{E000}\u{E001}\u{E010}\u{E003}  plus https://example.com/a,b and \u{E000}\u{200B}\u{E001}  ok.";
        let res = clean_spaces(text);
        assert_eq!(
            res.text,
            "Marker \u{E000}0\u{E001} and \u{E000}\u{E001}\u{E010}\u{E003} plus https://example.com/a,b and \u{E000}\u{E001} ok."
        );
        assert!(res.change_count > 0);

        let already_clean = "Keep \u{E000}0\u{E001} with https://fuseki.net and user@example.com.";
        assert_eq!(
            clean_spaces(already_clean),
            CleanResult {
                text: already_clean.to_string(),
                change_count: 0,
            }
        );
    }

    #[test]
    fn preserves_backtick_code_and_deliberate_two_space_sentence_gaps() {
        let text = "Run `foo  bar , baz` now.  Second sentence stays intact.   Third collapses.";
        let res = clean_spaces(text);
        assert_eq!(
            res.text,
            "Run `foo  bar , baz` now.  Second sentence stays intact.  Third collapses."
        );
        assert!(res.change_count > 0);
    }

    #[test]
    fn keeps_space_before_mark_that_begins_something() {
        for text in [
            "ok :)",
            "ok :-) see you",
            "I lost it :( so sad",
            "no :(( why",
            "no :'( why",
            "no ): why",
            "fun :D",
            "nice ;P",
            "love you :*",
            "hm :/ maybe",
            "the .env file",
            "a .50 bolt",
            "run ./gradlew or ../x",
            "the .NET one",
            "wait ... ok",
            "wait .. ok",
            "use !important here",
            "use \"!important\" here",
            "!important",
            "a != b",
            "x := 5",
            "done :tada: today",
            "on :8080",
            "- [ ] task",
            "- [x] task",
            "f( )",
            "yes / ? / no",
            "- ? maybe",
            "Time: ? Place: ?",
            "one, ?, three",
            "either / or",
            "he said \"hi\" there",
        ] {
            assert_eq!(
                clean_spaces(text),
                CleanResult {
                    text: text.to_string(),
                    change_count: 0,
                },
                "failed on {text:?}"
            );
        }
    }

    #[test]
    fn removes_space_before_closing_punct_and_moves_sentence_end() {
        for (typed, expected) in [
            ("hello , world", "hello, world"),
            ("hello ,world", "hello, world"),
            ("world !", "world!"),
            ("really ?! yes", "really?! yes"),
            ("really ? ! yes", "really?! yes"),
            ("note : this", "note: this"),
            ("wait ; then", "wait; then"),
            ("\"the end .\" he said", "\"the end.\" he said"),
            ("**wow !** yes", "**wow!** yes"),
            ("( really ?), yes", "(really?), yes"),
            ("a ) first", "a) first"),
            ("👍 !", "👍!"),
            ("great !👍", "great!👍"),
            ("you know who :😀", "you know who:😀"),
            ("( nice ): yes", "(nice): yes"),
            ("see [ 1 ]: here", "see [1]: here"),
            ("see https://example.com/x .", "see https://example.com/x."),
            ("done .Next one", "done. Next one"),
            ("done .I'm off", "done. I'm off"),
            ("at 5 ?Then go", "at 5? Then go"),
            ("at 5 .Then go", "at 5. Then go"),
        ] {
            assert_eq!(clean_spaces(typed).text, expected, "failed on {typed:?}");
        }
    }

    #[test]
    fn long_run_of_brackets_is_linear() {
        let run = "(".repeat(50_000);
        assert_eq!(
            clean_spaces(&run),
            CleanResult {
                text: run,
                change_count: 0,
            }
        );
    }
}
