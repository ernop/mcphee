use crate::lexicon::{letter_order_of, places_in, web_typo_tokens};
use mcphee_core::spec::McPheeSpec;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const SENTENCE_START: &str = "";
pub const CLAUSE_START: &str = ",";

const TEXTS_TO_LEARN: usize = 3;
const GENERAL_ENGLISH_WORDS: f64 = 20_000.0;
const MAX_UNIGRAM_BOOST: f32 = 2.4;
const MAX_BIGRAM_BOOST: f32 = 2.6;
const MAX_CONFUSION_DISCOUNT: f32 = 0.65;
const COLLISION_RECENCY_DECAY: f64 = 0.88;
const COLLISION_PREF_SCALE: f32 = 1.45;
const MAX_COLLISION_PREF_BITS: f32 = 3.2;
const MIN_COLLISION_WEIGHT: f64 = 1.5;

const TYPE_MASK_CLASS: i32 = 0x0000_000F;
const TYPE_CLASS_TEXT: i32 = 0x0000_0001;
const TYPE_TEXT_FLAG_CAP_CHARACTERS: i32 = 0x0000_1000;
const TYPE_TEXT_FLAG_CAP_WORDS: i32 = 0x0000_2000;

pub const PRESS_EVENTS: [&str; 5] = ["tap", "long_press", "boundary", "enter", "backspace"];
pub const EDIT_EVENTS: [&str; 10] = [
    "swipe",
    "nav",
    "trackpad",
    "forward_delete",
    "backspace_swipe",
    "image_paste",
    "image_paste_menu",
    "png_commit",
    "png_paste_menu",
    "clip_paste",
];
pub const DOUBT_EVENTS: [&str; 5] = [
    "unexpected_selection",
    "selection_at_known_caret",
    "unsynced_selection",
    "own_move_selection",
    "input_restart",
];
const REVERT_KINDS: [&str; 5] = [
    "auto_correct_reverted",
    "suggestion_reverted",
    "capitalize_reverted",
    "edit_undone",
    "swipe_reverted",
];

#[inline]
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '\'' || c == '\u{2019}'
}

#[inline]
fn is_token_char(c: char) -> bool {
    is_word_char(c) || c.is_ascii_digit() || c == '-'
}

#[inline]
fn is_context_end(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | ';' | ':' | '\n')
}

#[inline]
fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2013}' | '\u{2014}')
}

#[inline]
fn is_sentence_end(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '\n')
}

#[inline]
fn is_sentence_quote(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '(' | ')' | '[' | ']' | '\u{201C}' | '\u{201D}' | '\u{2018}' | '\u{2019}'
    )
}

fn has_triple_repeat(s: &str) -> bool {
    let mut prev = None;
    let mut run = 0usize;
    for ch in s.chars() {
        if prev == Some(ch) {
            run += 1;
            if run >= 3 {
                return true;
            }
        } else {
            prev = Some(ch);
            run = 1;
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedCorrection {
    pub target: String,
    pub display: Option<String>,
    pub count: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TextSource {
    DraftCommit,
    LegacySessionCloseDraft,
    SessionFinalText,
}

impl Default for TextSource {
    fn default() -> Self {
        Self::DraftCommit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FieldCaps {
    Sentences,
    Words,
    Characters,
    Unknown,
}

impl Default for FieldCaps {
    fn default() -> Self {
        Self::Sentences
    }
}

impl FieldCaps {
    pub fn union(self, other: Self) -> Self {
        if self == other {
            self
        } else if self == Self::Sentences {
            other
        } else if other == Self::Sentences {
            self
        } else {
            Self::Unknown
        }
    }

    pub fn of(input_type: Option<i32>, auto_cap_enabled: Option<bool>) -> Self {
        match input_type {
            None => Self::Unknown,
            Some(it) => {
                if auto_cap_enabled == Some(false) {
                    Self::Sentences
                } else if (it & TYPE_MASK_CLASS) != TYPE_CLASS_TEXT {
                    Self::Sentences
                } else if (it & TYPE_TEXT_FLAG_CAP_CHARACTERS) != 0 {
                    Self::Characters
                } else if (it & TYPE_TEXT_FLAG_CAP_WORDS) != 0 {
                    Self::Words
                } else {
                    Self::Sentences
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TappedLetters {
    pub typed: String,
    pub on_merged_keys: String,
}

impl TappedLetters {
    pub fn may_be_only_keys(&self, word: &str) -> bool {
        let mut typed_mask = 0u32;
        for b in self.typed.bytes() {
            if b.is_ascii_lowercase() {
                typed_mask |= 1u32 << (b - b'a');
            }
        }
        let mut merged_mask = 0u32;
        for b in self.on_merged_keys.bytes() {
            if b.is_ascii_lowercase() {
                merged_mask |= 1u32 << (b - b'a');
            }
        }
        let mut any_merged = false;
        for b in word.bytes() {
            if b.is_ascii_lowercase() {
                let bit = 1u32 << (b - b'a');
                if (typed_mask & bit) == 0 {
                    return false;
                }
                if (merged_mask & bit) != 0 {
                    any_merged = true;
                }
            }
        }
        any_merged
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionSample {
    pub kind: String,
    #[serde(default)]
    pub before_word: Option<String>,
    #[serde(default)]
    pub after_word: Option<String>,
    #[serde(default)]
    pub operation_id: Option<String>,
    #[serde(default)]
    pub target_operation_id: Option<String>,
    #[serde(default = "default_applied")]
    pub outcome: String,
    #[serde(default)]
    pub offered_json: Option<String>,
    #[serde(default)]
    pub chosen_rank: Option<i32>,
    #[serde(default)]
    pub ts_ms: i64,
    #[serde(default)]
    pub session_id: Option<i64>,
}

fn default_applied() -> String {
    "applied".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedCounts {
    #[serde(default)]
    pub words: HashMap<String, i32>,
    #[serde(default)]
    pub pairs: HashMap<String, HashMap<String, i32>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceToken {
    pub lower: String,
    pub surface: String,
    pub sentence_start: bool,
    pub previous: String,
    pub whole: bool,
}

pub fn starts_sentence_chars(chars: &[char], start: usize) -> bool {
    let mut i = start;
    while i > 0 {
        let ch = chars[i - 1];
        if ch == ' ' || ch == '\t' || is_sentence_quote(ch) {
            i -= 1;
        } else {
            break;
        }
    }
    i == 0 || is_sentence_end(chars[i - 1])
}

pub fn context_of_chars(chars: &[char], at: usize) -> String {
    let mut end = at.min(chars.len());
    while end > 0 {
        let ch = chars[end - 1];
        if is_context_end(ch) {
            return SENTENCE_START.to_string();
        }
        if ch == ',' || (is_dash(ch) && end > 1 && chars[end - 2] == ' ') {
            return CLAUSE_START.to_string();
        }
        if ch.is_ascii_alphabetic() {
            break;
        }
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    let mut out = String::with_capacity(end - start);
    for &ch in &chars[start..end] {
        let mapped = if ch == '\u{2019}' { '\'' } else { ch.to_ascii_lowercase() };
        out.push(mapped);
    }
    out.trim_start_matches('\'').to_string()
}

pub fn context_of(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    context_of_chars(&chars, chars.len())
}

pub fn context_of_at_u16(text: &str, at_u16: usize) -> String {
    let mut chars = Vec::with_capacity(text.len());
    let mut u16_pos = 0usize;
    let mut at_char = 0usize;
    let mut found = false;
    for ch in text.chars() {
        if !found && u16_pos >= at_u16 {
            at_char = chars.len();
            found = true;
        }
        chars.push(ch);
        u16_pos += ch.len_utf16();
    }
    if !found {
        at_char = chars.len();
    }
    context_of_chars(&chars, at_char)
}

pub fn extract_clean_tokens_with_surface(original: &str, spec: &McPheeSpec) -> Vec<SurfaceToken> {
    let orig_chars: Vec<char> = original.chars().collect();
    let excl_bytes = spec.core_exclusion_byte_ranges(original);
    let text_chars: Vec<char> = if excl_bytes.is_empty() {
        orig_chars.clone()
    } else {
        let mut masked = orig_chars.clone();
        let mut excl_idx = 0usize;
        for (char_i, (byte_i, _)) in original.char_indices().enumerate() {
            while excl_idx < excl_bytes.len() && excl_bytes[excl_idx].1 <= byte_i {
                excl_idx += 1;
            }
            if excl_idx < excl_bytes.len()
                && byte_i >= excl_bytes[excl_idx].0
                && byte_i < excl_bytes[excl_idx].1
            {
                masked[char_i] = '\u{0000}';
            }
        }
        masked
    };

    let mut out = Vec::with_capacity(16);
    let n = text_chars.len();
    let mut i = 0usize;
    while i < n {
        while i < n && !is_token_char(text_chars[i]) {
            i += 1;
        }
        let start = i;
        while i < n && is_token_char(text_chars[i]) {
            i += 1;
        }
        if i > start {
            let raw: String = text_chars[start..i]
                .iter()
                .map(|&c| if c == '\u{2019}' { '\'' } else { c })
                .collect();
            let surface = raw.trim_matches(|c| c == '\'' || c == '-').to_string();
            let lower = surface.to_ascii_lowercase();
            if !lower.is_empty() && lower.bytes().any(|b| b.is_ascii_lowercase()) {
                let prev_is_letter = start > 0 && text_chars[start - 1].is_alphabetic();
                let next_is_letter = i < n && text_chars[i].is_alphabetic();
                let whole = !prev_is_letter && !next_is_letter;
                out.push(SurfaceToken {
                    lower,
                    surface,
                    sentence_start: starts_sentence_chars(&orig_chars, start),
                    previous: context_of_chars(&text_chars, start),
                    whole,
                });
            }
        }
    }
    out
}

pub fn is_automatic_capitals(surface: &str, sentence_start: bool, field_caps: FieldCaps) -> bool {
    if !surface.chars().any(char::is_uppercase) {
        return false;
    }
    let mut chars = surface.chars();
    let first_upper = chars.next().map_or(false, char::is_uppercase);
    let rest_has_upper = chars.any(char::is_uppercase);
    let first_only = first_upper && !rest_has_upper;
    let all_caps = !surface.chars().any(char::is_lowercase);
    if first_only && sentence_start {
        return true;
    }
    match field_caps {
        FieldCaps::Sentences => false,
        FieldCaps::Words => first_only,
        FieldCaps::Characters => all_caps,
        FieldCaps::Unknown => first_only || all_caps,
    }
}

pub fn capitals_copied_from_typed(typed: &str, after: &str) -> bool {
    if !after.chars().any(char::is_uppercase) || typed.is_empty() {
        return false;
    }
    let typed_all_caps = typed.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && !typed.chars().any(char::is_lowercase);
    if typed_all_caps && !after.chars().any(char::is_lowercase) {
        return true;
    }
    typed.chars().next().map_or(false, char::is_uppercase)
        && after.chars().next().map_or(false, char::is_uppercase)
}

fn is_eligible_unknown_token(tok: &str) -> bool {
    let len = tok.len();
    if !(3..=24).contains(&len) {
        return false;
    }
    if !tok.bytes().any(|b| b.is_ascii_lowercase()) {
        return false;
    }
    if web_typo_tokens().contains(tok) || has_triple_repeat(tok) {
        return false;
    }
    tok.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'\'')
}

fn majority_form(counts: &BTreeMap<String, i32>) -> Option<String> {
    let total: i32 = counts.values().sum();
    counts
        .iter()
        .find(|(_, &c)| c * 2 > total)
        .map(|(k, _)| k.clone())
}

fn select_canonical_surface(lower: &str, counts: &BTreeMap<String, i32>) -> String {
    if counts.is_empty() {
        return lower.to_string();
    }
    let mut best_form = lower;
    let mut best_count = -1i32;
    let mut total = 0i32;
    for (form, &c) in counts {
        total += c;
        let prefer_form = c > best_count
            || (c == best_count
                && form.chars().any(char::is_uppercase)
                && !best_form.chars().any(char::is_uppercase));
        if prefer_form {
            best_count = c;
            best_form = form.as_str();
        }
    }
    if best_count * 2 >= total {
        best_form.to_string()
    } else {
        lower.to_string()
    }
}

fn parse_offered_lower(raw_json: Option<&str>) -> Vec<String> {
    let Some(raw) = raw_json else {
        return Vec::new();
    };
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for elem in arr {
        if let Some(s) = elem.as_str() {
            let norm = s.trim().replace('\u{2019}', "'").to_ascii_lowercase();
            if !norm.is_empty() {
                out.push(norm);
            }
        }
    }
    out
}

/// Exact port of `PersonalTypingModel.TypedTokens`.
struct TypedTokens {
    text: Vec<char>,
    contradicted: Vec<bool>,
    bad: bool,
    start: usize,
    since: Vec<Vec<char>>,
    seen: usize,
    fresh: Option<bool>,
}

impl TypedTokens {
    fn new() -> Self {
        Self {
            text: Vec::new(),
            contradicted: Vec::new(),
            bad: false,
            start: 0,
            since: vec![Vec::new()],
            seen: 0,
            fresh: None,
        }
    }

    fn clear(&mut self) {
        self.text.clear();
        self.contradicted.clear();
        self.bad = false;
        self.start = 0;
        self.since.clear();
        self.since.push(Vec::new());
        self.seen = 0;
        self.fresh = None;
    }

    fn token_start(&self) -> usize {
        let mut i = self.text.len();
        while i > 0 && is_token_char(self.text[i - 1]) {
            i -= 1;
        }
        i
    }

    fn ends(&self, part: &[char], word: &[char]) -> Option<bool> {
        let wl = word.len();
        let pl = part.len();
        let before: Option<char> = if wl <= pl {
            if !part.ends_with(word) {
                return None;
            }
            if wl < pl {
                Some(part[pl - wl - 1])
            } else if self.start > 0 {
                Some(self.text[self.start - 1])
            } else {
                None
            }
        } else {
            let k = wl - pl;
            if k > self.start || !word.ends_with(part) {
                return None;
            }
            if self.text[self.start - k..self.start] != word[..k] {
                return None;
            }
            if self.start > k {
                Some(self.text[self.start - k - 1])
            } else {
                None
            }
        };
        Some(before.map_or(true, |c| !is_word_char(c)))
    }

    fn restart(&mut self) {
        self.start = self.text.len();
        self.since.clear();
        self.since.push(Vec::new());
        self.seen = 0;
    }

    fn doubt(&mut self) {
        let ts = self.token_start();
        for c in &mut self.contradicted[ts..] {
            *c = true;
        }
        self.bad = true;
    }

    fn end_token<F: FnMut(&str)>(&mut self, mut emit: F) {
        let i = self.token_start();
        let any_contradicted = self.contradicted[i..].iter().any(|&c| c);
        if i < self.text.len() && !any_contradicted && self.fresh != Some(false) {
            let tok: String = self.text[i..].iter().collect();
            emit(&tok);
        }
        self.bad = false;
        self.fresh = None;
    }

    fn press<F: FnMut(&str)>(
        &mut self,
        event_type: &str,
        label: Option<&str>,
        word: Option<&str>,
        emit: F,
    ) -> Result<(), String> {
        if !PRESS_EVENTS.contains(&event_type) {
            return Err(format!("NOT_A_PRESS {event_type}"));
        }
        if let Some(w_str) = word {
            if !w_str.is_empty() {
                let w_chars: Vec<char> = w_str.chars().collect();
                let found: Vec<Option<bool>> = self.since[self.seen..]
                    .iter()
                    .map(|part| self.ends(part, &w_chars))
                    .collect();
                if let Some(pos) = found.iter().position(|&f| f == Some(true)) {
                    self.seen += pos;
                    self.fresh = Some(found.last() == Some(&Some(true)));
                } else if found.last() == Some(&Some(false)) {
                    let p = self.text.len() - w_chars.len();
                    self.text.drain(0..p);
                    self.contradicted.drain(0..p);
                    self.restart();
                    self.fresh = Some(true);
                } else if let Some(pos) = found.iter().position(|&f| f == Some(false)) {
                    self.seen += pos;
                    self.fresh = Some(false);
                } else {
                    let ts = self.token_start();
                    for c in &mut self.contradicted[ts..] {
                        *c = true;
                    }
                    self.bad = true;
                }
            }
        }
        if event_type == "backspace" {
            if self.token_start() == self.text.len() {
                self.clear();
                return Ok(());
            }
            self.text.pop();
            self.contradicted.pop();
            if self.text.len() < self.start {
                self.restart();
            } else {
                self.since.push(self.text[self.start..].to_vec());
            }
            return Ok(());
        }
        let single_token_char = if event_type == "tap" || event_type == "long_press" {
            label.and_then(|l| {
                let mut it = l.chars();
                let first = it.next()?;
                if it.next().is_none() && is_token_char(first) {
                    Some(first)
                } else {
                    None
                }
            })
        } else {
            None
        };
        if let Some(ch) = single_token_char {
            let continues = self
                .text
                .last()
                .map_or(false, |&last| is_token_char(last));
            let is_bad = self.bad
                || (continues && self.contradicted.last().copied().unwrap_or(false));
            self.text.push(ch);
            self.contradicted.push(is_bad);
            self.since.push(self.text[self.start..].to_vec());
        } else {
            self.end_token(emit);
            let append_str = if event_type == "enter" {
                "\n"
            } else {
                label.ok_or_else(|| format!("KEY_EVENT_WITHOUT_LABEL {event_type}"))?
            };
            for ch in append_str.chars() {
                self.text.push(ch);
                self.contradicted.push(false);
            }
            self.restart();
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Writer {
    User,
    Recognizer,
    RecognizerInDoubt,
}

#[derive(Debug, Clone)]
struct DictationRec {
    words: Vec<String>,
    began_text: bool,
    ended_text: bool,
}

#[derive(Debug, Clone)]
struct PendingText {
    sid_key: i64,
    sessions: HashSet<i64>,
    text: String,
    field_caps: FieldCaps,
    boards: Vec<TappedLetters>,
}

#[derive(Debug, Clone)]
struct PendingCorrection {
    kind: String,
    before_low: String,
    before_raw: String,
    after_display: String,
    after_low: String,
    operation_id: Option<String>,
    offered_lower: Vec<String>,
    chosen_rank: Option<i32>,
}

#[derive(Debug, Clone, Default)]
struct Evidence {
    sessions: HashSet<i64>,
    contexts: HashSet<(Option<String>, Option<String>)>,
    surface_counts: BTreeMap<String, i32>,
}

#[derive(Debug, Clone, Copy)]
struct PairEvent {
    winner_is_first: bool,
    weight: f64,
}

/// Wire input for batch-building a `PersonalTypingModel` over JNI or JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyEventInput {
    pub session_id: i64,
    pub event_type: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub active_word_before: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteInput {
    pub session_id: i64,
    #[serde(default)]
    pub after_word: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationInput {
    pub session_id: i64,
    pub text: String,
    #[serde(default)]
    pub in_doubt: Vec<usize>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTextInput {
    #[serde(default)]
    pub final_text: Option<String>,
    #[serde(default)]
    pub session_id: Option<i64>,
    #[serde(default)]
    pub source: TextSource,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub field_caps: FieldCaps,
    #[serde(default)]
    pub board: Option<TappedLetters>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModelBuildBatch {
    #[serde(default)]
    pub key_events: Vec<KeyEventInput>,
    #[serde(default)]
    pub writes: Vec<WriteInput>,
    #[serde(default)]
    pub dictations: Vec<DictationInput>,
    #[serde(default)]
    pub session_texts: Vec<SessionTextInput>,
    #[serde(default)]
    pub typed_elsewhere: Vec<TypedCounts>,
    #[serde(default)]
    pub corrections: Vec<CorrectionSample>,
}

pub struct PersonalTypingModelBuilder {
    last_draft_by_session: HashMap<i64, String>,
    pending_texts: Vec<PendingText>,
    pending_msg_index: HashMap<String, usize>,
    sessions_by_message: HashMap<String, HashSet<i64>>,
    caps_by_message: HashMap<String, FieldCaps>,
    written_user: HashMap<i64, HashMap<String, i32>>,
    written_rec: HashMap<i64, HashMap<String, i32>>,
    written_rec_doubt: HashMap<i64, HashMap<String, i32>>,
    dictations: HashMap<i64, Vec<DictationRec>>,
    typed_tokens: HashMap<i64, TypedTokens>,
    typed_elsewhere: Vec<TypedCounts>,
    pending_accepts: Vec<PendingCorrection>,
    taken_back: HashMap<String, Option<String>>,
    legacy_revert_pair_counts: HashMap<(String, String), i32>,
    synthetic_session_seq: i64,
}

impl Default for PersonalTypingModelBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PersonalTypingModelBuilder {
    pub fn new() -> Self {
        Self {
            last_draft_by_session: HashMap::new(),
            pending_texts: Vec::new(),
            pending_msg_index: HashMap::new(),
            sessions_by_message: HashMap::new(),
            caps_by_message: HashMap::new(),
            written_user: HashMap::new(),
            written_rec: HashMap::new(),
            written_rec_doubt: HashMap::new(),
            dictations: HashMap::new(),
            typed_tokens: HashMap::new(),
            typed_elsewhere: Vec::new(),
            pending_accepts: Vec::new(),
            taken_back: HashMap::new(),
            legacy_revert_pair_counts: HashMap::new(),
            synthetic_session_seq: 0,
        }
    }

    pub fn apply_batch(&mut self, batch: PersonalModelBuildBatch) -> Result<(), String> {
        for ev in batch.key_events {
            self.add_key_event(
                ev.session_id,
                &ev.event_type,
                ev.label.as_deref(),
                ev.active_word_before.as_deref(),
            )?;
        }
        for w in batch.writes {
            self.add_write(w.session_id, w.after_word.as_deref());
        }
        for d in batch.dictations {
            self.add_dictation(
                d.session_id,
                &d.text,
                &d.in_doubt,
                d.before.as_deref(),
                d.after.as_deref(),
            );
        }
        for st in batch.session_texts {
            self.add_session_text(
                st.final_text.as_deref(),
                st.session_id,
                st.source,
                st.message_id.as_deref(),
                st.field_caps,
                st.board,
            );
        }
        for te in batch.typed_elsewhere {
            self.add_typed_elsewhere(te);
        }
        for c in batch.corrections {
            self.add_correction(c);
        }
        Ok(())
    }

    fn words_of(fragment: &str) -> Vec<String> {
        extract_clean_tokens_with_surface(fragment, McPheeSpec::default_spec())
            .into_iter()
            .map(|t| t.lower)
            .collect()
    }

    fn count_writer(&mut self, session_id: i64, writer: Writer, words: Vec<String>) {
        let map = match writer {
            Writer::User => &mut self.written_user,
            Writer::Recognizer => &mut self.written_rec,
            Writer::RecognizerInDoubt => &mut self.written_rec_doubt,
        };
        let counts = map.entry(session_id).or_default();
        for w in words {
            *counts.entry(w).or_insert(0) += 1;
        }
    }

    pub fn add_key_event(
        &mut self,
        session_id: i64,
        event_type: &str,
        label: Option<&str>,
        active_word_before: Option<&str>,
    ) -> Result<(), String> {
        let mut emitted: Vec<String> = Vec::new();
        {
            let tokens = self
                .typed_tokens
                .entry(session_id)
                .or_insert_with(TypedTokens::new);
            if EDIT_EVENTS.contains(&event_type) {
                tokens.end_token(|tok| emitted.push(tok.to_string()));
                tokens.clear();
            } else if DOUBT_EVENTS.contains(&event_type) {
                tokens.doubt();
            } else {
                tokens.press(event_type, label, active_word_before, |tok| {
                    emitted.push(tok.to_string())
                })?;
            }
        }
        for tok in emitted {
            let words = Self::words_of(&tok);
            self.count_writer(session_id, Writer::User, words);
        }
        Ok(())
    }

    pub fn add_write(&mut self, session_id: i64, after_word: Option<&str>) {
        if let Some(aw) = after_word {
            let words = Self::words_of(aw);
            self.count_writer(session_id, Writer::User, words);
        }
    }

    pub fn add_dictation(
        &mut self,
        session_id: i64,
        text: &str,
        in_doubt: &[usize],
        before: Option<&str>,
        after: Option<&str>,
    ) {
        let doubt_set: HashSet<usize> = in_doubt.iter().copied().collect();
        let mut finished = Vec::new();
        let mut unfinished = Vec::new();
        for (idx, word) in text.split_whitespace().enumerate() {
            if doubt_set.contains(&idx) {
                unfinished.push(word);
            } else {
                finished.push(word);
            }
        }
        if !finished.is_empty() {
            let words = Self::words_of(&finished.join(" "));
            self.count_writer(session_id, Writer::Recognizer, words);
        }
        if !unfinished.is_empty() {
            let words = Self::words_of(&unfinished.join(" "));
            self.count_writer(session_id, Writer::RecognizerInDoubt, words);
        }
        let began_text = before.map_or(false, |s| s.trim().is_empty());
        let ended_text = after.map_or(false, |s| s.trim().is_empty());
        self.dictations
            .entry(session_id)
            .or_default()
            .push(DictationRec {
                words: Self::words_of(text),
                began_text,
                ended_text,
            });
    }

    pub fn add_session_text(
        &mut self,
        final_text: Option<&str>,
        session_id: Option<i64>,
        source: TextSource,
        message_id: Option<&str>,
        field_caps: FieldCaps,
        board: Option<TappedLetters>,
    ) {
        let Some(raw) = final_text else {
            return;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let real_sid = session_id.map_or(false, |s| s > 0);
        let sid_key = if real_sid {
            session_id.unwrap()
        } else {
            self.synthetic_session_seq -= 1;
            self.synthetic_session_seq
        };
        let previous = if real_sid {
            self.last_draft_by_session
                .insert(sid_key, trimmed.to_string())
        } else {
            None
        };
        let from_close = source != TextSource::DraftCommit;
        if from_close && previous.as_deref() == Some(trimmed) {
            return;
        }
        let msg_key = message_id.and_then(|m| {
            let t = m.trim();
            if !t.is_empty() && !(from_close && previous.is_some()) {
                Some(t.to_string())
            } else {
                None
            }
        });
        if let Some(mk) = msg_key {
            let sessions = self.sessions_by_message.entry(mk.clone()).or_default();
            sessions.insert(sid_key);
            let sessions_clone = sessions.clone();
            let message_caps = *self
                .caps_by_message
                .entry(mk.clone())
                .and_modify(|c| *c = c.union(field_caps))
                .or_insert(field_caps);
            if let Some(&idx) = self.pending_msg_index.get(&mk) {
                let mut boards = self.pending_texts[idx].boards.clone();
                if let Some(b) = board {
                    if !boards.contains(&b) {
                        boards.push(b);
                    }
                }
                self.pending_texts[idx] = PendingText {
                    sid_key,
                    sessions: sessions_clone,
                    text: trimmed.to_string(),
                    field_caps: message_caps,
                    boards,
                };
            } else {
                let idx = self.pending_texts.len();
                let mut boards = Vec::new();
                if let Some(b) = board {
                    boards.push(b);
                }
                self.pending_texts.push(PendingText {
                    sid_key,
                    sessions: sessions_clone,
                    text: trimmed.to_string(),
                    field_caps: message_caps,
                    boards,
                });
                self.pending_msg_index.insert(mk, idx);
            }
            return;
        }
        let mut sessions = HashSet::new();
        sessions.insert(sid_key);
        let mut boards = Vec::new();
        if let Some(b) = board {
            boards.push(b);
        }
        self.pending_texts.push(PendingText {
            sid_key,
            sessions,
            text: trimmed.to_string(),
            field_caps,
            boards,
        });
    }

    pub fn add_typed_elsewhere(&mut self, counts: TypedCounts) {
        self.typed_elsewhere.push(counts);
    }

    pub fn add_correction(&mut self, sample: CorrectionSample) {
        if sample.outcome != "applied" {
            return;
        }
        let op_id = sample
            .operation_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let target_op_id = sample
            .target_operation_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if REVERT_KINDS.contains(&sample.kind.as_str()) {
            let before = sample
                .before_word
                .as_deref()
                .map(|s| s.trim().replace('\u{2019}', "'").to_ascii_lowercase());
            let after_low = sample
                .after_word
                .as_deref()
                .map(|s| s.trim().replace('\u{2019}', "'").to_ascii_lowercase());
            if let Some(tid) = target_op_id {
                self.taken_back.insert(tid, after_low);
                return;
            }
            if let (Some(b), Some(a)) = (before, after_low) {
                if !b.is_empty() && !a.is_empty() {
                    let pair = canonical_unordered_pair(&b, &a);
                    *self.legacy_revert_pair_counts.entry(pair).or_insert(0) += 1;
                }
            }
            return;
        }

        let before_raw = sample
            .before_word
            .as_deref()
            .map(|s| s.trim().replace('\u{2019}', "'"))
            .unwrap_or_default();
        let before = before_raw.to_ascii_lowercase();
        let after = sample
            .after_word
            .as_deref()
            .map(|s| s.trim().replace('\u{2019}', "'"))
            .unwrap_or_default();
        let after_low = after.to_ascii_lowercase();
        if before.is_empty() || after.is_empty() || after_low.is_empty() {
            return;
        }

        let offered_lower = parse_offered_lower(sample.offered_json.as_deref());
        match sample.kind.as_str() {
            "tap_suggestion_accepted"
            | "backward_fix_accepted"
            | "backward_alt_accepted"
            | "issue_chip_accepted"
            | "panel_fix_accepted"
            | "auto_correct"
            | "erased_retype" => {
                if sample.kind == "tap_suggestion_accepted" && before == after_low {
                    if let Some(tid) = target_op_id {
                        self.taken_back.entry(tid).or_insert(Some(before.clone()));
                    }
                }
                if before == after_low && (sample.chosen_rank.is_none() || offered_lower.len() < 2)
                {
                    return;
                }
                self.pending_accepts.push(PendingCorrection {
                    kind: sample.kind,
                    before_low: before,
                    before_raw,
                    after_display: after,
                    after_low,
                    operation_id: op_id,
                    offered_lower,
                    chosen_rank: sample.chosen_rank,
                });
            }
            _ => {}
        }
    }

    /// Collects all distinct candidate words that `build()` will pass to `is_verified_word`,
    /// allowing callers (e.g. JNI tests with custom Kotlin predicates) to resolve them in ONE batch.
    pub fn flush_and_collect_candidate_words(&mut self) -> Vec<String> {
        self.flush_typed_tokens();
        let spec = McPheeSpec::default_spec();
        let mut set: HashSet<String> = HashSet::new();
        for p in &self.pending_texts {
            for tok in extract_clean_tokens_with_surface(&p.text, spec) {
                set.insert(tok.lower);
                if tok.previous != SENTENCE_START && tok.previous != CLAUSE_START {
                    set.insert(tok.previous);
                }
            }
        }
        for te in &self.typed_elsewhere {
            for w in te.words.keys() {
                set.insert(w.clone());
            }
            for (prev, nexts) in &te.pairs {
                set.insert(prev.clone());
                for w in nexts.keys() {
                    set.insert(w.clone());
                }
            }
        }
        for entry in &self.pending_accepts {
            set.insert(entry.before_low.clone());
            set.insert(entry.after_low.clone());
            for o in &entry.offered_lower {
                set.insert(o.clone());
            }
            if let Some(ref op_id) = entry.operation_id {
                if let Some(Some(back)) = self.taken_back.get(op_id) {
                    set.insert(back.clone());
                }
            }
        }
        let mut out: Vec<String> = set.into_iter().collect();
        out.sort_unstable();
        out
    }

    fn flush_typed_tokens(&mut self) {
        let pending_toks: Vec<(i64, TypedTokens)> = self.typed_tokens.drain().collect();
        for (sid, mut toks) in pending_toks {
            let mut emitted = Vec::new();
            toks.end_token(|t| emitted.push(t.to_string()));
            for t in emitted {
                let words = Self::words_of(&t);
                self.count_writer(sid, Writer::User, words);
            }
        }
    }

    fn take_writer(&mut self, session_id: i64, writer: Writer, word: &str) -> Option<Writer> {
        let map = match writer {
            Writer::User => &mut self.written_user,
            Writer::Recognizer => &mut self.written_rec,
            Writer::RecognizerInDoubt => &mut self.written_rec_doubt,
        };
        let counts = map.get_mut(&session_id)?;
        let left = counts.get_mut(word)?;
        if *left == 0 {
            return None;
        }
        *left -= 1;
        Some(writer)
    }

    fn writers_of(&mut self, tokens: &[SurfaceToken], sessions: &[i64]) -> Vec<Option<Writer>> {
        tokens
            .iter()
            .map(|token| {
                for &sid in sessions {
                    if let Some(w) = self
                        .take_writer(sid, Writer::User, &token.lower)
                        .or_else(|| self.take_writer(sid, Writer::Recognizer, &token.lower))
                    {
                        return Some(w);
                    }
                }
                for &sid in sessions {
                    if let Some(w) = self.take_writer(sid, Writer::RecognizerInDoubt, &token.lower) {
                        return Some(w);
                    }
                }
                None
            })
            .collect()
    }

    pub fn build<F>(mut self, mut is_verified_word: F) -> PersonalTypingModel
    where
        F: FnMut(&str) -> bool,
    {
        self.flush_typed_tokens();
        let spec = McPheeSpec::default_spec();
        let mut session_unigram_counts: HashMap<String, i32> = HashMap::with_capacity(1024);
        let mut bigram_counts: HashMap<String, HashMap<String, i32>> = HashMap::with_capacity(1024);
        let mut unknown: HashMap<String, Evidence> = HashMap::new();
        let mut texts_with: HashMap<String, i32> = HashMap::with_capacity(1024);
        let mut distinct_sessions: HashSet<i64> = HashSet::new();
        let mut mended: Vec<(String, String)> = Vec::new();
        let mut session_total_tokens: i32 = 0;

        let pending_texts = std::mem::take(&mut self.pending_texts);
        for pending in pending_texts {
            let tokens = extract_clean_tokens_with_surface(&pending.text, spec);
            let mut sessions: Vec<i64> = pending.sessions.iter().copied().collect();
            sessions.sort_unstable();
            let writers = self.writers_of(&tokens, &sessions);

            // noteMendedWords
            let words_lower: Vec<String> = tokens.iter().map(|t| t.lower.clone()).collect();
            for &sid in &sessions {
                if let Some(dicts) = self.dictations.get(&sid) {
                    for dictation in dicts {
                        let places = places_in(&dictation.words, &words_lower);
                        let matched = places.iter().filter(|&&p| p >= 0).count();
                        if matched * 2 < places.len() {
                            continue;
                        }
                        let mut i = 0usize;
                        while i < places.len() {
                            let first = i;
                            while i < places.len() && places[i] < 0 {
                                i += 1;
                            }
                            let gone = i - first;
                            let before = if first > 0 {
                                Some(places[first - 1] as usize)
                            } else {
                                None
                            };
                            let after = if i < places.len() {
                                Some(places[i] as usize)
                            } else {
                                None
                            };
                            if gone > 0 && (before.is_some() || after.is_some()) {
                                let from = match before {
                                    Some(b) => b + 1,
                                    None => after.unwrap().saturating_sub(gone),
                                };
                                let until = match after {
                                    Some(a) => a,
                                    None => tokens.len().min(from + gone),
                                };
                                let nothing_else_stood_here = (before.is_some()
                                    || dictation.began_text)
                                    && (after.is_some() || dictation.ended_text);
                                for at in from..until {
                                    let changed = nothing_else_stood_here
                                        && until - from <= gone
                                        && writers[at].is_none();
                                    if tokens[at].whole
                                        && (writers[at] == Some(Writer::User) || changed)
                                    {
                                        let key = &words_lower[at];
                                        if let Some(pos) = mended.iter().position(|(k, _)| k == key)
                                        {
                                            mended.remove(pos);
                                        }
                                        mended.push((key.clone(), tokens[at].surface.clone()));
                                    }
                                }
                            }
                            i += 1;
                        }
                    }
                }
            }

            let kept: Vec<bool> = writers
                .iter()
                .map(|w| matches!(w, Some(Writer::User) | Some(Writer::Recognizer)))
                .collect();
            if !kept.iter().any(|&k| k) {
                continue;
            }
            let sid_key = pending.sid_key;
            let field_caps = pending.field_caps;
            let boards = &pending.boards;
            let mut seen_in_text: HashSet<String> = HashSet::new();
            distinct_sessions.insert(sid_key);

            for (i, token) in tokens.iter().enumerate() {
                if !kept[i] {
                    continue;
                }
                let tok = &token.lower;
                let surface = &token.surface;
                if is_verified_word(tok) {
                    *session_unigram_counts.entry(tok.clone()).or_insert(0) += 1;
                    session_total_tokens += 1;
                    if writers[i] == Some(Writer::User) && seen_in_text.insert(tok.clone()) {
                        *texts_with.entry(tok.clone()).or_insert(0) += 1;
                    }
                    let previous = &token.previous;
                    if previous == SENTENCE_START
                        || previous == CLAUSE_START
                        || (i > 0 && kept[i - 1] && is_verified_word(previous))
                    {
                        *bigram_counts
                            .entry(previous.clone())
                            .or_default()
                            .entry(tok.clone())
                            .or_insert(0) += 1;
                    }
                } else if is_eligible_unknown_token(tok)
                    && !boards.iter().any(|b| b.may_be_only_keys(tok))
                {
                    let ev = unknown.entry(tok.clone()).or_default();
                    ev.sessions.insert(sid_key);
                    let before = if i > 0 && kept[i - 1] {
                        Some(tokens[i - 1].lower.clone())
                    } else {
                        None
                    };
                    let after = if i + 1 < tokens.len() && kept[i + 1] {
                        Some(tokens[i + 1].lower.clone())
                    } else {
                        None
                    };
                    ev.contexts.insert((before, after));
                    if !is_automatic_capitals(surface, token.sentence_start, field_caps) {
                        let is_all_caps_shouting =
                            surface.len() > 4 && surface.bytes().all(|b| b.is_ascii_uppercase());
                        let record_form = if is_all_caps_shouting {
                            tok.clone()
                        } else {
                            surface.clone()
                        };
                        *ev.surface_counts.entry(record_form).or_insert(0) += 1;
                    }
                }
            }
        }

        // Apply typed_elsewhere counts.
        for te in self.typed_elsewhere {
            for (word, uses) in te.words {
                if !is_verified_word(&word) {
                    continue;
                }
                *session_unigram_counts.entry(word).or_insert(0) += uses;
                session_total_tokens += uses;
            }
            for (previous, nexts) in te.pairs {
                if !is_verified_word(&previous) {
                    continue;
                }
                let next_map = bigram_counts.entry(previous).or_default();
                for (word, uses) in nexts {
                    if is_verified_word(&word) {
                        *next_map.entry(word).or_insert(0) += uses;
                    }
                }
            }
        }

        let mut unigram_counts = session_unigram_counts;
        let mut total_tokens = session_total_tokens;
        let mut char_confusions = [0i32; 26 * 26];
        let mut pair_accepts: HashMap<String, BTreeMap<String, i32>> = HashMap::new();
        let mut pair_casing: HashMap<(String, String), BTreeMap<String, i32>> = HashMap::new();
        let mut remaining_legacy_reverts = self.legacy_revert_pair_counts;
        let mut restored: HashSet<String> = HashSet::new();
        let mut manually_corrected: HashSet<String> = HashSet::new();
        let mut kept_auto_corrections: HashMap<String, i32> = HashMap::new();
        let mut pair_events: HashMap<(String, String), Vec<PairEvent>> = HashMap::new();

        for entry in self.pending_accepts {
            if let Some(ref op_id) = entry.operation_id {
                if let Some(back_opt) = self.taken_back.get(op_id) {
                    if entry.kind == "auto_correct" {
                        let back = back_opt
                            .as_deref()
                            .unwrap_or(entry.before_low.as_str())
                            .to_string();
                        restored.insert(back.clone());
                        if is_verified_word(&back) && is_verified_word(&entry.after_low) {
                            record_pair_preference(
                                &mut pair_events,
                                &back,
                                &entry.after_low,
                                1.15,
                            );
                        }
                    }
                    continue;
                }
            } else {
                let key = canonical_unordered_pair(&entry.before_low, &entry.after_low);
                if let Some(rem) = remaining_legacy_reverts.get_mut(&key) {
                    if *rem > 0 {
                        *rem -= 1;
                        continue;
                    }
                }
            }

            if entry.kind == "tap_suggestion_accepted" && entry.offered_lower.len() >= 2 {
                let rank = entry.chosen_rank.or_else(|| {
                    entry
                        .offered_lower
                        .iter()
                        .position(|s| s == &entry.after_low)
                        .map(|p| p as i32)
                });
                if let Some(r) = rank {
                    if r > 0 && is_verified_word(&entry.after_low) {
                        let limit = (r as usize).min(entry.offered_lower.len());
                        for skipped in &entry.offered_lower[..limit] {
                            if skipped != &entry.after_low && is_verified_word(skipped) {
                                record_pair_preference(
                                    &mut pair_events,
                                    &entry.after_low,
                                    skipped,
                                    1.0,
                                );
                            }
                        }
                    } else if r == 0 && is_verified_word(&entry.after_low) {
                        if let Some(runner_up) = entry.offered_lower.get(1) {
                            if runner_up != &entry.after_low && is_verified_word(runner_up) {
                                record_pair_preference(
                                    &mut pair_events,
                                    &entry.after_low,
                                    runner_up,
                                    0.65,
                                );
                            }
                        }
                    }
                }
            } else if (entry.kind == "backward_fix_accepted"
                || entry.kind == "backward_alt_accepted")
                && entry.before_low != entry.after_low
                && is_verified_word(&entry.before_low)
                && is_verified_word(&entry.after_low)
            {
                record_pair_preference(&mut pair_events, &entry.after_low, &entry.before_low, 0.85);
            }

            if entry.before_low == entry.after_low {
                continue;
            }

            let before_b = entry.before_low.as_bytes();
            let after_b = entry.after_low.as_bytes();
            if before_b.len() == after_b.len() && (2..=20).contains(&before_b.len()) {
                let mut diffs = 0usize;
                let mut p1 = 0usize;
                let mut p2 = 0usize;
                for i in 0..before_b.len() {
                    if before_b[i] != after_b[i] {
                        diffs += 1;
                        if diffs == 1 {
                            p1 = i;
                        } else if diffs == 2 {
                            p2 = i;
                        } else {
                            break;
                        }
                    }
                }
                if diffs == 1 {
                    record_char_confusion(&mut char_confusions, before_b[p1], after_b[p1]);
                } else if diffs == 2
                    && !(p2 == p1 + 1 && before_b[p1] == after_b[p2] && before_b[p2] == after_b[p1])
                {
                    record_char_confusion(&mut char_confusions, before_b[p1], after_b[p1]);
                    record_char_confusion(&mut char_confusions, before_b[p2], after_b[p2]);
                }
            }

            if !is_verified_word(&entry.before_low) && is_verified_word(&entry.after_low) {
                if entry.kind == "auto_correct" {
                    *kept_auto_corrections
                        .entry(entry.before_low.clone())
                        .or_insert(0) += 1;
                } else {
                    manually_corrected.insert(entry.before_low.clone());
                }
                *pair_accepts
                    .entry(entry.before_low.clone())
                    .or_default()
                    .entry(entry.after_low.clone())
                    .or_insert(0) += 1;
                if !capitals_copied_from_typed(&entry.before_raw, &entry.after_display) {
                    *pair_casing
                        .entry((entry.before_low.clone(), entry.after_low.clone()))
                        .or_default()
                        .entry(entry.after_display.clone())
                        .or_insert(0) += 1;
                }
            }
        }

        let mut unlisted: HashSet<String> = HashSet::new();
        let mut learned: HashSet<String> = HashSet::new();
        let mut learned_display: HashMap<String, String> = HashMap::new();
        for (tok, ev) in unknown {
            let count = ev.sessions.len();
            if count < TEXTS_TO_LEARN
                || manually_corrected.contains(&tok)
                || (count as i32) <= kept_auto_corrections.get(&tok).copied().unwrap_or(0)
            {
                continue;
            }
            unlisted.insert(tok.clone());
            unigram_counts.insert(tok.clone(), count as i32);
            total_tokens += count as i32;
            if ev.contexts.len() > 1 || restored.contains(&tok) {
                learned.insert(tok.clone());
                pair_accepts.remove(&tok);
                let best_form = select_canonical_surface(&tok, &ev.surface_counts);
                if best_form != tok {
                    learned_display.insert(tok, best_form);
                }
            }
        }

        let mut verified_pairs: HashMap<String, VerifiedCorrection> =
            HashMap::with_capacity(pair_accepts.len());
        for (before_low, target_counts) in pair_accepts {
            let mut best_target: Option<String> = None;
            let mut best_count = 0i32;
            for (target, count) in target_counts {
                if count > best_count {
                    best_count = count;
                    best_target = Some(target);
                }
            }
            if let Some(target) = best_target {
                if best_count > 0 {
                    let display = pair_casing
                        .get(&(before_low.clone(), target.clone()))
                        .and_then(majority_form);
                    verified_pairs.insert(
                        before_low,
                        VerifiedCorrection {
                            target,
                            display,
                            count: best_count,
                        },
                    );
                }
            }
        }

        let mut pairwise_stats: HashMap<(String, String), (f64, f64)> =
            HashMap::with_capacity(pair_events.len());
        for (pair_key, ev_list) in pair_events {
            let mut w_first = 0.0f64;
            let mut w_second = 0.0f64;
            let mut decay = 1.0f64;
            for ev in ev_list.iter().rev() {
                if ev.winner_is_first {
                    w_first += ev.weight * decay;
                } else {
                    w_second += ev.weight * decay;
                }
                decay *= COLLISION_RECENCY_DECAY;
            }
            if w_first + w_second > 0.0 {
                pairwise_stats.insert(pair_key, (w_first, w_second));
            }
        }

        let by_letters = |keys: Vec<String>| -> Vec<String> {
            let ord = letter_order_of(&keys);
            ord.into_iter().map(|i| keys[i].clone()).collect()
        };
        let words = by_letters(unigram_counts.keys().cloned().collect());
        let words_after: HashMap<String, Vec<String>> = bigram_counts
            .iter()
            .map(|(k, m)| (k.clone(), by_letters(m.keys().cloned().collect())))
            .collect();
        let mended_words: Vec<String> = mended.into_iter().rev().map(|(_, s)| s).collect();
        let mut several_set: HashSet<String> = texts_with
            .into_iter()
            .filter(|&(_, c)| c >= TEXTS_TO_LEARN as i32)
            .map(|(k, _)| k)
            .collect();
        for w in &learned {
            several_set.insert(w.clone());
        }
        let mut words_of_several_texts: Vec<String> = several_set.into_iter().collect();
        words_of_several_texts.sort_by(|a, b| {
            let ca = unigram_counts.get(a).copied().unwrap_or(0);
            let cb = unigram_counts.get(b).copied().unwrap_or(0);
            cb.cmp(&ca).then_with(|| a.cmp(b))
        });

        PersonalTypingModel::from_parts(
            unigram_counts,
            bigram_counts,
            char_confusions,
            verified_pairs,
            learned,
            learned_display,
            unlisted,
            words,
            words_after,
            pairwise_stats,
            mended_words,
            words_of_several_texts,
            distinct_sessions.len() as i32,
            total_tokens,
        )
    }
}

fn canonical_unordered_pair(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

fn record_pair_preference(
    events: &mut HashMap<(String, String), Vec<PairEvent>>,
    winner: &str,
    loser: &str,
    weight: f64,
) {
    if winner.is_empty() || loser.is_empty() || winner == loser {
        return;
    }
    let (key, winner_is_first) = if winner < loser {
        ((winner.to_string(), loser.to_string()), true)
    } else {
        ((loser.to_string(), winner.to_string()), false)
    };
    events.entry(key).or_default().push(PairEvent {
        winner_is_first,
        weight,
    });
}

fn record_char_confusion(char_confusions: &mut [i32; 26 * 26], typed: u8, target: u8) {
    if typed.is_ascii_lowercase() && target.is_ascii_lowercase() && typed != target {
        char_confusions[(typed - b'a') as usize * 26 + (target - b'a') as usize] += 1;
    }
}

#[derive(Debug, Clone)]
pub struct PersonalTypingModel {
    unigram_counts: HashMap<String, i32>,
    bigram_counts: HashMap<String, HashMap<String, i32>>,
    char_confusions: [i32; 26 * 26],
    char_confusion_total: i32,
    followed: HashMap<String, i32>,
    verified_corrections: HashMap<String, VerifiedCorrection>,
    pub learned_words: HashSet<String>,
    learned_word_display: HashMap<String, String>,
    unlisted_words: HashSet<String>,
    pub words: Vec<String>,
    pub words_after: HashMap<String, Vec<String>>,
    pairwise_collision_stats: HashMap<(String, String), (f64, f64)>,
    pub mended_words: Vec<String>,
    pub words_of_several_texts: Vec<String>,
    pub session_count: i32,
    pub total_tokens: i32,
}

impl Default for PersonalTypingModel {
    fn default() -> Self {
        Self::empty()
    }
}

impl PersonalTypingModel {
    pub fn empty() -> Self {
        Self::from_parts(
            HashMap::new(),
            HashMap::new(),
            [0; 26 * 26],
            HashMap::new(),
            HashSet::new(),
            HashMap::new(),
            HashSet::new(),
            Vec::new(),
            HashMap::new(),
            HashMap::new(),
            Vec::new(),
            Vec::new(),
            0,
            0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        unigram_counts: HashMap<String, i32>,
        bigram_counts: HashMap<String, HashMap<String, i32>>,
        char_confusions: [i32; 26 * 26],
        verified_corrections: HashMap<String, VerifiedCorrection>,
        learned_words: HashSet<String>,
        learned_word_display: HashMap<String, String>,
        unlisted_words: HashSet<String>,
        words: Vec<String>,
        words_after: HashMap<String, Vec<String>>,
        pairwise_collision_stats: HashMap<(String, String), (f64, f64)>,
        mended_words: Vec<String>,
        words_of_several_texts: Vec<String>,
        session_count: i32,
        total_tokens: i32,
    ) -> Self {
        let char_confusion_total: i32 = char_confusions.iter().sum();
        let followed: HashMap<String, i32> = bigram_counts
            .iter()
            .map(|(k, next)| (k.clone(), next.values().sum()))
            .collect();
        Self {
            unigram_counts,
            bigram_counts,
            char_confusions,
            char_confusion_total,
            followed,
            verified_corrections,
            learned_words,
            learned_word_display,
            unlisted_words,
            words,
            words_after,
            pairwise_collision_stats,
            mended_words,
            words_of_several_texts,
            session_count,
            total_tokens,
        }
    }

    #[inline]
    pub fn is_ready(&self) -> bool {
        self.total_tokens > 0
            || !self.verified_corrections.is_empty()
            || self.char_confusion_total > 0
            || !self.pairwise_collision_stats.is_empty()
    }

    #[inline]
    pub fn has_collision_preferences(&self) -> bool {
        !self.pairwise_collision_stats.is_empty()
    }

    #[inline]
    pub fn uses(&self, word_lower: &str) -> i32 {
        self.unigram_counts.get(word_lower).copied().unwrap_or(0)
    }

    #[inline]
    pub fn word_share(&self, word_lower: &str) -> f32 {
        if self.total_tokens == 0 {
            0.0
        } else {
            self.uses(word_lower) as f32 / self.total_tokens as f32
        }
    }

    #[inline]
    pub fn uses_after(&self, previous: &str) -> i32 {
        self.followed.get(previous).copied().unwrap_or(0)
    }

    #[inline]
    pub fn pair_share(&self, previous: &str, word_lower: &str) -> f32 {
        let Some(next) = self.bigram_counts.get(previous) else {
            return 0.0;
        };
        let Some(&times) = next.get(word_lower) else {
            return 0.0;
        };
        let denom = self.followed.get(previous).copied().unwrap_or(0);
        if denom == 0 {
            0.0
        } else {
            times as f32 / denom as f32
        }
    }

    #[inline]
    pub fn display_for_learned_word<'a>(&'a self, word_lower: &'a str) -> Option<&'a str> {
        if self.learned_words.contains(word_lower) {
            Some(
                self.learned_word_display
                    .get(word_lower)
                    .map(String::as_str)
                    .unwrap_or(word_lower),
            )
        } else {
            None
        }
    }

    pub fn without(&self, removed: &HashSet<String>) -> Self {
        self.without_if_changed(removed)
            .unwrap_or_else(|| self.clone())
    }

    pub fn without_if_changed(&self, removed: &HashSet<String>) -> Option<Self> {
        let gone: HashSet<String> = self
            .unlisted_words
            .iter()
            .filter(|w| removed.contains(*w))
            .cloned()
            .collect();
        let mended: Vec<String> = self
            .mended_words
            .iter()
            .filter(|w| !removed.contains(&w.to_ascii_lowercase()))
            .cloned()
            .collect();
        let of_several: Vec<String> = self
            .words_of_several_texts
            .iter()
            .filter(|w| !removed.contains(*w))
            .cloned()
            .collect();
        if gone.is_empty()
            && mended == self.mended_words
            && of_several == self.words_of_several_texts
        {
            return None;
        }
        let mut unigram = self.unigram_counts.clone();
        let mut removed_tokens = 0i32;
        for w in &gone {
            if let Some(c) = unigram.remove(w) {
                removed_tokens += c;
            }
        }
        let learned: HashSet<String> = self
            .learned_words
            .iter()
            .filter(|w| !gone.contains(*w))
            .cloned()
            .collect();
        let learned_display: HashMap<String, String> = self
            .learned_word_display
            .iter()
            .filter(|(k, _)| !gone.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let unlisted: HashSet<String> = self
            .unlisted_words
            .iter()
            .filter(|w| !gone.contains(*w))
            .cloned()
            .collect();
        let words: Vec<String> = self
            .words
            .iter()
            .filter(|w| !gone.contains(*w))
            .cloned()
            .collect();
        Some(Self::from_parts(
            unigram,
            self.bigram_counts.clone(),
            self.char_confusions,
            self.verified_corrections.clone(),
            learned,
            learned_display,
            unlisted,
            words,
            self.words_after.clone(),
            self.pairwise_collision_stats.clone(),
            mended,
            of_several,
            self.session_count,
            self.total_tokens - removed_tokens,
        ))
    }

    #[inline]
    pub fn usage_bits(&self, word_lower: &str, rank: i32, least_uses: i32) -> f32 {
        let uses = self.uses(word_lower).max(least_uses);
        if uses == 0 {
            return 0.0;
        }
        ((1.0 + uses as f64 * 8.0 * (rank + 10) as f64 / GENERAL_ENGLISH_WORDS).ln()
            / std::f64::consts::LN_2) as f32
    }

    #[inline]
    pub fn bigram_count(&self, prev_lower: &str, word_lower: &str) -> i32 {
        self.bigram_counts
            .get(prev_lower)
            .and_then(|m| m.get(word_lower))
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub fn unigram_boost_bits(&self, word_lower: &str) -> f32 {
        let c = self.uses(word_lower);
        if c <= 0 {
            return 0.0;
        }
        (((1.0 + c as f64).ln() as f32) * 0.52).min(MAX_UNIGRAM_BOOST)
    }

    #[inline]
    pub fn bigram_boost_bits(&self, prev_lower: Option<&str>, word_lower: &str) -> f32 {
        let Some(prev) = prev_lower else {
            return 0.0;
        };
        if prev.is_empty() {
            return 0.0;
        }
        let c = self.bigram_count(prev, word_lower);
        if c <= 0 {
            return 0.0;
        }
        (((1.0 + c as f64).ln() as f32) * 0.85).min(MAX_BIGRAM_BOOST)
    }

    pub fn signed_pairwise_preference_bits(&self, cand_lower: &str, other_lower: &str) -> f32 {
        if cand_lower == other_lower || self.pairwise_collision_stats.is_empty() {
            return 0.0;
        }
        let (key, cand_is_first) = if cand_lower < other_lower {
            ((cand_lower.to_string(), other_lower.to_string()), true)
        } else {
            ((other_lower.to_string(), cand_lower.to_string()), false)
        };
        let Some(&(w_first, w_second)) = self.pairwise_collision_stats.get(&key) else {
            return 0.0;
        };
        let (wins_cand, wins_other) = if cand_is_first {
            (w_first, w_second)
        } else {
            (w_second, w_first)
        };
        if wins_cand + wins_other < MIN_COLLISION_WEIGHT {
            return 0.0;
        }
        if (wins_cand - wins_other).abs() < 0.75 {
            return 0.0;
        }
        let raw = (((wins_cand + 1.0) / (wins_other + 1.0)).ln() as f32) * COLLISION_PREF_SCALE;
        raw.clamp(-MAX_COLLISION_PREF_BITS, MAX_COLLISION_PREF_BITS)
    }

    pub fn top_next_words(&self, prev_lower: Option<&str>, limit: usize) -> Vec<String> {
        let Some(prev) = prev_lower else {
            return Vec::new();
        };
        if prev.is_empty() || limit == 0 {
            return Vec::new();
        }
        let Some(next_map) = self.bigram_counts.get(prev) else {
            return Vec::new();
        };
        let mut entries: Vec<(&str, i32)> = next_map
            .iter()
            .filter(|&(_, &v)| v >= 2)
            .map(|(k, &v)| (k.as_str(), v))
            .collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        entries
            .into_iter()
            .take(limit)
            .map(|(k, _)| k.to_string())
            .collect()
    }

    #[inline]
    pub fn substitution_cost_discount(&self, typed_char: u8, target_char: u8) -> f32 {
        let t = typed_char.to_ascii_lowercase();
        let g = target_char.to_ascii_lowercase();
        if !t.is_ascii_lowercase() || !g.is_ascii_lowercase() || t == g {
            return 0.0;
        }
        let count = self.char_confusions[(t - b'a') as usize * 26 + (g - b'a') as usize];
        if count <= 0 {
            return 0.0;
        }
        ((count as f32 / (count as f32 + 3.0)) * 0.65).min(MAX_CONFUSION_DISCOUNT)
    }

    #[inline]
    pub fn verified_correction(&self, raw_lower: &str) -> Option<&VerifiedCorrection> {
        self.verified_corrections.get(raw_lower)
    }

    pub fn summary_json(&self) -> serde_json::Value {
        let mut learned: Vec<&str> = self.learned_words.iter().map(String::as_str).collect();
        learned.sort_unstable();
        serde_json::json!({
            "isReady": self.is_ready(),
            "hasCollisionPreferences": self.has_collision_preferences(),
            "sessionCount": self.session_count,
            "totalTokens": self.total_tokens,
            "learnedWords": learned,
            "mendedWords": self.mended_words,
            "wordsOfSeveralTexts": self.words_of_several_texts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_of_handles_sentence_and_clause_boundaries() {
        assert_eq!(context_of("hello "), "hello");
        assert_eq!(context_of("hello, "), CLAUSE_START);
        assert_eq!(context_of("hello - "), CLAUSE_START);
        assert_eq!(context_of("hello. "), SENTENCE_START);
        assert_eq!(context_of("can\u{2019}t "), "can't");
    }

    #[test]
    fn learns_unknown_word_after_three_sessions_with_varied_context() {
        let mut b = PersonalTypingModelBuilder::new();
        for (sid, text) in [
            (1, "use SpaceX now"),
            (2, "launch SpaceX today"),
            (3, "visit SpaceX soon"),
        ] {
            for word in text.split_whitespace() {
                b.add_write(sid, Some(word));
            }
            b.add_session_text(Some(text), Some(sid), TextSource::DraftCommit, None, FieldCaps::Sentences, None);
        }
        let known: HashSet<&str> = ["use", "now", "launch", "today", "visit", "soon"]
            .into_iter()
            .collect();
        let model = b.build(|w| known.contains(w));
        assert!(model.learned_words.contains("spacex"));
        assert_eq!(model.display_for_learned_word("spacex"), Some("SpaceX"));
        assert_eq!(model.uses("spacex"), 3);
    }

    #[test]
    fn pairwise_collision_preference_is_antisymmetric() {
        let mut b = PersonalTypingModelBuilder::new();
        for _ in 0..3 {
            b.add_correction(CorrectionSample {
                kind: "tap_suggestion_accepted".to_string(),
                before_word: Some("he".to_string()),
                after_word: Some("we".to_string()),
                operation_id: None,
                target_operation_id: None,
                outcome: "applied".to_string(),
                offered_json: Some(r#"["he","we"]"#.to_string()),
                chosen_rank: Some(1),
                ts_ms: 0,
                session_id: Some(1),
            });
        }
        let model = b.build(|w| w == "he" || w == "we");
        let pref = model.signed_pairwise_preference_bits("we", "he");
        assert!(pref > 0.5);
        assert!((pref + model.signed_pairwise_preference_bits("he", "we")).abs() < 1e-6);
    }
}
