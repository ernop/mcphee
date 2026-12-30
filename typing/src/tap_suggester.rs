use crate::geometry::{
    KeyGeometry, SpaceReach, SwipePoint, TouchCalibrationProfile, ROW_ASPECT, TYPICAL_PRESS_STD_X,
};
use crate::lexicon::{
    default_contractions, for_each_indexed_word, has_inner_capital, inner_capitals, is_apostrophe,
    letter_word_rank, parse_common_names, parse_word_list, skip_stripped_set, web_typo_tokens,
    with_first_capital, LexiconFilter, LexiconWordTier, ListedWords, OneLetterWords,
    SwipeBigramTable, UserOverlay, EXTENDED_HUNSPELL_RANK,
};
use crate::meant_word::{
    letters_of, touched_letters, with_case_of, BeginningOdds, GeneralWordInput,
    GeneralWords, LiveReading, MeantWord, MeantWordQuestion, MeantWordRule, OwnBeginnings,
    OwnWords, RuleKeys, ScoredForRule, TapPress, TouchChances, WordReading, EVIDENCE_COUNT,
};
use crate::personal_model::{context_of, PersonalTypingModel, SENTENCE_START};
use mcphee_core::style::{
    is_plain_standard_token, style_norm, PersonalFormIndex, PersonalShorthandRule,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

pub const ROW_WORDS: usize = 4;
pub const MAX_ACTIVE_WORD_CHARS: usize = 24;
const MAX_SPATIAL_LEN: usize = 20;

const ALIGNED_SLIP_COST: f32 = 1.375;
const EXTRA_PRESS_DOUBLED_COST: f32 = 3.3;
const EXTRA_PRESS_NEAR_COST: f32 = 3.8;
const EXTRA_PRESS_FAR_COST: f32 = 4.5;
const MISSED_LETTER_DOUBLED_COST: f32 = 2.4;
const MISSED_LETTER_NEAR_COST: f32 = 3.0;
const MISSED_LETTER_FAR_COST: f32 = 3.9;
const SWAPPED_PRESSES_COST: f32 = 3.6;
const MISSED_APOSTROPHE_COST: f32 = 1.8;
const REAL_WORD_COMMON_RANK: i32 = 4_000;
const EXACT_SPLIT_MAX_RANK: i32 = 30_000;
const CONTACT_NAME_RANK: i32 = 1_500;
const SPACE_REACH_FREE_SIGMAS: f32 = 3.5;
const LOW_PRESS_BONUS: f32 = 1.0;
const CONTEXT_CACHE_BONUS: f32 = 4.2;
const DOCUMENT_CONTEXT_CORR_BONUS: f32 = 1.45;
const PROPER_NOUN_PRIOR_PENALTY: f32 = 1.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TapSuggestionKind {
    Contraction,
    Correction,
    Split,
    Completion,
    Literal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TapSuggestion {
    pub word: String,
    pub auto_commit: bool,
    pub kind: TapSuggestionKind,
    pub label: String,
}

impl TapSuggestion {
    pub fn new(word: String, auto_commit: bool, kind: TapSuggestionKind) -> Self {
        let label = word.clone();
        Self {
            word,
            auto_commit,
            kind,
            label,
        }
    }

    pub fn with_label(
        word: String,
        auto_commit: bool,
        kind: TapSuggestionKind,
        label: String,
    ) -> Self {
        Self {
            word,
            auto_commit,
            kind,
            label,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWordSlice {
    pub word: String,
    pub chars_before_cursor: usize,
    pub chars_after_cursor: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleVerdict {
    pub version: String,
    pub letters: String,
    pub other: Option<String>,
    pub margin: Option<f32>,
    pub chance: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinuationAdvice {
    pub exact_longer_count: u32,
    pub exact_keys: u32,
    pub possible_keys: u32,
    pub all_letter_keys: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordDecisionOutput {
    pub candidates: Vec<TapSuggestion>,
    pub verdict: Option<RuleVerdict>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<Vec<TapSuggestion>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readings: Option<Vec<WordReading>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continuation: Option<ContinuationAdvice>,
}

#[derive(Debug, Clone)]
pub struct WordQuestion {
    pub word: String,
    pub previous: String,
    pub is_letter_here: bool,
    pub presses: Vec<TapPress>,
    pub may_change: bool,
    pub letters_follow: bool,
    pub kept: bool,
    pub automatic_capitals: bool,
    pub expands_shorthands: bool,
    pub literal: bool,
    pub profile: String,
    pub forms: Arc<PersonalFormIndex>,
}

impl WordQuestion {
    pub fn touched(&self) -> String {
        touched_letters(&self.word, &self.presses)
    }

    pub fn part(&self, from_char: usize, until_char: usize) -> Self {
        let sub_word: String = self
            .word
            .chars()
            .skip(from_char)
            .take(until_char - from_char)
            .collect();
        let sub_presses = if self.presses.is_empty() {
            Vec::new()
        } else {
            self.presses[from_char..until_char].to_vec()
        };
        Self {
            word: sub_word,
            presses: sub_presses,
            ..self.clone()
        }
    }

    pub fn concat(&self, other: &Self) -> Self {
        let mut word = self.word.clone();
        word.push_str(&other.word);
        let mut presses = self.presses.clone();
        presses.extend(other.presses.iter().cloned());
        Self {
            word,
            presses,
            ..self.clone()
        }
    }

    pub fn as_touched(&self) -> Self {
        let touched = self.touched();
        let tchars: Vec<char> = touched.chars().collect();
        let presses = self
            .presses
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut cp = p.clone();
                cp.ch = tchars[i];
                cp.was_read = false;
                cp
            })
            .collect();
        Self {
            word: touched,
            presses,
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct KeptWords {
    letters: HashSet<String>,
}

impl KeptWords {
    pub fn from_words<I: IntoIterator<Item = String>>(iter: I) -> Self {
        let mut out = Self::default();
        for w in iter {
            out.add(&w);
        }
        out
    }

    pub fn add(&mut self, word: &str) {
        self.letters.insert(letters_of(word));
    }

    pub fn contains(&self, word: &str) -> bool {
        let inside = Self::inside_of(word);
        self.letters.iter().any(|w| Self::inside_of(w) == inside)
    }

    pub fn any_begins_with(&self, word: &str) -> bool {
        let inside = Self::inside_of(word);
        self.letters
            .iter()
            .any(|w| Self::inside_of(w).starts_with(&inside))
    }

    fn inside_of(word: &str) -> String {
        letters_of(word).trim_matches('\'').to_string()
    }
}

// =========================================================================
// TypedLetters (exact port of TypedLetters.kt)
// =========================================================================

pub struct TypedLetters {
    open: Vec<bool>,
    chosen: Vec<bool>,
    pub has_open: bool,
    pub has_chosen: bool,
    pub is_spelled_out: bool,
    geometry: Arc<KeyGeometry>,
}

impl TypedLetters {
    pub fn of(
        word: &str,
        presses: &[TapPress],
        geometry: Arc<KeyGeometry>,
        letters_follow: bool,
    ) -> Self {
        let chars: Vec<char> = word.chars().collect();
        let n = chars.len();
        debug_assert!(presses.is_empty() || presses.len() == n);
        let known: Vec<bool> = (0..n)
            .map(|i| !presses.is_empty() && presses[i].is_known())
            .collect();
        let chosen: Vec<bool> = (0..n)
            .map(|i| !presses.is_empty() && presses[i].chosen)
            .collect();
        let whole: Vec<bool> = (0..n)
            .map(|i| !presses.is_empty() && presses[i].whole)
            .collect();
        let is_merged = |c: char| c.is_ascii() && geometry.is_merged_char(c as u8);
        let is_tap_merged = |c: char| c.is_ascii() && geometry.is_tap_on_merged_key(c as u8);
        let others_decided = letters_follow
            || (0..n).any(|i| !known[i] && is_merged(chars[i]) && !is_tap_merged(chars[i]));
        let open: Vec<bool> = (0..n)
            .map(|i| is_tap_merged(chars[i]) && !chosen[i] && !whole[i] && (known[i] || !others_decided))
            .collect();
        let has_open = open.iter().any(|&v| v);
        let has_chosen = chosen.iter().any(|&v| v);
        let is_spelled_out =
            !has_open && has_chosen && (chosen.iter().all(|&v| v)
                || (0..n).any(|i| chosen[i] && is_merged(chars[i])));
        Self {
            open,
            chosen,
            has_open,
            has_chosen,
            is_spelled_out,
            geometry,
        }
    }

    fn literal(&self, word: &str) -> bool {
        self.is_spelled_out || (!self.has_open
            && word.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && !word.chars().any(char::is_lowercase))
    }

    pub fn reads(&self, word: &str, typed: &str, from: usize) -> bool {
        let wb = word.as_bytes();
        let tb = typed.as_bytes();
        if word.is_ascii() && typed.is_ascii() {
            if wb.len() < tb.len() {
                return false;
            }
            for i in from..tb.len() {
                if wb[i] != tb[i] && !(self.open[i] && self.geometry.same_key(wb[i], tb[i])) {
                    return false;
                }
            }
            return true;
        }
        let wc: Vec<char> = word.chars().collect();
        let tc: Vec<char> = typed.chars().collect();
        if wc.len() < tc.len() {
            return false;
        }
        for i in from..tc.len() {
            let same = wc[i].is_ascii()
                && tc[i].is_ascii()
                && self.geometry.same_key(wc[i] as u8, tc[i] as u8);
            if wc[i] != tc[i] && !(self.open[i] && same) {
                return false;
            }
        }
        true
    }

    pub fn same_keys(&self, word: &str, typed: &str) -> bool {
        let wb = word.as_bytes();
        let tb = typed.as_bytes();
        if word.is_ascii() && typed.is_ascii() {
            if wb.len() < tb.len() {
                return false;
            }
            for i in 0..tb.len() {
                if wb[i] != tb[i] && !(!self.chosen[i] && self.geometry.same_key(wb[i], tb[i])) {
                    return false;
                }
            }
            return true;
        }
        let wc: Vec<char> = word.chars().collect();
        let tc: Vec<char> = typed.chars().collect();
        if wc.len() < tc.len() {
            return false;
        }
        for i in 0..tc.len() {
            let same = wc[i].is_ascii()
                && tc[i].is_ascii()
                && self.geometry.same_key(wc[i] as u8, tc[i] as u8);
            if wc[i] != tc[i] && !(!self.chosen[i] && same) {
                return false;
            }
        }
        true
    }

    pub fn keeps_chosen(&self, word: &str, typed: &str, completion: bool) -> bool {
        if !self.has_chosen {
            return true;
        }
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        let tc: Vec<char> = typed.chars().collect();
        let places: Vec<usize> = tc
            .iter()
            .enumerate()
            .filter(|(_, c)| c.is_alphabetic())
            .map(|(i, _)| i)
            .collect();
        let shift: usize = if completion {
            0
        } else {
            letters.len().abs_diff(places.len())
        };
        let mut next = 0usize;
        for (n, &p) in places.iter().enumerate() {
            if !self.chosen[p] {
                continue;
            }
            let lo = next.max(n.saturating_sub(shift));
            let hi = (n + shift).min(letters.len().saturating_sub(1));
            if lo > hi || letters.is_empty() {
                return false;
            }
            let target = tc[p];
            let mut found = None;
            for at in lo..=hi {
                if letters[at] == target {
                    found = Some(at);
                    break;
                }
            }
            match found {
                Some(at) => next = at + 1,
                None => return false,
            }
        }
        true
    }
}

// =========================================================================
// Internal Lexicon & Scoring Helpers
// =========================================================================

#[derive(Clone)]
struct LexEntry {
    lower: String,
    display: String,
    rank: i32,
    word_id: i32,
    is_proper_noun: bool,
    is_no_suggest: bool,
    is_person_name: bool,
    is_also_common_name: bool,
    exact_only: bool,
    ambiguous: bool,
}

#[derive(Clone)]
struct ScoredCand {
    display: String,
    norm_lower: String,
    kind: TapSuggestionKind,
    score: f32,
    is_curated: bool,
    is_merged_exact: bool,
    is_person_name: bool,
    is_proper_noun: bool,
    adjusted: f32,
    tier: i32,
}

struct PrefixTrieNode {
    edge_start: u32,
    edge_len: u8,
    term_start: u32,
    term_len: u16,
    child_mask: u32,
    longer_count: u32,
    best_longer: [u32; 3],
}

/// Compact immutable physical-key prefix trie built once per layout geometry.
/// Shared by prefix-continuation cues and variable-length / unfinished-tail split search.
struct KeyPrefixTrie {
    nodes: Vec<PrefixTrieNode>,
    edges: Vec<(u8, u32)>,
    terms: Vec<u32>,
    all_letter_keys: u32,
}

impl KeyPrefixTrie {
    fn build(entries: &[LexEntry], geom: &KeyGeometry) -> Self {
        let mut all_letter_keys = 0u32;
        for b in b'a'..=b'z' {
            all_letter_keys |= 1u32 << geom.key_index_of(b);
        }
        struct BuildNode {
            children: Vec<(u8, usize)>,
            terms: Vec<u32>,
        }
        let mut bnodes = vec![BuildNode {
            children: Vec::new(),
            terms: Vec::new(),
        }];
        for (idx, entry) in entries.iter().enumerate() {
            if entry.is_no_suggest || entry.exact_only || entry.lower.is_empty() {
                continue;
            }
            if !entry.lower.bytes().all(|b| b.is_ascii_lowercase()) {
                continue;
            }
            let mut cur = 0usize;
            for b in entry.lower.bytes() {
                let k = geom.key_index_of(b) as u8;
                let next = match bnodes[cur].children.iter().find(|&&(ck, _)| ck == k) {
                    Some(&(_, child)) => child,
                    None => {
                        let nid = bnodes.len();
                        bnodes.push(BuildNode {
                            children: Vec::new(),
                            terms: Vec::new(),
                        });
                        bnodes[cur].children.push((k, nid));
                        nid
                    }
                };
                cur = next;
            }
            bnodes[cur].terms.push(idx as u32);
        }

        // Flatten into contiguous edge and terminal tables.
        let n = bnodes.len();
        let mut nodes = Vec::with_capacity(n);
        let mut edges = Vec::new();
        let mut terms = Vec::new();
        for mut bn in bnodes {
            bn.children.sort_unstable_by_key(|&(k, _)| k);
            bn.terms.sort_unstable_by_key(|&idx| entries[idx as usize].rank);
            let edge_start = edges.len() as u32;
            let edge_len = bn.children.len() as u8;
            let mut child_mask = 0u32;
            for (k, child) in bn.children {
                child_mask |= 1u32 << k;
                edges.push((k, child as u32));
            }
            let term_start = terms.len() as u32;
            let term_len = bn.terms.len().min(u16::MAX as usize) as u16;
            terms.extend_from_slice(&bn.terms[..term_len as usize]);
            nodes.push(PrefixTrieNode {
                edge_start,
                edge_len,
                term_start,
                term_len,
                child_mask,
                longer_count: 0,
                best_longer: [u32::MAX; 3],
            });
        }

        // Bottom-up pass: child indices are strictly greater than parent indices, so reverse order is post-order.
        let merge_best = |dst: &mut [u32; 3], cand: u32, entries: &[LexEntry]| {
            if cand == u32::MAX || dst.contains(&cand) {
                return;
            }
            let crank = entries[cand as usize].rank;
            for slot in 0..3 {
                if dst[slot] == u32::MAX || crank < entries[dst[slot] as usize].rank {
                    for shift in (slot + 1..3).rev() {
                        dst[shift] = dst[shift - 1];
                    }
                    dst[slot] = cand;
                    return;
                }
            }
        };
        for u in (0..n).rev() {
            let es = nodes[u].edge_start as usize;
            let el = nodes[u].edge_len as usize;
            let mut lc = 0u32;
            let mut best = [u32::MAX; 3];
            for &(_, ch_u32) in &edges[es..es + el] {
                let c = ch_u32 as usize;
                let c_terms = nodes[c].term_len as u32;
                lc = lc.saturating_add(c_terms).saturating_add(nodes[c].longer_count);
                let ts = nodes[c].term_start as usize;
                let tl = (nodes[c].term_len as usize).min(3);
                for &ti in &terms[ts..ts + tl] {
                    merge_best(&mut best, ti, entries);
                }
                let c_best = nodes[c].best_longer;
                for &bi in &c_best {
                    merge_best(&mut best, bi, entries);
                }
            }
            nodes[u].longer_count = lc;
            nodes[u].best_longer = best;
        }

        Self {
            nodes,
            edges,
            terms,
            all_letter_keys,
        }
    }

    #[inline]
    fn child(&self, node: u32, key: u8) -> Option<u32> {
        let nd = &self.nodes[node as usize];
        let slice = &self.edges[nd.edge_start as usize..nd.edge_start as usize + nd.edge_len as usize];
        slice.iter().find(|&&(k, _)| k == key).map(|&(_, ch)| ch)
    }

    #[inline]
    fn node_edges(&self, node: u32) -> &[(u8, u32)] {
        let nd = &self.nodes[node as usize];
        &self.edges[nd.edge_start as usize..nd.edge_start as usize + nd.edge_len as usize]
    }

    #[inline]
    fn node_terms(&self, node: u32) -> &[u32] {
        let nd = &self.nodes[node as usize];
        &self.terms[nd.term_start as usize..nd.term_start as usize + nd.term_len as usize]
    }

    fn walk_keys(&self, keys: &[u8]) -> Option<u32> {
        let mut cur = 0u32;
        for &k in keys {
            cur = self.child(cur, k)?;
        }
        Some(cur)
    }

    /// Collects strictly-longer terminals beneath [node] matching [filter], stopping once `out.len() >= cap`.
    fn collect_longer_terms<F>(
        &self,
        node: u32,
        entries: &[LexEntry],
        cap: usize,
        out: &mut Vec<(u32, u8)>,
        filter: &F,
    ) where
        F: Fn(&LexEntry) -> bool,
    {
        for &(first_next_key, ch) in self.node_edges(node) {
            let mut stack = vec![ch];
            while let Some(u) = stack.pop() {
                for &ti in self.node_terms(u) {
                    if filter(&entries[ti as usize]) {
                        out.push((ti, first_next_key));
                        if out.len() >= cap {
                            return;
                        }
                    }
                }
                for &(_, nxt) in self.node_edges(u) {
                    stack.push(nxt);
                }
            }
        }
    }

    /// Protects outgoing next-key bits reachable from [prefix_keys] within OSA edit distance <= 1
    /// (substitution, adjacent transposition, 1 deletion, 1 insertion), honoring [chosen] positions.
    fn protect_one_edit_next_keys(
        &self,
        prefix_keys: &[u8],
        chosen: &[bool],
        mask: &mut u32,
    ) {
        let n = prefix_keys.len();
        let all = self.all_letter_keys;
        // Stack state: (node, pos, edits_used)
        let mut stack: Vec<(u32, usize, u8)> = Vec::with_capacity(64);
        stack.push((0, 0, 0));
        while let Some((u, pos, edits)) = stack.pop() {
            if *mask == all {
                return;
            }
            if pos == n {
                let nd = &self.nodes[u as usize];
                if nd.longer_count > 0 {
                    *mask |= nd.child_mask;
                }
                // Trailing insertion (1 missed letter at end of prefix) -> 1 edit if none used yet
                if edits == 0 {
                    for &(_, ch) in self.node_edges(u) {
                        let cnd = &self.nodes[ch as usize];
                        if cnd.longer_count > 0 {
                            *mask |= cnd.child_mask;
                        }
                    }
                }
                continue;
            }
            let k = prefix_keys[pos];
            let is_chosen = chosen.get(pos).copied().unwrap_or(false);
            // 1. Exact key match (0 edits)
            if let Some(ch) = self.child(u, k) {
                stack.push((ch, pos + 1, edits));
            }
            if edits > 0 {
                continue;
            }
            // 2. Insertion (missed letter in typed prefix -> descend any child without advancing pos)
            for &(_, ch) in self.node_edges(u) {
                stack.push((ch, pos, 1));
            }
            if is_chosen {
                continue;
            }
            // 3. Deletion (extra pressed key -> skip pos)
            stack.push((u, pos + 1, 1));
            // 4. Substitution (different key at pos)
            for &(ek, ch) in self.node_edges(u) {
                if ek != k {
                    stack.push((ch, pos + 1, 1));
                }
            }
            // 5. Adjacent transposition (swap pos and pos + 1)
            if pos + 1 < n && !chosen.get(pos + 1).copied().unwrap_or(false) {
                let k2 = prefix_keys[pos + 1];
                if k2 != k {
                    if let Some(c1) = self.child(u, k2) {
                        if let Some(c2) = self.child(c1, k) {
                            stack.push((c2, pos + 2, 1));
                        }
                    }
                }
            }
        }
    }

    /// Finds variable-length (len - 1 or len + 1) terminals matching [slice] with OSA edit distance == 1
    /// (1 deletion of an extra key or 1 insertion of a missed key), honoring [chosen] positions.
    fn varlen_osa1_matches(
        &self,
        slice: &str,
        chosen: &[bool],
        entries: &[LexEntry],
        geom: &KeyGeometry,
        max_rank: i32,
        limit: usize,
    ) -> Vec<(usize, f32)> {
        let sb = slice.as_bytes();
        let m = sb.len();
        if m < 4 || limit == 0 || !sb.iter().all(|b| b.is_ascii_lowercase()) {
            return Vec::new();
        }
        let keys: Vec<u8> = sb.iter().map(|&b| geom.key_index_of(b) as u8).collect();
        let mut out: Vec<(usize, f32, f32)> = Vec::with_capacity(limit + 1);
        let mut push_hit = |entry_idx: usize, edit_cost: f32| {
            let cand = &entries[entry_idx];
            if cand.rank > max_rank || cand.is_no_suggest || cand.exact_only {
                return;
            }
            if out.iter().any(|&(idx, _, _)| idx == entry_idx) {
                return;
            }
            let sort_score =
                edit_cost + (((cand.rank + 10) as f64).ln() / std::f64::consts::LN_2) as f32 * 0.28;
            if out.len() < limit || sort_score < out.last().unwrap().2 {
                let mut ins = out.len();
                while ins > 0 && sort_score < out[ins - 1].2 {
                    ins -= 1;
                }
                out.insert(ins, (entry_idx, edit_cost, sort_score));
                if out.len() > limit {
                    out.pop();
                }
            }
        };

        // Helper: verify chosen positions match exact char under deletion at `del_pos` or insertion at `ins_pos`.
        let check_chosen_del = |wb: &[u8], del_pos: usize| -> bool {
            for i in 0..m {
                if !chosen.get(i).copied().unwrap_or(false) {
                    continue;
                }
                if i == del_pos {
                    return false;
                }
                let wi = if i < del_pos { i } else { i - 1 };
                if wb.get(wi).copied() != Some(sb[i]) {
                    return false;
                }
            }
            true
        };
        let check_chosen_ins = |wb: &[u8], ins_pos: usize| -> bool {
            for i in 0..m {
                if !chosen.get(i).copied().unwrap_or(false) {
                    continue;
                }
                let wi = if i < ins_pos { i } else { i + 1 };
                if wb.get(wi).copied() != Some(sb[i]) {
                    return false;
                }
            }
            true
        };

        // A. Deletion of 1 extra pressed key -> target length m - 1
        let mut prefix_nodes = Vec::with_capacity(m + 1);
        prefix_nodes.push(Some(0u32));
        for &k in &keys {
            let next = prefix_nodes.last().copied().flatten().and_then(|u| self.child(u, k));
            prefix_nodes.push(next);
        }
        for del_pos in 0..m {
            if chosen.get(del_pos).copied().unwrap_or(false) {
                continue;
            }
            let Some(mut cur) = prefix_nodes[del_pos] else {
                break;
            };
            let mut ok = true;
            for &k in &keys[del_pos + 1..] {
                match self.child(cur, k) {
                    Some(nxt) => cur = nxt,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            let doubled = (del_pos > 0 && keys[del_pos] == keys[del_pos - 1])
                || (del_pos + 1 < m && keys[del_pos] == keys[del_pos + 1]);
            let cost = if doubled { 1.15 } else { 1.65 };
            for &ti in self.node_terms(cur) {
                let cand = &entries[ti as usize];
                if cand.rank > max_rank {
                    break;
                }
                if check_chosen_del(cand.lower.as_bytes(), del_pos) {
                    push_hit(ti as usize, cost);
                }
            }
        }

        // B. Insertion of 1 missed key -> target length m + 1
        for ins_pos in 0..=m {
            let Some(base) = prefix_nodes[ins_pos] else {
                break;
            };
            for &(ek, ch) in self.node_edges(base) {
                let mut cur = ch;
                let mut ok = true;
                for &k in &keys[ins_pos..] {
                    match self.child(cur, k) {
                        Some(nxt) => cur = nxt,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    continue;
                }
                let doubled = (ins_pos > 0 && ek == keys[ins_pos - 1])
                    || (ins_pos < m && ek == keys[ins_pos]);
                let cost = if doubled { 1.10 } else { 1.55 };
                for &ti in self.node_terms(cur) {
                    let cand = &entries[ti as usize];
                    if cand.rank > max_rank {
                        break;
                    }
                    if check_chosen_ins(cand.lower.as_bytes(), ins_pos) {
                        push_hit(ti as usize, cost);
                    }
                }
            }
        }

        out.into_iter().map(|(i, c, _)| (i, c)).collect()
    }
}

struct LayoutKeys {
    geometry: Arc<KeyGeometry>,
    masks: Vec<Vec<u32>>,
    spellings: Vec<Vec<String>>,
    by_spelling: HashMap<String, Vec<usize>>,
    prefix_trie: KeyPrefixTrie,
}

impl LayoutKeys {
    fn spell(&self, word: &str) -> String {
        if self.geometry.has_merged_keys {
            word.bytes()
                .map(|b| (b'a' + self.geometry.key_index_of(b) as u8) as char)
                .collect()
        } else {
            word.to_string()
        }
    }
}

struct CalibratedKeyCenters {
    generation: u64,
    key_x: [f32; 26],
    key_y: [f32; 26],
    x_weight: [f32; 26],
    geometry: Arc<KeyGeometry>,
    space_reach: SpaceReach,
    touches: Arc<TouchChances>,
    touches_while_typing: Arc<TouchChances>,
    keys: RuleKeys,
}

impl CalibratedKeyCenters {
    fn from_profile(
        generation: u64,
        profile: &TouchCalibrationProfile,
        geometry: Arc<KeyGeometry>,
        rule: &MeantWordRule,
    ) -> Self {
        let mut kx = [0.0f32; 26];
        let mut ky = [0.0f32; 26];
        let mut xw = [0.0f32; 26];
        for i in 0..26 {
            let aim = profile.aim_of(i);
            kx[i] = (geometry.key_x[i] as f64 + aim.shift_x * geometry.row_width as f64) as f32;
            ky[i] = (geometry.key_y[i] as f64 + aim.shift_y * ROW_ASPECT as f64) as f32;
            let spread = aim.spread_x * (geometry.row_width as f64 / geometry.key_width as f64);
            let ratio = TYPICAL_PRESS_STD_X / (spread as f32).clamp(0.22, 0.48);
            xw[i] = (0.75 + 0.25 * ratio * ratio).clamp(0.75, 1.35);
        }
        let keys = RuleKeys::of(&geometry);
        let touches = Arc::new(TouchChances::new(
            Arc::clone(&geometry),
            kx,
            ky,
            rule.spread,
            rule.stray_presses,
        ));
        let touches_while_typing = Arc::new(TouchChances::new(
            Arc::clone(&geometry),
            kx,
            ky,
            rule.spread,
            rule.while_typing(keys).stray_presses,
        ));
        Self {
            generation,
            key_x: kx,
            key_y: ky,
            x_weight: xw,
            geometry,
            space_reach: profile.space_reach,
            touches,
            touches_while_typing,
            keys,
        }
    }
}

struct ScoreCtx<'a> {
    prev_id: i32,
    prev_norm: Option<&'a str>,
    seen_words: &'a HashSet<String>,
    personal: &'a PersonalTypingModel,
    overlay: &'a UserOverlay,
    cal: &'a CalibratedKeyCenters,
}

struct ReadingAfterCache {
    previous: String,
    own_gen: u64,
    cal_gen: u64,
    reading: LiveReading,
}

struct MutableTapState {
    user_overlay: Arc<UserOverlay>,
    overlay_gen: u64,
    personal_model: Arc<PersonalTypingModel>,
    model_gen: u64,
    personal_form_index: Arc<PersonalFormIndex>,
    current_touch_profile: TouchCalibrationProfile,
    current_layout_geometry: Arc<KeyGeometry>,
    calibrated_centers: Arc<CalibratedKeyCenters>,
    cal_gen: u64,
    own_beginnings: Arc<OwnBeginnings>,
    own_beginnings_gen: u64,
    own_words_cache: Option<(u64, u64, Arc<OwnWords>)>,
    layout_keys_cache: Option<Arc<LayoutKeys>>,
    reading_after: Option<ReadingAfterCache>,
}

struct MissedSpaceEvidence {
    is_low: bool,
    reach_cost: f32,
}

impl MissedSpaceEvidence {
    #[inline]
    fn cost(&self) -> f32 {
        self.reach_cost - if self.is_low { LOW_PRESS_BONUS } else { 0.0 }
    }
}

pub fn curated_auto_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        let skip = skip_stripped_set();
        for spec in &default_contractions().list {
            if skip.contains(&spec.letters) {
                m.insert(spec.letters.clone(), spec.display.clone());
            }
        }
        let classic: [(&str, &str); 47] = [
            ("teh", "the"),
            ("hte", "the"),
            ("taht", "that"),
            ("thsi", "this"),
            ("tihs", "this"),
            ("adn", "and"),
            ("jsut", "just"),
            ("waht", "what"),
            ("wiht", "with"),
            ("thier", "their"),
            ("woudl", "would"),
            ("coudl", "could"),
            ("shoudl", "should"),
            ("beleive", "believe"),
            ("untill", "until"),
            ("wierd", "weird"),
            ("becuase", "because"),
            ("tommorow", "tomorrow"),
            ("tommorrow", "tomorrow"),
            ("recieve", "receive"),
            ("recieved", "received"),
            ("recieving", "receiving"),
            ("speling", "spelling"),
            ("writting", "writing"),
            ("canot", "cannot"),
            ("definately", "definitely"),
            ("goverment", "government"),
            ("mispelled", "misspelled"),
            ("somthing", "something"),
            ("pleae", "please"),
            ("yuor", "your"),
            ("hteir", "their"),
            ("seperate", "separate"),
            ("occured", "occurred"),
            ("accomodate", "accommodate"),
            ("alot", "a lot"),
            ("tht", "that"),
            ("nad", "and"),
            ("yuo", "you"),
            ("abotu", "about"),
            ("ahve", "have"),
            ("hvae", "have"),
            ("cna", "can"),
            ("wnat", "want"),
            ("knwo", "know"),
            ("lkie", "like"),
            ("tme", "time"),
        ];
        for (k, v) in classic {
            m.insert(k.to_string(), v.to_string());
        }
        m
    })
}

fn context_stopwords() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        [
            "to", "of", "in", "on", "at", "by", "as", "is", "it", "be", "or", "an", "so", "my",
            "we", "he", "do", "no", "if", "up", "the", "and", "for", "that", "with", "this",
            "from", "have", "but", "not", "you", "all", "can", "had", "her", "was", "one", "our",
            "out", "are", "his", "they", "were", "been", "has", "into", "over", "than", "then",
            "them", "when", "what", "will", "would", "there", "their", "about", "which", "could",
            "other", "after", "first", "never", "before", "just", "more", "some", "very", "also",
            "only", "even", "she", "end",
        ]
        .into_iter()
        .collect()
    })
}

pub fn letter_bitmask(s: &str) -> u32 {
    let mut m = 0u32;
    for b in s.bytes() {
        if b.is_ascii_lowercase() {
            m |= 1u32 << (b - b'a');
        }
    }
    m
}

fn same_key_counts(a: &[u8], b: &[u8], geom: &KeyGeometry) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut counts = [0i32; 26];
    for i in 0..a.len() {
        counts[geom.key_index_of(a[i])] += 1;
        counts[geom.key_index_of(b[i])] -= 1;
    }
    counts.iter().all(|&c| c == 0)
}

#[inline]
fn same_press(a: u8, b: u8, keys: Option<&KeyGeometry>) -> bool {
    a == b || keys.map_or(false, |g| g.same_key(a, b))
}

pub fn osa_distance_max2_with_keys(a: &str, b: &str, keys: Option<&KeyGeometry>) -> u8 {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let m = ab.len();
    let n = bb.len();
    if m == 0 {
        return n.min(3) as u8;
    }
    if n == 0 {
        return m.min(3) as u8;
    }
    if m.abs_diff(n) > 2 {
        return 3;
    }
    if ab == bb {
        return 0;
    }
    let mut r0 = [0u8; MAX_SPATIAL_LEN + 6];
    let mut r1 = [0u8; MAX_SPATIAL_LEN + 6];
    let mut r2 = [0u8; MAX_SPATIAL_LEN + 6];
    // For strings longer than MAX_SPATIAL_LEN (e.g. direct tests), use dynamic vecs.
    let mut v0;
    let mut v1;
    let mut v2;
    let (mut p2, mut p1, mut cur): (&mut [u8], &mut [u8], &mut [u8]) =
        if n + 4 <= r0.len() {
            (&mut r0, &mut r1, &mut r2)
        } else {
            v0 = vec![0u8; n + 4];
            v1 = vec![0u8; n + 4];
            v2 = vec![0u8; n + 4];
            (&mut v0, &mut v1, &mut v2)
        };

    let init_end = n.min(2);
    for j in 0..=init_end {
        p1[j] = j as u8;
    }
    if n >= 3 {
        p1[3] = 3;
    }
    for i in 1..=m {
        let j_start = if i > 2 { i - 2 } else { 1 };
        let j_end = n.min(i + 2);
        cur[j_start - 1] = if j_start == 1 { i.min(3) as u8 } else { 3 };
        if i + 2 <= n {
            p1[i + 2] = 3;
        }
        let mut row_min = 3u8;
        let ai = ab[i - 1];
        for j in j_start..=j_end {
            let bj = bb[j - 1];
            let mut v = p1[j - 1] + if same_press(ai, bj, keys) { 0 } else { 1 };
            let del = p1[j] + 1;
            if del < v {
                v = del;
            }
            let ins = cur[j - 1] + 1;
            if ins < v {
                v = ins;
            }
            if i >= 2
                && j >= 2
                && same_press(ai, bb[j - 2], keys)
                && same_press(ab[i - 2], bj, keys)
            {
                let trans = p2[j - 2] + 1;
                if trans < v {
                    v = trans;
                }
            }
            if v > 3 {
                v = 3;
            }
            cur[j] = v;
            if v < row_min {
                row_min = v;
            }
        }
        if row_min > 2 {
            return 3;
        }
        std::mem::swap(&mut p2, &mut p1);
        std::mem::swap(&mut p1, &mut cur);
    }
    p1[n]
}

fn chip_display_label(sh: &PersonalShorthandRule) -> String {
    if !sh.label.trim().is_empty() {
        return sh.label.clone();
    }
    if sh.is_private {
        return mask_private_expansion(&sh.expansion);
    }
    let count = sh.expansion.chars().count();
    if count <= 28 {
        sh.expansion.clone()
    } else {
        let mut s: String = sh.expansion.chars().take(25).collect();
        s.push('\u{2026}');
        s
    }
}

fn mask_private_expansion(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(at_idx) = trimmed.find('@') {
        let local = &trimmed[..at_idx];
        let domain = &trimmed[at_idx + 1..];
        if local.chars().count() > 1 && !domain.is_empty() {
            let head: String = local.chars().take(2).collect();
            return format!("{head}\u{2026}@{domain}");
        }
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 4 {
        "\u{2022}\u{2022}\u{2022}\u{2022}".to_string()
    } else {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[chars.len() - 2..].iter().collect();
        format!("{head}\u{2026}{tail}")
    }
}

#[inline]
pub fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '\'' || ch == '\u{2019}'
}

fn is_latin_letter(ch: char) -> bool {
    if !ch.is_alphabetic() {
        return false;
    }
    let c = ch as u32;
    matches!(
        c,
        0x0041..=0x007A
            | 0x00AA
            | 0x00BA
            | 0x00C0..=0x00D6
            | 0x00D8..=0x00F6
            | 0x00F8..=0x02AF
            | 0x1D00..=0x1DBF
            | 0x1E00..=0x1EFF
            | 0x2C60..=0x2C7F
            | 0xA720..=0xA7FF
            | 0xAB30..=0xAB6F
            | 0xFB00..=0xFB06
            | 0xFF21..=0xFF3A
            | 0xFF41..=0xFF5A
    )
}

#[inline]
pub fn joins_run_to_token(ch: char) -> bool {
    ch.is_numeric() || ch == '_' || is_latin_letter(ch)
}

#[inline]
pub fn continues_word(ch: char) -> bool {
    is_word_char(ch) || joins_run_to_token(ch)
}

pub fn word_run_start_chars(chars: &[char]) -> usize {
    let mut start = chars.len();
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    start
}

pub fn extract_active_word(
    text_before_cursor: &str,
    text_after_cursor: &str,
    form_index: &PersonalFormIndex,
) -> Option<ActiveWordSlice> {
    let before_chars: Vec<char> = text_before_cursor.chars().collect();
    let after_chars: Vec<char> = text_after_cursor.chars().collect();
    if !form_index.is_empty()
        && !before_chars.is_empty()
        && !after_chars.first().copied().map_or(false, is_word_char)
    {
        let mut punct_forms: Vec<&str> = form_index
            .punctuated_protected_forms()
            .iter()
            .map(String::as_str)
            .collect();
        punct_forms.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
        for form in punct_forms {
            let f_len = form.chars().count();
            if f_len > before_chars.len() {
                continue;
            }
            let start_idx = before_chars.len() - f_len;
            let slice_text: String = before_chars[start_idx..].iter().collect();
            if style_norm(&slice_text) != style_norm(form) {
                continue;
            }
            if start_idx > 0 {
                let prev_ch = before_chars[start_idx - 1];
                if prev_ch.is_alphanumeric() || prev_ch == '_' {
                    continue;
                }
                if !form.starts_with('/') && prev_ch == '/' {
                    continue;
                }
                if form.ends_with('\'') && (prev_ch == '\'' || prev_ch == '\u{2018}') {
                    continue;
                }
            }
            let u16_len = slice_text.encode_utf16().count();
            return Some(ActiveWordSlice {
                word: slice_text,
                chars_before_cursor: u16_len,
                chars_after_cursor: 0,
            });
        }
    }

    let start = word_run_start_chars(&before_chars);
    let before_len = before_chars.len() - start;
    if before_len == 0 {
        return None;
    }
    let mut after_len = 0usize;
    while after_len < after_chars.len() && is_word_char(after_chars[after_len]) {
        after_len += 1;
    }
    if before_len + after_len > MAX_ACTIVE_WORD_CHARS {
        return None;
    }
    if start > 0 && joins_run_to_token(before_chars[start - 1]) {
        return None;
    }
    if after_len < after_chars.len() && joins_run_to_token(after_chars[after_len]) {
        return None;
    }
    let mut word = String::with_capacity(before_len + after_len);
    for &c in &before_chars[start..] {
        word.push(c);
    }
    for &c in &after_chars[..after_len] {
        word.push(c);
    }
    if !word.chars().any(char::is_alphabetic) {
        return None;
    }
    let before_u16: usize = before_chars[start..].iter().map(|c| c.len_utf16()).sum();
    let after_u16: usize = after_chars[..after_len].iter().map(|c| c.len_utf16()).sum();
    Some(ActiveWordSlice {
        word,
        chars_before_cursor: before_u16,
        chars_after_cursor: after_u16,
    })
}

pub fn extract_context_words(text_before_active_word: &str) -> Vec<String> {
    if text_before_active_word.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text_before_active_word.chars().collect();
    let len = chars.len();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let stops = context_stopwords();
    let mut i = 0usize;
    while i < len {
        while i < len && !is_word_char(chars[i]) {
            i += 1;
        }
        let start = i;
        while i < len && is_word_char(chars[i]) {
            i += 1;
        }
        if i - start >= 2 {
            let word: String = chars[start..i]
                .iter()
                .map(|&c| if c == '\u{2019}' { '\'' } else { c.to_ascii_lowercase() })
                .collect();
            if word.len() >= 2 && !stops.contains(word.as_str()) && seen.insert(word.clone()) {
                out.push(word);
            }
        }
    }
    out
}

// =========================================================================
// TapWordSuggester
// =========================================================================

pub struct TapWordSuggester {
    entries: Vec<LexEntry>,
    entry_by_lower: HashMap<String, usize>,
    listed_words: Arc<ListedWords>,
    by_length: Vec<Vec<usize>>,
    by_first_letter: Vec<Vec<usize>>,
    by_first_two_letters: Vec<Vec<usize>>,
    masks: Vec<Vec<u32>>,
    lexicon_filter: LexiconFilter,
    general: Arc<GeneralWords>,
    rule: MeantWordRule,
    meant_word: MeantWord,
    beginning_odds: BeginningOdds,
    one_letter_words: OneLetterWords,
    state: Mutex<MutableTapState>,
}

impl TapWordSuggester {
    pub fn from_assets(
        en30k_text: &str,
        bigrams_text: &str,
        lexicon_filter: LexiconFilter,
        rule: MeantWordRule,
        common_names_text: &str,
        web_list_text: &str,
        one_letter_words_text: &str,
    ) -> Result<Self, String> {
        let raw_words = parse_word_list(en30k_text);
        let bigrams = SwipeBigramTable::parse(bigrams_text);
        let common_names = if common_names_text.is_empty() {
            Vec::new()
        } else {
            parse_common_names(common_names_text)
        };
        let web_list = parse_word_list(web_list_text);
        let one_letter = OneLetterWords::parse(one_letter_words_text)?;
        let listed = Arc::new(ListedWords::new(raw_words, bigrams));
        Ok(Self::from_parsed(
            listed,
            lexicon_filter,
            rule,
            &web_list,
            one_letter,
            &common_names,
        ))
    }

    pub fn from_parsed(
        listed_words: Arc<ListedWords>,
        lexicon_filter: LexiconFilter,
        rule: MeantWordRule,
        web_list: &[String],
        one_letter_words: OneLetterWords,
        common_names: &[String],
    ) -> Self {
        Self::from_parsed_with_geometry(
            listed_words,
            lexicon_filter,
            rule,
            web_list,
            one_letter_words,
            common_names,
            None,
        )
    }

    pub fn from_parsed_with_geometry(
        listed_words: Arc<ListedWords>,
        lexicon_filter: LexiconFilter,
        rule: MeantWordRule,
        web_list: &[String],
        one_letter_words: OneLetterWords,
        common_names: &[String],
        initial_geometry: Option<Arc<KeyGeometry>>,
    ) -> Self {
        let mut entries: Vec<LexEntry> = Vec::with_capacity(120_000);
        let mut entry_by_lower: HashMap<String, usize> = HashMap::with_capacity(120_000);
        let mut len_buckets: Vec<Vec<usize>> = (0..=MAX_SPATIAL_LEN).map(|_| Vec::new()).collect();
        let mut first_letter_buckets: Vec<Vec<usize>> =
            (0..26).map(|_| Vec::with_capacity(1500)).collect();
        let mut first_two_buckets: Vec<Vec<usize>> = (0..26 * 26).map(|_| Vec::new()).collect();
        let mut listed_idx: Vec<usize> = Vec::with_capacity(listed_words.list.len());
        let mut unranked_idx: Vec<usize> = Vec::with_capacity(70_000);

        let mut register_entry = |entry: LexEntry, extra_key: Option<String>| {
            if entry_by_lower.contains_key(&entry.lower) {
                return;
            }
            let idx = entries.len();
            let lower = entry.lower.clone();
            let rank = entry.rank;
            let is_no_suggest = entry.is_no_suggest;
            let exact_only = entry.exact_only;
            entries.push(entry);
            entry_by_lower.insert(lower.clone(), idx);
            if let Some(ek) = extra_key {
                entry_by_lower.entry(ek).or_insert(idx);
            }
            if rank < EXTENDED_HUNSPELL_RANK {
                listed_idx.push(idx);
            } else {
                unranked_idx.push(idx);
            }
            if is_no_suggest {
                return;
            }
            let bytes = lower.as_bytes();
            let len = bytes.len();
            if len == 0 {
                return;
            }
            let mut ascii_letters = true;
            let mut ascii_or_apos = true;
            for &b in bytes {
                if !b.is_ascii_lowercase() {
                    ascii_letters = false;
                    if b != b'\'' {
                        ascii_or_apos = false;
                        break;
                    }
                }
            }
            let first = bytes[0];
            if ascii_or_apos && first.is_ascii_lowercase() {
                let f_idx = (first - b'a') as usize;
                first_letter_buckets[f_idx].push(idx);
                if len >= 2 && bytes[1].is_ascii_lowercase() {
                    first_two_buckets[f_idx * 26 + (bytes[1] - b'a') as usize].push(idx);
                }
            }
            if !exact_only && ascii_letters && len <= MAX_SPATIAL_LEN {
                len_buckets[len].push(idx);
            }
        };

        for letter in ["a", "i"] {
            let rank = letter_word_rank(letter).unwrap();
            let display = if letter == "i" { "I" } else { letter }.to_string();
            register_entry(
                LexEntry {
                    lower: letter.to_string(),
                    display,
                    rank,
                    word_id: listed_words.id_of(letter),
                    is_proper_noun: false,
                    is_no_suggest: false,
                    is_person_name: false,
                    is_also_common_name: false,
                    exact_only: false,
                    ambiguous: false,
                },
                None,
            );
        }
        for spec in &default_contractions().list {
            register_entry(
                LexEntry {
                    lower: spec.lower.clone(),
                    display: spec.display.clone(),
                    rank: spec.rank,
                    word_id: listed_words.id_of(&spec.lower),
                    is_proper_noun: false,
                    is_no_suggest: false,
                    is_person_name: false,
                    is_also_common_name: false,
                    exact_only: false,
                    ambiguous: false,
                },
                None,
            );
        }

        for_each_indexed_word(
            &lexicon_filter,
            &listed_words,
            common_names,
            MAX_SPATIAL_LEN,
            true,
            |word| {
                let person = word.person;
                let disp_low = if person && word.display.contains('\'') {
                    Some(word.display.to_ascii_lowercase())
                } else {
                    None
                };
                let entry = LexEntry {
                    lower: word.lower,
                    display: word.display,
                    rank: word.rank,
                    word_id: word.word_id,
                    is_proper_noun: word.tier == LexiconWordTier::ProperNoun,
                    is_no_suggest: word.tier == LexiconWordTier::NoSuggest,
                    is_person_name: person,
                    is_also_common_name: word.also_name,
                    exact_only: word.exact_only,
                    ambiguous: word.ambiguous,
                };
                register_entry(entry, disp_low);
            },
        );

        for bucket in &mut len_buckets {
            bucket.sort_by_key(|&i| entries[i].rank);
        }
        for bucket in &mut first_letter_buckets {
            bucket.sort_by_key(|&i| entries[i].rank);
        }
        for bucket in &mut first_two_buckets {
            bucket.sort_by_key(|&i| entries[i].rank);
        }

        let masks: Vec<Vec<u32>> = len_buckets
            .iter()
            .map(|b| b.iter().map(|&i| letter_bitmask(&entries[i].lower)).collect())
            .collect();

        let may_be_written = |e: &LexEntry| !e.is_no_suggest && !e.exact_only;
        let ranked: Vec<GeneralWordInput> = listed_idx
            .iter()
            .map(|&i| {
                let e = &entries[i];
                GeneralWordInput {
                    text: e.lower.clone(),
                    rank: e.rank - 1,
                    list_id: e.word_id,
                    may_be_written: may_be_written(e),
                }
            })
            .collect();

        let web_typos = web_typo_tokens();
        let web: HashSet<String> = web_list
            .iter()
            .filter(|w| {
                w.len() >= crate::lexicon::WEB_LIST_LETTERS
                    && !entry_by_lower.contains_key(w.as_str())
                    && !lexicon_filter.is_no_suggest(w)
                    && !web_typos.contains(w.as_str())
            })
            .cloned()
            .collect();

        let mut known_offered = Vec::new();
        let mut known_typed = Vec::new();
        for &i in &unranked_idx {
            let e = &entries[i];
            if e.ambiguous {
                continue;
            }
            if may_be_written(e) {
                known_offered.push(e.lower.clone());
            } else {
                known_typed.push(e.lower.clone());
            }
        }

        let general = Arc::new(GeneralWords::new(ranked, known_offered, known_typed, web));
        let meant_word = MeantWord::new(Arc::clone(&general), Arc::clone(&listed_words), rule.clone());
        let beginning_odds = BeginningOdds::new(Arc::clone(&general), Arc::clone(&listed_words), rule.odds);

        let default_geom = initial_geometry.unwrap_or_else(|| Arc::new(KeyGeometry::qwerty_classic()));
        let default_profile = TouchCalibrationProfile::default();
        let default_cal = Arc::new(CalibratedKeyCenters::from_profile(
            1,
            &default_profile,
            Arc::clone(&default_geom),
            &rule,
        ));
        let default_personal = Arc::new(PersonalTypingModel::empty());
        let default_own_beg = beginning_odds.own_words(Arc::clone(&default_personal), &[], &[]);

        Self {
            entries,
            entry_by_lower,
            listed_words,
            by_length: len_buckets,
            by_first_letter: first_letter_buckets,
            by_first_two_letters: first_two_buckets,
            masks,
            lexicon_filter,
            general,
            rule,
            meant_word,
            beginning_odds,
            one_letter_words,
            state: Mutex::new(MutableTapState {
                user_overlay: Arc::new(UserOverlay::default()),
                overlay_gen: 1,
                personal_model: default_personal,
                model_gen: 1,
                personal_form_index: Arc::new(PersonalFormIndex::default()),
                current_touch_profile: default_profile,
                current_layout_geometry: default_geom,
                calibrated_centers: default_cal,
                cal_gen: 1,
                own_beginnings: default_own_beg,
                own_beginnings_gen: 1,
                own_words_cache: None,
                layout_keys_cache: None,
                reading_after: None,
            }),
        }
    }

    pub fn rule_version(&self) -> &str {
        &self.rule.version
    }

    pub fn update_personal_form_index(&self, index: Arc<PersonalFormIndex>) {
        self.state.lock().unwrap().personal_form_index = index;
    }

    pub fn current_personal_form_index(&self) -> Arc<PersonalFormIndex> {
        Arc::clone(&self.state.lock().unwrap().personal_form_index)
    }

    pub fn update_touch_calibration(&self, profile: TouchCalibrationProfile) {
        let mut st = self.state.lock().unwrap();
        st.cal_gen += 1;
        let cal = Arc::new(CalibratedKeyCenters::from_profile(
            st.cal_gen,
            &profile,
            Arc::clone(&st.current_layout_geometry),
            &self.rule,
        ));
        st.current_touch_profile = profile;
        st.calibrated_centers = cal;
    }

    pub fn update_layout_geometry(
        &self,
        geometry: Arc<KeyGeometry>,
        touch_profile: Option<TouchCalibrationProfile>,
    ) {
        let mut st = self.state.lock().unwrap();
        let geom_changed = !geometries_equal(&st.current_layout_geometry, &geometry);
        let next_profile = match touch_profile {
            Some(p) => p,
            None if geom_changed => TouchCalibrationProfile::default(),
            None => st.current_touch_profile.clone(),
        };
        st.cal_gen += 1;
        let cal = Arc::new(CalibratedKeyCenters::from_profile(
            st.cal_gen,
            &next_profile,
            Arc::clone(&geometry),
            &self.rule,
        ));
        st.current_layout_geometry = geometry;
        st.current_touch_profile = next_profile;
        st.calibrated_centers = cal;
        if geom_changed {
            st.layout_keys_cache = None;
        }
    }

    pub fn active_touch_calibration(&self) -> TouchCalibrationProfile {
        self.state.lock().unwrap().current_touch_profile.clone()
    }

    pub fn calibrated_key_center(&self, ch: u8) -> SwipePoint {
        let st = self.state.lock().unwrap();
        let idx = (ch - b'a') as usize;
        SwipePoint {
            x: st.calibrated_centers.key_x[idx],
            y: st.calibrated_centers.key_y[idx],
        }
    }

    pub fn update_personal_model(&self, model: Arc<PersonalTypingModel>) {
        let mut st = self.state.lock().unwrap();
        if Arc::ptr_eq(&st.personal_model, &model) {
            return;
        }
        st.personal_model = model;
        st.model_gen += 1;
        self.rebuild_own_beginnings(&mut st);
    }

    pub fn update_user_lists(
        &self,
        custom_words: &[String],
        ignored_words: &[String],
        contact_names: &[String],
    ) {
        let overlay = Arc::new(UserOverlay::new(custom_words, ignored_words, contact_names));
        let mut st = self.state.lock().unwrap();
        st.user_overlay = overlay;
        st.overlay_gen += 1;
        self.rebuild_own_beginnings(&mut st);
    }

    fn rebuild_own_beginnings(&self, st: &mut MutableTapState) {
        let overlay = &st.user_overlay;
        let model = &st.personal_model;
        let mut saved: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for (k, _) in &overlay.custom_order {
            if !self.entry_by_lower.contains_key(k) && seen.insert(k.clone()) {
                saved.push(k.clone());
            }
        }
        for k in overlay.contact_letters_to_display.keys() {
            if !self.entry_by_lower.contains_key(k) && seen.insert(k.clone()) {
                saved.push(k.clone());
            }
        }
        saved.sort_unstable();
        let written: Vec<String> = model
            .words
            .iter()
            .filter(|w| self.is_still_known(w, overlay, model))
            .cloned()
            .collect();
        st.own_beginnings = self
            .beginning_odds
            .own_words(Arc::clone(model), &written, &saved);
        st.own_beginnings_gen += 1;
    }

    fn layout_keys_for(&self, geom: &Arc<KeyGeometry>) -> Arc<LayoutKeys> {
        let mut st = self.state.lock().unwrap();
        if let Some(ref cached) = st.layout_keys_cache {
            if geometries_equal(&cached.geometry, geom) {
                return Arc::clone(cached);
            }
        }
        let built = if geom.has_merged_keys {
            let masks: Vec<Vec<u32>> = self
                .masks
                .iter()
                .map(|b| b.iter().map(|&m| geom.key_mask(m)).collect())
                .collect();
            let spellings: Vec<Vec<String>> = self
                .by_length
                .iter()
                .map(|b| {
                    b.iter()
                        .map(|&idx| {
                            self.entries[idx]
                                .lower
                                .bytes()
                                .map(|c| (b'a' + geom.key_index_of(c) as u8) as char)
                                .collect()
                        })
                        .collect()
                })
                .collect();
            let mut by_spelling = HashMap::<String, Vec<usize>>::new();
            for (words, keys) in self.by_length.iter().zip(&spellings) {
                for (&idx, key) in words.iter().zip(keys) {
                    by_spelling.entry(key.clone()).or_default().push(idx);
                }
            }
            let prefix_trie = KeyPrefixTrie::build(&self.entries, geom);
            Arc::new(LayoutKeys {
                geometry: Arc::clone(geom),
                by_spelling,
                masks,
                spellings,
                prefix_trie,
            })
        } else {
            let spellings: Vec<Vec<String>> = self
                .by_length
                .iter()
                .map(|b| b.iter().map(|&idx| self.entries[idx].lower.clone()).collect())
                .collect();
            let prefix_trie = KeyPrefixTrie::build(&self.entries, geom);
            Arc::new(LayoutKeys {
                geometry: Arc::clone(geom),
                masks: self.masks.clone(),
                by_spelling: HashMap::new(),
                spellings,
                prefix_trie,
            })
        };
        st.layout_keys_cache = Some(Arc::clone(&built));
        built
    }

    fn own_words_cached(
        &self,
        overlay: &UserOverlay,
        overlay_gen: u64,
        model: &PersonalTypingModel,
        model_gen: u64,
    ) -> Arc<OwnWords> {
        {
            let st = self.state.lock().unwrap();
            if let Some((og, mg, ref w)) = st.own_words_cache {
                if og == overlay_gen && mg == model_gen {
                    return Arc::clone(w);
                }
            }
        }
        let mut words = Vec::new();
        let mut seen = HashSet::new();
        for (k, _) in &overlay.custom_order {
            if seen.insert(k.clone())
                && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
                && !self.general.offers(k)
                && self.may_be_offered(k, overlay)
                && self.is_still_known(k, overlay, model)
            {
                words.push(k.clone());
            }
        }
        for w in &model.words {
            if model.uses(w) >= 2
                && seen.insert(w.clone())
                && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
                && !self.general.offers(w)
                && self.may_be_offered(w, overlay)
                && self.is_still_known(w, overlay, model)
            {
                words.push(w.clone());
            }
        }
        let built = Arc::new(OwnWords::new(words));
        let mut st = self.state.lock().unwrap();
        st.own_words_cache = Some((overlay_gen, model_gen, Arc::clone(&built)));
        built
    }

    #[inline]
    fn entry_of(&self, lower: &str) -> Option<&LexEntry> {
        self.entry_by_lower.get(lower).map(|&i| &self.entries[i])
    }

    #[inline]
    fn word_identity<'a>(&'a self, key: &'a str) -> &'a str {
        self.entry_of(key).map_or(key, |e| e.lower.as_str())
    }

    #[inline]
    fn is_still_known(
        &self,
        word: &str,
        overlay: &UserOverlay,
        model: &PersonalTypingModel,
    ) -> bool {
        model.learned_words.contains(word) || self.is_verified_word_with_overlay(word, overlay)
    }

    #[inline]
    fn may_be_offered(&self, word: &str, overlay: &UserOverlay) -> bool {
        overlay.custom_lower_to_display.contains_key(word)
            || (!overlay.ignored_lower.contains(word) && !self.lexicon_filter.is_no_suggest(word))
    }

    fn is_person_name(&self, key: &str, overlay: &UserOverlay) -> bool {
        if overlay.custom_lower_to_display.contains_key(key)
            || overlay
                .custom_lower_to_display
                .contains_key(self.word_identity(key))
        {
            return false;
        }
        match self.entry_of(key) {
            None => {
                overlay.contact_lower_to_display.contains_key(key)
                    || overlay.contact_letters_to_display.contains_key(key)
            }
            Some(e) => e.is_person_name,
        }
    }

    fn user_form<'a>(
        &'a self,
        key: &'a str,
        overlay: &'a UserOverlay,
        learned: &'a PersonalTypingModel,
        accepted: Option<&'a str>,
    ) -> Option<&'a str> {
        overlay.form_of(
            key,
            self.word_identity(key),
            learned,
            |k| self.entry_of(k).map_or(false, |e| !e.is_person_name),
            accepted,
        )
    }

    fn is_extended_hunspell_word(&self, lower: &str) -> bool {
        if self.lexicon_filter.is_unfiltered() {
            return false;
        }
        if lower.len() <= MAX_SPATIAL_LEN {
            return self.lexicon_filter.is_no_suggest(lower);
        }
        if !lower.bytes().all(|b| b.is_ascii_lowercase()) {
            return false;
        }
        self.lexicon_filter.classify(lower) != LexiconWordTier::Rejected
    }

    pub fn is_verified_word_with_overlay(&self, raw_word: &str, overlay: &UserOverlay) -> bool {
        if raw_word.is_empty() {
            return false;
        }
        let lower = letters_of(raw_word);
        if let Some(e) = self.entry_of(&lower) {
            if !e.ambiguous || (e.is_proper_noun && e.display == raw_word) {
                return true;
            }
        }
        overlay.custom_lower_to_display.contains_key(&lower)
            || overlay.contact_lower_to_display.contains_key(&lower)
            || overlay.contact_letters_to_display.contains_key(&lower)
            || overlay.ignored_lower.contains(&lower)
            || self.is_extended_hunspell_word(&lower)
    }

    pub fn is_verified_word(&self, raw_word: &str) -> bool {
        let overlay = Arc::clone(&self.state.lock().unwrap().user_overlay);
        self.is_verified_word_with_overlay(raw_word, &overlay)
    }

    pub fn is_known_word(&self, raw_word: &str) -> bool {
        let (overlay, model) = {
            let st = self.state.lock().unwrap();
            (Arc::clone(&st.user_overlay), Arc::clone(&st.personal_model))
        };
        self.is_verified_word_with_overlay(raw_word, &overlay)
            || model.learned_words.contains(&raw_word.to_ascii_lowercase())
    }

    pub fn is_common_word(&self, lower: &str) -> bool {
        self.listed_words.id_of(lower) >= 0
    }

    pub fn dictionary_form_of(&self, lower: &str) -> Option<&str> {
        self.entry_of(lower).map(|e| e.display.as_str())
    }

    pub fn general_known_words(&self) -> &[String] {
        &self.general.known
    }

    pub fn goes_on_from_word(&self, word: &str, question: &WordQuestion) -> bool {
        let touched = letters_of(&question.touched());
        let raw_letters = letters_of(word);
        let letters: String = if touched.chars().all(char::is_alphabetic) {
            raw_letters.chars().filter(|c| c.is_alphabetic()).collect()
        } else {
            raw_letters
        };
        if letters.chars().count() < touched.chars().count() {
            return false;
        }
        if letters.starts_with(&letters_of(&question.word)) {
            return true;
        }
        let geom = Arc::clone(&self.state.lock().unwrap().current_layout_geometry);
        let as_touched = question.as_touched();
        TypedLetters::of(&touched, &as_touched.presses, geom, question.letters_follow)
            .reads(&letters, &touched, 0)
    }

    pub fn odds_estimates(&self, word: &str, text_before: &str) -> [f32; 7] {
        let (overlay, model) = {
            let st = self.state.lock().unwrap();
            (Arc::clone(&st.user_overlay), Arc::clone(&st.personal_model))
        };
        let lower = letters_of(word);
        let prev = context_of(text_before);
        self.meant_word
            .estimates(&lower, &prev, &model, &|w| {
                self.is_verified_word_with_overlay(w, &overlay)
            })
    }

    pub fn suggest_cross_space_merge(
        &self,
        previous_word: Option<&str>,
        current_word: Option<&str>,
    ) -> Option<String> {
        let prev = previous_word?;
        let curr = current_word?;
        if prev.len() < 2 || curr.len() < 2 || prev.len() + curr.len() > MAX_SPATIAL_LEN {
            return None;
        }
        let left_low = prev.to_ascii_lowercase();
        let right_low = curr.to_ascii_lowercase();
        if !left_low.bytes().all(|b| b.is_ascii_lowercase())
            || !right_low.bytes().all(|b| b.is_ascii_lowercase())
        {
            return None;
        }
        let joined = format!("{left_low}{right_low}");
        let merged = self.entry_of(&joined)?;
        if merged.is_no_suggest || merged.exact_only || merged.rank > 12_000 {
            return None;
        }
        let left_common = self.entry_of(&left_low).map_or(false, |e| e.rank <= 6_000);
        let right_common = self.entry_of(&right_low).map_or(false, |e| e.rank <= 6_000);
        if left_common && right_common {
            return None;
        }
        let (overlay, model) = {
            let st = self.state.lock().unwrap();
            (Arc::clone(&st.user_overlay), Arc::clone(&st.personal_model))
        };
        let disp = self
            .user_form(&joined, &overlay, &model, None)
            .unwrap_or(&merged.display);
        Some(style_candidate(prev, disp))
    }

    pub fn predict_next_words(&self, previous_word: Option<&str>, max_results: usize) -> Vec<String> {
        let Some(prev_raw) = previous_word else {
            return Vec::new();
        };
        if prev_raw.trim().is_empty() || max_results == 0 {
            return Vec::new();
        }
        let (overlay, model) = {
            let st = self.state.lock().unwrap();
            (Arc::clone(&st.user_overlay), Arc::clone(&st.personal_model))
        };
        let prev_norm = letters_of(prev_raw);
        let ignored = &overlay.ignored_lower;
        let web_typos = web_typo_tokens();
        let mut out: Vec<String> = Vec::with_capacity(max_results);
        for personal_next in model.top_next_words(Some(&prev_norm), max_results) {
            if out.len() >= max_results {
                break;
            }
            if web_typos.contains(&personal_next) {
                continue;
            }
            let next = self
                .meant_word
                .likelier_spelling(&personal_next, &prev_norm, &model);
            let p_entry = self.entry_of(&next);
            if p_entry.is_none()
                && !self.is_verified_word_with_overlay(&next, &overlay)
                && !model.learned_words.contains(&next)
            {
                continue;
            }
            if self.lexicon_filter.is_no_suggest(&next) || ignored.contains(&next) {
                continue;
            }
            let disp = if next == "i" {
                "I".to_string()
            } else {
                self.user_form(&next, &overlay, &model, None)
                    .or_else(|| p_entry.map(|e| e.display.as_str()))
                    .unwrap_or(&next)
                    .to_string()
            };
            if !out.contains(&disp) {
                out.push(disp);
            }
        }
        if out.len() >= max_results {
            return out;
        }
        let prev_id = self.listed_words.id_of(&prev_norm);
        for id in self
            .listed_words
            .pairs
            .top_next_word_ids(prev_id, max_results + 4)
        {
            if out.len() >= max_results {
                break;
            }
            let w = self.listed_words.word_of(id);
            let Some(entry) = self.entry_of(w) else {
                continue;
            };
            if entry.is_no_suggest || entry.is_person_name || ignored.contains(&entry.lower) {
                continue;
            }
            let disp = if w == "i" {
                "I".to_string()
            } else {
                self.user_form(w, &overlay, &model, None)
                    .unwrap_or(&entry.display)
                    .to_string()
            };
            if !out.contains(&disp) {
                out.push(disp);
            }
        }
        out
    }

    fn is_undecided_inner(lower: &str, typed: &TypedLetters) -> bool {
        typed.has_open
            && (2..=MAX_SPATIAL_LEN).contains(&lower.len())
            && lower.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
    }

    pub fn is_undecided_word(
        &self,
        raw_word: &str,
        presses: &[TapPress],
        letters_follow: bool,
        offered: &[String],
    ) -> bool {
        let geom = Arc::clone(&self.state.lock().unwrap().current_layout_geometry);
        Self::is_undecided_word_with_geom(raw_word, presses, &geom, letters_follow, offered)
    }

    fn is_undecided_word_with_geom(
        raw_word: &str,
        presses: &[TapPress],
        geom: &Arc<KeyGeometry>,
        letters_follow: bool,
        offered: &[String],
    ) -> bool {
        if presses.iter().any(|p| p.was_read) {
            return false;
        }
        let typed = TypedLetters::of(raw_word, presses, Arc::clone(geom), letters_follow);
        if !typed.has_open || !typed.has_chosen {
            return typed.has_open;
        }
        let lower = raw_word.to_ascii_lowercase();
        let lower_len = lower.chars().count();
        offered.iter().any(|display| {
            let word: String = display
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_alphabetic())
                .collect();
            word != lower && word.chars().count() == lower_len && typed.reads(&word, &lower, 0)
        })
    }

    pub fn is_initial(&self, question: &WordQuestion) -> bool {
        let mut chars = question.word.chars();
        let Some(letter) = chars.next() else {
            return false;
        };
        if chars.next().is_some() {
            return false;
        }
        let never = letter.is_ascii_lowercase() && self.one_letter_words.never.contains(&(letter as u8));
        (letter.is_uppercase() || !never)
            && !self.is_undecided_word(
                &question.word,
                &question.presses,
                question.letters_follow,
                &[],
            )
    }

    fn front_of<'a>(&self, word: &'a str) -> &'a str {
        if let Some(mark) = word.rfind('\'') {
            if mark > 0
                && !self.entry_by_lower.contains_key(word)
                && self.meant_word.is_ending(&word[mark + 1..])
            {
                return &word[..mark];
            }
        }
        word
    }

    fn is_certain(
        &self,
        typed: &str,
        undecided: bool,
        forms: &PersonalFormIndex,
        overlay: &UserOverlay,
    ) -> bool {
        let lower = letters_of(typed);
        !undecided
            && (has_inner_capital(typed)
                || overlay.custom_lower_to_display.contains_key(&lower)
                || overlay.ignored_lower.contains(&lower)
                || forms.exact_protected_display(typed).is_some())
    }

    fn stays_as_touched(
        &self,
        question: &WordQuestion,
        geom: &Arc<KeyGeometry>,
        overlay: &UserOverlay,
    ) -> bool {
        if question.literal {
            return true;
        }
        let touched = question.touched();
        let lower = letters_of(&touched);
        let typed = TypedLetters::of(&touched, &question.presses, Arc::clone(geom), question.letters_follow);
        let undecided = Self::is_undecided_inner(&lower, &typed);
        typed.literal(&touched) || self.is_certain(&touched, undecided, &question.forms, overlay)
            || (!undecided && self.lexicon_filter.is_no_suggest(&lower))
            || (question.expands_shorthands
                && question
                    .forms
                    .auto_shorthand_for_exact(&touched, &question.profile, false)
                    .is_some())
    }

    /// Exact port of `TapWordSuggester.read(question, kept, mayChangeEarlier)`.
    pub fn read(
        &self,
        question: &WordQuestion,
        kept: &KeptWords,
        may_change_earlier: bool,
    ) -> Option<String> {
        let word = &question.word;
        if question.literal || !question.may_change || question.presses.is_empty() {
            return None;
        }
        let wchars: Vec<char> = word.chars().collect();
        if let Some(start) = wchars.iter().position(|&c| !is_apostrophe(c)) {
            if start > 0 {
                let sub = question.part(start, wchars.len());
                let res = self.read(&sub, kept, may_change_earlier)?;
                let mut out: String = wchars[..start].iter().collect();
                out.push_str(&res);
                return Some(out);
            }
        }
        let (overlay, cal, own_beg, own_gen) = {
            let st = self.state.lock().unwrap();
            (
                Arc::clone(&st.user_overlay),
                Arc::clone(&st.calibrated_centers),
                Arc::clone(&st.own_beginnings),
                st.own_beginnings_gen,
            )
        };
        let stand: Vec<usize> = wchars
            .iter()
            .enumerate()
            .filter(|&(i, &c)| c.is_ascii_alphabetic() && !question.presses[i].is_readable())
            .map(|(i, _)| i)
            .collect();
        if !stand.is_empty()
            && (stand.last().copied() == Some(wchars.len() - 1) || !cal.geometry.has_merged_keys)
        {
            return None;
        }
        let touched = if may_change_earlier {
            question.touched()
        } else {
            word.clone()
        };
        let stays = |part: &WordQuestion| -> bool {
            kept.contains(&part.touched()) || self.stays_as_touched(part, &cal.geometry, &overlay)
        };
        let q_touched = question.touched();
        let is_beg_of_kept = kept.any_begins_with(&q_touched)
            && !TypedLetters::of(
                &q_touched,
                &question.presses,
                Arc::clone(&cal.geometry),
                question.letters_follow,
            )
            .has_open;
        if is_beg_of_kept || stays(question) {
            return Some(touched);
        }
        if wchars
            .iter()
            .any(|&c| !c.is_ascii_alphabetic() && !is_apostrophe(c))
        {
            return Some(word.clone());
        }
        let certain = wchars
            .iter()
            .rposition(|&c| is_apostrophe(c))
            .filter(|&idx| idx > 0 && stays(&question.part(0, idx)))
            .unwrap_or(0);
        let stand_set: HashSet<usize> = stand.into_iter().collect();
        let presses: Vec<TapPress> = question
            .presses
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut cp = p.clone();
                if stand_set.contains(&i) {
                    cp.ch = wchars[i];
                    cp.whole = true;
                } else {
                    let k = p.key_char();
                    cp.ch = if is_apostrophe(k) { '\'' } else { k };
                    cp.was_read = false;
                    cp.whole = p.whole || i < certain;
                }
                cp
            })
            .collect();

        let on_screen_prev: String = letters_of(&wchars[..wchars.len() - 1].iter().collect::<String>());
        let read_str = {
            let mut st = self.state.lock().unwrap();
            let reuse = st.reading_after.as_ref().map_or(false, |r| {
                r.previous == question.previous && r.own_gen == own_gen && r.cal_gen == cal.generation
            });
            if !reuse {
                let after = self.beginning_odds.after(&question.previous, &own_beg);
                let live = LiveReading::new(
                    after,
                    Arc::clone(&cal.touches_while_typing),
                    self.rule.while_typing(cal.keys),
                );
                st.reading_after = Some(ReadingAfterCache {
                    previous: question.previous.clone(),
                    own_gen,
                    cal_gen: cal.generation,
                    reading: live,
                });
            }
            let live = &mut st.reading_after.as_mut().unwrap().reading;
            live.read(&presses, &on_screen_prev, may_change_earlier).ok()?
        };
        let rchars: Vec<char> = read_str.chars().collect();
        let shown: String = wchars
            .iter()
            .enumerate()
            .map(|(i, &wc)| {
                if is_apostrophe(wc) {
                    wc
                } else {
                    with_case_of(wc, rchars[i])
                }
            })
            .collect();
        let shown_low = letters_of(&shown);
        if self.may_be_offered(self.front_of(&shown_low), &overlay) {
            Some(shown)
        } else {
            Some(touched)
        }
    }

    pub fn decide(
        &self,
        question: &WordQuestion,
        seen_words: &HashSet<String>,
        max_results: usize,
        include_row: bool,
        want_readings: bool,
    ) -> WordDecisionOutput {
        let mut readings = if want_readings {
            Some(Vec::new())
        } else {
            None
        };
        let mut out = self.decide_recursive(
            question,
            seen_words,
            max_results,
            include_row,
            readings.as_mut(),
        );
        out.readings = readings;
        out
    }

    fn decide_recursive(
        &self,
        question: &WordQuestion,
        seen_words: &HashSet<String>,
        max_results: usize,
        include_row: bool,
        readings: Option<&mut Vec<WordReading>>,
    ) -> WordDecisionOutput {
        let word = &question.word;
        let inside = word.trim_matches(|c| c == '\'' || c == '\u{2019}');
        let has_apos = word.chars().any(is_apostrophe);
        if !has_apos
            || inside.is_empty()
            || question.kept
            || self.is_known_word(&question.touched())
            || question.forms.exact_protected_display(word).is_some()
        {
            return self.decide_word(
                question,
                &[],
                &[],
                seen_words,
                max_results,
                include_row,
                readings,
            );
        }

        let part = |from: usize, until: usize| -> WordQuestion {
            let mut p = question.part(from, until);
            p.expands_shorthands = false;
            p
        };

        let wchars: Vec<char> = word.chars().collect();
        if inside.len() < word.len() {
            let start = wchars
                .iter()
                .position(|&c| !is_apostrophe(c))
                .unwrap_or(0);
            let end = wchars
                .iter()
                .rposition(|&c| !is_apostrophe(c))
                .map(|p| p + 1)
                .unwrap_or(start);
            let is_quoted = start > 0 && end < wchars.len();
            let mut sub_q = part(start, end);
            sub_q.is_letter_here = question.is_letter_here || is_quoted;
            let mut inner = self.decide_recursive(&sub_q, seen_words, max_results, include_row, readings);
            let prefix: String = wchars[..start].iter().collect();
            let suffix: String = wchars[end..].iter().collect();
            let inside_has_apos = inside.chars().any(is_apostrophe);
            let around = |written: &str| -> String {
                if start == 0 && !inside_has_apos && written.chars().any(is_apostrophe) {
                    written.to_string()
                } else {
                    format!("{prefix}{written}{suffix}")
                }
            };
            for c in &mut inner.candidates {
                c.word = around(&c.word);
                c.label = around(&c.label);
            }
            if let Some(ref mut row) = inner.row {
                for c in row {
                    c.word = around(&c.word);
                    c.label = around(&c.label);
                }
            }
            if let Some(ref mut v) = inner.verdict {
                v.letters = around(&v.letters);
                v.other = v.other.as_deref().map(around);
            }
            if !suffix.is_empty() {
                inner.continuation = None;
            }
            return inner;
        }

        let internal_apostrophes = wchars.iter().filter(|&&c| is_apostrophe(c)).count();
        if internal_apostrophes > 2 {
            return self.decide_word(
                question,
                &[],
                &[],
                seen_words,
                max_results,
                include_row,
                readings,
            );
        }
        let mark = wchars.iter().rposition(|&c| is_apostrophe(c)).unwrap();
        let mut fronts: Vec<WordReading> = Vec::new();
        let front_q = part(0, mark);
        let front_dec = self.decide_recursive(&front_q, seen_words, max_results, false, Some(&mut fronts));
        if fronts.is_empty() {
            let written = front_dec
                .candidates
                .first()
                .filter(|c| c.auto_commit)
                .map(|c| c.word.clone())
                .unwrap_or_else(|| front_q.word.clone());
            fronts.push(WordReading {
                word: written,
                evidence: vec![0.0; EVIDENCE_COUNT],
                lead: 0.0,
            });
        }
        let mut joined: Vec<WordReading> = Vec::new();
        let mut no_apos: Option<WordQuestion> = None;
        for (idx, &ch) in wchars.iter().enumerate() {
            if !is_apostrophe(ch) {
                let piece = part(idx, idx + 1);
                no_apos = Some(match no_apos {
                    None => piece,
                    Some(acc) => acc.concat(&piece),
                });
            }
        }
        if let Some(na) = no_apos {
            let _ = self.decide_word(&na, &[], &[], seen_words, max_results, false, Some(&mut joined));
        }
        self.decide_word(
            question,
            &fronts,
            &joined,
            seen_words,
            max_results,
            include_row,
            readings,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn decide_word(
        &self,
        question: &WordQuestion,
        fronts: &[WordReading],
        joined: &[WordReading],
        seen_words: &HashSet<String>,
        max_results: usize,
        include_row: bool,
        readings: Option<&mut Vec<WordReading>>,
    ) -> WordDecisionOutput {
        let on_screen = &question.word;
        let raw_word = question.touched();
        let was_read = on_screen != &raw_word;
        let presses = &question.presses;
        let is_meant = question.kept || (!presses.is_empty() && presses.iter().all(|p| p.whole));
        let stays =
            is_meant || (!presses.is_empty() && presses.iter().all(|p| !p.is_typed()));

        let (overlay, overlay_gen, model, model_gen, cal) = {
            let st = self.state.lock().unwrap();
            (
                Arc::clone(&st.user_overlay),
                st.overlay_gen,
                Arc::clone(&st.personal_model),
                st.model_gen,
                Arc::clone(&st.calibrated_centers),
            )
        };

        let letters_beside = |words: &[TapSuggestion]| -> Vec<TapSuggestion> {
            let change = words.first().filter(|c| c.auto_commit);
            let mut items: Vec<WordQuestion> = Vec::new();
            if was_read {
                items.push(question.as_touched());
            }
            if change.is_some() {
                items.push(question.clone());
            }
            let offered_words: Vec<String> = words.iter().map(|c| c.word.clone()).collect();
            items
                .into_iter()
                .filter(|it| {
                    change.map_or(true, |ch| it.word != ch.word)
                        && !Self::is_undecided_word_with_geom(
                            &it.word,
                            &it.presses,
                            &cal.geometry,
                            it.letters_follow,
                            &offered_words,
                        )
                })
                .map(|it| TapSuggestion::new(it.word, false, TapSuggestionKind::Literal))
                .collect()
        };

        let certain_with = |word: Option<TapSuggestion>, continuation: Option<ContinuationAdvice>| -> WordDecisionOutput {
            let words: Vec<TapSuggestion> = word.into_iter().collect();
            let row = if include_row {
                let mut r: Vec<TapSuggestion> =
                    words.iter().filter(|w| w.auto_commit).cloned().collect();
                r.extend(letters_beside(&words));
                r.extend(words.iter().filter(|w| !w.auto_commit).cloned());
                Some(r)
            } else {
                None
            };
            WordDecisionOutput {
                candidates: words,
                verdict: None,
                row,
                readings: None,
                continuation,
            }
        };

        let lower = letters_of(&raw_word);
        let letter_count = raw_word.chars().filter(|c| c.is_alphabetic()).count();
        if letter_count == 0 {
            return certain_with(None, None);
        }

        let is_all_caps =
            letter_count >= 2 && !raw_word.chars().any(|c| c.is_alphabetic() && c.is_lowercase());
        let typed = TypedLetters::of(
            &raw_word,
            presses,
            Arc::clone(&cal.geometry),
            question.letters_follow,
        );
        let undecided = Self::is_undecided_inner(&lower, &typed);

        let literal = question.literal || typed.literal(&raw_word);
        let continuation = if include_row
            && !literal
            && !question.is_letter_here
            && lower.len() >= 4
            && lower.bytes().all(|b| b.is_ascii_lowercase())
        {
            Some(self.compute_continuation(&lower, &typed, &cal.geometry, &overlay, &model))
        } else {
            None
        };
        let certain = |word: Option<TapSuggestion>| certain_with(word, continuation.clone());

        if !was_read && question.expands_shorthands && !is_meant && !literal {
            if let Some(sh) = question
                .forms
                .auto_shorthand_for_exact(&raw_word, &question.profile, false)
            {
                let is_written = question.may_change && sh.expansion != raw_word;
                return certain(Some(TapSuggestion::with_label(
                    sh.expansion.clone(),
                    is_written,
                    TapSuggestionKind::Correction,
                    chip_display_label(sh),
                )));
            }
        }

        if let Some(exact_protected) = question.forms.exact_protected_display(on_screen) {
            if !is_plain_standard_token(exact_protected) {
                let should_restore_case = !literal && !is_all_caps
                    && !is_meant
                    && exact_protected != on_screen
                    && exact_protected.chars().any(char::is_uppercase);
                return certain(Some(TapSuggestion::new(
                    exact_protected.to_string(),
                    question.may_change && should_restore_case,
                    TapSuggestionKind::Literal,
                )));
            }
        }

        let is_custom_word = overlay.custom_lower_to_display.contains_key(&lower);
        let is_never_suggested = !is_custom_word && self.lexicon_filter.is_no_suggest(&lower);
        if !was_read && !undecided && is_never_suggested {
            return certain(None);
        }
        if !was_read && lower == "i" {
            if raw_word == "I" {
                return certain(None);
            }
            let is_written = question.may_change && question.profile != "casual" && !stays && !literal;
            return certain(Some(TapSuggestion::new(
                "I".to_string(),
                is_written,
                TapSuggestionKind::Correction,
            )));
        }

        let is_ignored_word = overlay.ignored_lower.contains(&lower);
        let learned = model.learned_words.contains(&lower)
            && !is_custom_word
            && !is_ignored_word
            && !overlay.contact_letters_to_display.contains_key(&lower);
        let spells_user_word = is_custom_word || is_ignored_word || learned;
        let is_user_word = spells_user_word && !undecided;
        let extended_known = !spells_user_word
            && !self.entry_by_lower.contains_key(&lower)
            && self.is_extended_hunspell_word(&lower);

        let extended_synthetic;
        let known_entry: Option<&LexEntry> = if undecided && is_never_suggested {
            None
        } else if extended_known {
            extended_synthetic = LexEntry {
                lower: lower.clone(),
                display: lower.clone(),
                rank: EXTENDED_HUNSPELL_RANK,
                word_id: -1,
                is_proper_noun: false,
                is_no_suggest: false,
                is_person_name: false,
                is_also_common_name: false,
                exact_only: false,
                ambiguous: false,
            };
            Some(&extended_synthetic)
        } else {
            self.entry_of(&lower)
        };

        let contact_display = overlay
            .contact_lower_to_display
            .get(&lower)
            .or_else(|| overlay.contact_letters_to_display.get(&lower))
            .map(String::as_str);
        let is_explicit_proper_literal =
            known_entry.map_or(false, |e| e.is_proper_noun && e.display == raw_word);
        let is_ambiguous_literal =
            known_entry.map_or(false, |e| e.ambiguous) && !is_explicit_proper_literal;
        let is_standard_known_entry =
            known_entry.map_or(false, |e| !e.is_person_name) && !is_ambiguous_literal;
        let is_known_person_name = !is_user_word
            && (known_entry.map_or(false, |e| e.is_person_name)
                || (contact_display.is_some() && !is_standard_known_entry));
        let is_known_word = spells_user_word || is_standard_known_entry;

        let prev_norm = if question.previous != SENTENCE_START {
            Some(question.previous.as_str())
        } else {
            None
        };
        let is_mid_sentence_explicit_cap = prev_norm.is_some()
            && !question.automatic_capitals
            && raw_word.chars().next().map_or(false, char::is_uppercase)
            && !is_all_caps;
        let prev_id = prev_norm.map_or(-1, |p| self.listed_words.id_of(p));

        let ctx = ScoreCtx {
            prev_id,
            prev_norm,
            seen_words,
            personal: &model,
            overlay: &overlay,
            cal: &cal,
        };

        let accepted = if is_known_word {
            None
        } else {
            model
                .verified_correction(&lower)
                .filter(|vc| {
                    self.is_verified_word_with_overlay(&vc.target, &overlay)
                        || model.learned_words.contains(&vc.target)
                })
                .cloned()
        };
        let accepted_word = accepted
            .as_ref()
            .map(|a| self.word_identity(&a.target).to_string());

        let own_form_of = |key: &str| -> Option<String> {
            let acc_disp = accepted
                .as_ref()
                .and_then(|a| {
                    if accepted_word.as_deref() == Some(self.word_identity(key)) {
                        a.display.as_deref()
                    } else {
                        None
                    }
                });
            self.user_form(key, &overlay, &model, acc_disp)
                .map(|form| style_candidate(&raw_word, form))
        };

        // Insertion-ordered candidate map (matches Kotlin LinkedHashMap).
        let mut cands_vec: Vec<ScoredCand> = Vec::with_capacity(24);
        let mut cands_idx: HashMap<String, usize> = HashMap::with_capacity(24);

        let push_cand = |cands_vec: &mut Vec<ScoredCand>,
                         cands_idx: &mut HashMap<String, usize>,
                         display: String,
                         kind: TapSuggestionKind,
                         score: f32,
                         is_curated: bool,
                         is_merged_exact: bool,
                         force_person_name: bool| {
            let offered_norm = letters_of(&display);
            let identity = self.word_identity(&offered_norm).to_string();
            if !typed.keeps_chosen(&identity, &lower, kind == TapSuggestionKind::Completion) {
                return;
            }
            if identity != lower
                && !overlay.ignored_lower.is_empty()
                && offered_norm
                    .split(' ')
                    .any(|part| !self.may_be_offered(part, &overlay))
            {
                return;
            }
            let shown = own_form_of(&offered_norm).unwrap_or(display);
            let norm = letters_of(&shown);
            let lex = self.entry_of(&norm);
            let is_saved = overlay.custom_lower_to_display.contains_key(&norm)
                || overlay.custom_lower_to_display.contains_key(&identity);
            let is_name = self.is_person_name(&norm, &overlay) || (force_person_name && !is_saved);
            let is_proper = is_name
                || lex.map_or(false, |e| e.is_proper_noun)
                || (is_mid_sentence_explicit_cap && lex.map_or(false, |e| e.is_also_common_name));
            if let Some(&idx) = cands_idx.get(&norm) {
                let existing = &mut cands_vec[idx];
                let preserve_corr = kind == TapSuggestionKind::Completion
                    && existing.kind != TapSuggestionKind::Completion;
                if score < existing.score {
                    existing.score = score;
                    existing.display = shown;
                    if !preserve_corr {
                        existing.kind = kind;
                    }
                }
                existing.is_curated |= is_curated;
                existing.is_merged_exact |= is_merged_exact;
                existing.is_person_name = (existing.is_person_name && is_name)
                    || (force_person_name && is_mid_sentence_explicit_cap);
                existing.is_proper_noun |= is_proper;
            } else {
                let idx = cands_vec.len();
                cands_idx.insert(norm.clone(), idx);
                cands_vec.push(ScoredCand {
                    display: shown,
                    norm_lower: norm,
                    kind,
                    score,
                    is_curated,
                    is_merged_exact,
                    is_person_name: is_name,
                    is_proper_noun: is_proper,
                    adjusted: 0.0,
                    tier: 0,
                });
            }
        };

        // 1. Curated contractions and classic finger slips
        let curated = curated_auto_map().get(&lower).map(String::as_str);
        if let Some(cur_str) = curated {
            if !is_user_word {
                let styled = style_candidate(&raw_word, cur_str);
                let target_low = cur_str.to_ascii_lowercase();
                let target_entry = self.entry_of(&target_low);
                let rank = target_entry.map_or(250, |e| e.rank);
                let wid = target_entry.map_or(-1, |e| e.word_id);
                let kind = if styled.contains('\'') || styled.contains('\u{2019}') {
                    TapSuggestionKind::Contraction
                } else if styled.contains(' ') {
                    TapSuggestionKind::Split
                } else {
                    TapSuggestionKind::Correction
                };
                push_cand(
                    &mut cands_vec,
                    &mut cands_idx,
                    styled,
                    kind,
                    self.lm_bits(rank, wid, &target_low, &ctx) - 4.5,
                    true,
                    false,
                    false,
                );
            }
        }

        // 1b. Personal verified typo-pair prior
        if let Some(ref acc) = accepted {
            let target_low = &acc.target;
            let target_entry = self.entry_of(target_low);
            let rank = target_entry.map_or(1_500, |e| e.rank);
            let wid = target_entry.map_or(-1, |e| e.word_id);
            let display = target_entry
                .filter(|e| !e.ambiguous)
                .map(|e| e.display.as_str())
                .unwrap_or(target_low.as_str());
            let repeat_bonus = (((1.0 + acc.count as f64).ln() as f32) * 0.65).min(1.8);
            push_cand(
                &mut cands_vec,
                &mut cands_idx,
                style_candidate(&raw_word, display),
                TapSuggestionKind::Correction,
                self.lm_bits(rank, wid, target_low, &ctx) + 1.4 - repeat_bonus,
                false,
                false,
                false,
            );
        }

        // 2. Merged-key & k-way superkey zero-cost exact disambiguation
        let is_ascii_letters = lower.bytes().all(|b| b.is_ascii_lowercase());
        let on_merged_keys =
            cal.geometry.has_merged_keys && (2..=MAX_SPATIAL_LEN).contains(&lower.len()) && is_ascii_letters;
        if on_merged_keys {
            self.add_merged_key_exact_candidates(
                &raw_word,
                &lower,
                &ctx,
                &overlay,
                |w| typed.reads(w, &lower, 0),
                is_mid_sentence_explicit_cap,
                &mut |d, k, s, fpn| push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, true, fpn),
            );
        }

        // Where every letter was pressed; None when any press coordinate is missing.
        let raw_char_len = raw_word.chars().count();
        let tap_points_vec: Option<Vec<SwipePoint>> = {
            let pts: Vec<SwipePoint> = presses.iter().filter_map(|p| p.point).collect();
            if pts.len() == raw_char_len {
                Some(pts)
            } else {
                None
            }
        };
        let tap_points = tap_points_vec.as_deref();
        let has_slips = is_ascii_letters && (2..=MAX_SPATIAL_LEN).contains(&lower.len());
        let tap_dist_sq_vec = if let Some(pts) = tap_points {
            if is_ascii_letters && lower.len() <= MAX_SPATIAL_LEN {
                Some(build_tap_dist_sq_table(pts, lower.len(), &cal))
            } else {
                None
            }
        } else {
            None
        };
        let tap_dist_sq = tap_dist_sq_vec.as_deref();

        let keep_literal = curated.is_none()
            && known_entry.map_or(false, |e| e.exact_only)
            && !is_ambiguous_literal
            && !is_user_word;

        // 4. Spatial touch-coordinate and unrestricted OSA<=2 typos
        if let (Some(pts), Some(dist_sq)) = (tap_points, tap_dist_sq) {
            self.score_spatial_neighbors(&raw_word, &lower, pts, dist_sq, &ctx, &mut |d, k, s| {
                push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false);
            });
        }
        if has_slips && !is_known_word {
            self.add_unrestricted_osa_candidates(&raw_word, &lower, &ctx, tap_dist_sq, &mut |d, k, s| {
                push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false);
            });
        }

        // 4b. Correlated hand-drift
        if !is_known_word && is_ascii_letters && (4..=14).contains(&lower.len()) {
            self.add_correlated_drift_candidates(&raw_word, &lower, tap_points, &ctx, &mut |d, k, s| {
                push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false);
            });
        }

        // 5. Missing apostrophes, stripped contractions, custom & contact recovery
        if !is_known_word && has_slips {
            self.add_missing_apostrophe_and_custom_candidates(
                &raw_word,
                &lower,
                tap_dist_sq,
                &ctx,
                &overlay,
                is_mid_sentence_explicit_cap,
                &mut |d, k, s, fpn| push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, fpn),
            );
        }

        // 6. Missing spacebar, variable-length noisy splits, unfinished-tail splits & multi-word chains
        let mut unfinished_chains: Vec<(String, f32)> = Vec::new();
        // The fitted rule needs evidence of exact pairs, including a press for Space.
        // Noisy merged, variable-length, and unfinished-tail readings are offered only as manual chips.
        let mut split_chips = Vec::new();
        if !literal && !is_known_word && is_ascii_letters && lower.len() >= 4 {
            let merged = cal.geometry.has_merged_keys;
            self.add_space_splits(&raw_word, &lower, tap_points, tap_dist_sq, &ctx, &mut |d, k, s, exact_pair| {
                if !merged || exact_pair {
                    push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false);
                } else if include_row {
                    split_chips.push((d, s));
                }
            });
            if lower.len() >= 6 && include_row {
                self.add_varlen_and_tail_splits(&raw_word, &lower, &typed, &ctx, &mut |d, s| {
                    split_chips.push((d, s));
                });
            }
            if lower.len() >= 6 && (include_row || !merged) {
                unfinished_chains = self.add_multi_word_chain_splits(
                    &raw_word, &lower, tap_points, &ctx,
                    &mut |d, k, s| {
                        if merged {
                            split_chips.push((d, s));
                        } else {
                            push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false);
                        }
                    },
                );
            }
        }

        if keep_literal {
            let ke = known_entry.unwrap();
            push_cand(
                &mut cands_vec,
                &mut cands_idx,
                style_candidate(&raw_word, &ke.display),
                TapSuggestionKind::Literal,
                self.lm_bits(ke.rank, ke.word_id, &lower, &ctx),
                false,
                false,
                false,
            );
        }

        let own_form = if is_custom_word || learned {
            self.user_form(&lower, &overlay, &model, None)
                .map(str::to_string)
        } else {
            None
        };
        let restores_capitals = own_form.as_ref().map_or(false, |of| {
            of != &raw_word && of.chars().any(char::is_uppercase) && !is_all_caps
        });
        if let Some(ref of) = own_form {
            if !undecided {
                let score = if is_custom_word {
                    self.saved_word_bits(&lower, &ctx) - 4.5
                } else if restores_capitals {
                    self.lm_bits(EXTENDED_HUNSPELL_RANK, -1, &lower, &ctx) - 2.0
                } else {
                    0.0
                };
                push_cand(
                    &mut cands_vec,
                    &mut cands_idx,
                    style_candidate(&raw_word, of),
                    if restores_capitals {
                        TapSuggestionKind::Correction
                    } else {
                        TapSuggestionKind::Literal
                    },
                    score,
                    false,
                    false,
                    false,
                );
            }
        }

        let person_form = if is_known_person_name {
            let name = contact_display.unwrap_or_else(|| known_entry.unwrap().display.as_str());
            let name_low = letters_of(name);
            Some(own_form_of(&name_low).unwrap_or_else(|| style_candidate(&raw_word, name)))
        } else {
            None
        };
        if let Some(ref pf) = person_form {
            let person_rank = if contact_display.is_some() {
                CONTACT_NAME_RANK
            } else {
                known_entry.unwrap().rank
            };
            push_cand(
                &mut cands_vec,
                &mut cands_idx,
                pf.clone(),
                if pf == &raw_word {
                    TapSuggestionKind::Literal
                } else {
                    TapSuggestionKind::Correction
                },
                self.lm_bits(
                    person_rank,
                    known_entry.map_or(-1, |e| e.word_id),
                    known_entry.map_or(lower.as_str(), |e| e.lower.as_str()),
                    &ctx,
                ) - 1.0,
                false,
                false,
                true,
            );
        }

        let manual_literal =
            is_ambiguous_literal && !is_user_word && !cands_idx.contains_key(&lower);
        if manual_literal {
            let ke = known_entry.unwrap();
            push_cand(
                &mut cands_vec,
                &mut cands_idx,
                style_candidate(&raw_word, &ke.display),
                TapSuggestionKind::Literal,
                self.lm_bits(ke.rank, ke.word_id, &lower, &ctx),
                false,
                false,
                false,
            );
        }

        let is_exact_name_match = |cand: &ScoredCand| -> bool {
            cand.is_person_name
                && (cand.is_merged_exact
                    || cand.norm_lower == lower
                    || cand.norm_lower.replace('\'', "") == lower)
        };
        let is_unique_prefix_name_match = |cand: &ScoredCand, all: &[ScoredCand]| -> bool {
            cand.is_person_name
                && lower.len() >= 4
                && (cand.norm_lower.starts_with(&lower)
                    || cand.kind == TapSuggestionKind::Completion)
                && !all.iter().any(|it| {
                    !it.is_person_name
                        && (it.kind == TapSuggestionKind::Completion
                            || it.kind == TapSuggestionKind::Literal
                            || it.is_merged_exact
                            || it.is_curated)
                })
        };

        let rank_cands = |all: &mut [ScoredCand]| -> Vec<usize> {
            let has_any_name = all
                .iter()
                .any(|c| c.is_person_name || (is_mid_sentence_explicit_cap && c.is_proper_noun));
            let has_exact_merged_non_name =
                all.iter().any(|c| !c.is_person_name && c.is_merged_exact);
            let has_single_word_non_name = all.iter().any(|c| {
                !c.is_person_name
                    && c.kind != TapSuggestionKind::Split
                    && (c.is_merged_exact
                        || c.norm_lower == lower
                        || self
                            .entry_of(&c.norm_lower)
                            .map_or(i32::MAX, |e| e.rank)
                            < EXTENDED_HUNSPELL_RANK)
            });
            let has_any_non_name = all.iter().any(|c| !c.is_person_name);
            let is_exact_proper_or_name = |c: &ScoredCand| -> bool {
                (c.is_person_name || c.is_proper_noun)
                    && (c.is_merged_exact
                        || c.norm_lower == lower
                        || c.norm_lower.replace('\'', "") == lower)
            };
            let has_exact_merged_name = all.iter().any(|c| c.is_person_name && c.is_merged_exact);
            let has_exact_proper_or_name =
                is_mid_sentence_explicit_cap && all.iter().any(&is_exact_proper_or_name);

            let mut filtered: Vec<usize> = if !has_any_name {
                (0..all.len()).collect()
            } else {
                (0..all.len())
                    .filter(|&i| {
                        let c = &all[i];
                        !c.is_person_name
                            || is_exact_name_match(c)
                            || is_mid_sentence_explicit_cap
                            || is_unique_prefix_name_match(c, all)
                            || !has_any_non_name
                    })
                    .collect()
            };

            let uniq_flags: Vec<bool> = filtered
                .iter()
                .map(|&i| is_unique_prefix_name_match(&all[i], all))
                .collect();
            for (&idx, &is_uniq) in filtered.iter().zip(uniq_flags.iter()) {
                let c = &mut all[idx];
                c.tier = if keep_literal && !cal.geometry.has_merged_keys && c.norm_lower == lower {
                    -1
                } else if manual_literal && c.norm_lower == lower {
                    i32::MAX
                } else if !has_any_name {
                    0
                } else if is_mid_sentence_explicit_cap && has_exact_proper_or_name {
                    if is_exact_proper_or_name(c) {
                        0
                    } else if !c.is_person_name && c.is_merged_exact {
                        1
                    } else if c.is_person_name {
                        2
                    } else {
                        3
                    }
                } else if is_mid_sentence_explicit_cap {
                    if !c.is_person_name && (c.is_merged_exact || c.norm_lower == lower) {
                        0
                    } else {
                        1
                    }
                } else if has_exact_merged_non_name && has_exact_merged_name {
                    if !c.is_person_name && c.is_merged_exact {
                        0
                    } else if c.is_person_name && c.is_merged_exact {
                        1
                    } else if !c.is_person_name {
                        2
                    } else {
                        3
                    }
                } else if has_exact_merged_name {
                    if c.is_person_name && c.is_merged_exact {
                        0
                    } else if !c.is_person_name {
                        1
                    } else {
                        2
                    }
                } else if !has_single_word_non_name {
                    if is_uniq || is_exact_name_match(c) {
                        0
                    } else if !c.is_person_name {
                        1
                    } else {
                        2
                    }
                } else if !c.is_person_name {
                    0
                } else {
                    1
                };
                c.adjusted = 0.0;
            }

            if model.has_collision_preferences() && filtered.len() >= 2 {
                let comp_norms: Vec<String> = filtered
                    .iter()
                    .filter(|&&i| all[i].is_merged_exact || all[i].norm_lower == lower)
                    .map(|&i| all[i].norm_lower.clone())
                    .collect();
                for &i in &filtered {
                    if all[i].is_merged_exact || all[i].norm_lower == lower {
                        let pref: f64 = comp_norms
                            .iter()
                            .map(|other| {
                                model.signed_pairwise_preference_bits(&all[i].norm_lower, other)
                                    as f64
                            })
                            .sum();
                        all[i].adjusted = -(pref as f32).clamp(-3.2, 3.2);
                    }
                }
            }

            filtered.sort_by(|&a, &b| {
                all[a]
                    .tier
                    .cmp(&all[b].tier)
                    .then_with(|| (all[a].score + all[a].adjusted).total_cmp(&(all[b].score + all[b].adjusted)))
                    .then_with(|| all[a].norm_lower.cmp(&all[b].norm_lower))
            });
            filtered
        };

        let found_indices = rank_cands(&mut cands_vec);
        let mut meant_map: HashMap<String, (String, TapSuggestionKind)> = HashMap::new();
        let mut scored_for_rule: Vec<ScoredForRule> = Vec::with_capacity(cands_vec.len());
        let mut offer_to_rule = |c: &ScoredCand, place: Option<usize>| {
            let word = if c.norm_lower == lower {
                lower.clone()
            } else if c.is_person_name {
                c.norm_lower.replace('\'', "")
            } else {
                self.word_identity(&c.norm_lower).to_string()
            };
            if !meant_map.contains_key(&word) {
                meant_map.insert(word.clone(), (c.display.clone(), c.kind));
                scored_for_rule.push(ScoredForRule {
                    word,
                    score: c.score + c.adjusted,
                    place,
                });
            }
        };
        for (place, &idx) in found_indices.iter().enumerate() {
            offer_to_rule(&cands_vec[idx], Some(place));
        }
        for c in &cands_vec {
            offer_to_rule(c, None);
        }

        let has_inner_cap = has_inner_capital(&raw_word);
        let is_alone = lower.len() == 1;
        let is_letter = is_alone && (question.is_letter_here || is_mid_sentence_explicit_cap);
        let mut short_for_letter_to_word: HashMap<u8, String> = HashMap::new();
        if is_alone {
            for (&letter_b, word_str) in &self.one_letter_words.words {
                let s = [letter_b];
                let ls = std::str::from_utf8(&s).unwrap();
                if typed.reads(ls, &lower, 0) && self.may_be_offered(word_str, &overlay) {
                    short_for_letter_to_word.insert(letter_b, word_str.clone());
                }
            }
        }
        let stands = literal || stays
            || is_letter
            || (!was_read && self.is_certain(&raw_word, undecided, &question.forms, &overlay));
        let touched_as = if stays {
            raw_word.clone()
        } else if restores_capitals {
            style_candidate(&raw_word, own_form.as_deref().unwrap())
        } else if has_inner_cap || question.profile == "casual" {
            raw_word.clone()
        } else {
            person_form.clone().unwrap_or_else(|| raw_word.clone())
        };

        let shown_fronts: HashMap<String, String> = fronts
            .iter()
            .map(|r| (letters_of(&r.word), r.word.clone()))
            .collect();
        let shown_joined: HashMap<String, String> = joined
            .iter()
            .map(|r| (letters_of(&r.word), r.word.clone()))
            .collect();

        let shown_as = |word: &str| -> String {
            let front = self.front_of(word);
            if front != word {
                if let Some(sf) = shown_fronts.get(front) {
                    let combined = format!("{sf}{}", &word[front.len()..]);
                    return style_candidate(&raw_word, &combined);
                }
            }
            if word == lower {
                return touched_as.clone();
            }
            if let Some(sj) = shown_joined.get(word) {
                return sj.clone();
            }
            if let Some((disp, _)) = meant_map.get(word) {
                return disp.clone();
            }
            if let Some(of) = own_form_of(word) {
                return of;
            }
            let base = if word.contains(' ') {
                word.split(' ')
                    .map(|part| {
                        self.entry_of(part)
                            .map(|e| self.split_display(e, &ctx))
                            .unwrap_or_else(|| part.to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                self.entry_of(word)
                    .map(|e| e.display.clone())
                    .unwrap_or_else(|| word.to_string())
            };
            style_candidate(&raw_word, &base)
        };

        let on_screen_low = letters_of(on_screen);
        let letters_as = if literal || (was_read && (stays || has_inner_cap || question.profile == "casual")) {
            on_screen.clone()
        } else {
            shown_as(&on_screen_low)
        };

        let mut weighed_buf: Option<Vec<WordReading>> = if readings.is_some() {
            Some(Vec::new())
        } else {
            None
        };

        let chosen = if stands {
            None
        } else {
            let short_for_rule: HashMap<String, String> = short_for_letter_to_word
                .iter()
                .map(|(&lb, w)| (w.clone(), (lb as char).to_string()))
                .collect();
            let mut never_set = HashSet::new();
            if !typed.has_chosen
                && short_for_letter_to_word
                    .keys()
                    .any(|k| self.one_letter_words.never.contains(k))
            {
                for cand in [&lower, &on_screen_low] {
                    if !self.is_verified_word_with_overlay(cand, &overlay)
                        && !model.learned_words.contains(cand)
                    {
                        never_set.insert(cand.clone());
                    }
                }
            }
            let own = self.own_words_cached(&overlay, overlay_gen, &model, model_gen);
            let are_typed = |s: &str| -> bool {
                s.len() == lower.len() && typed.reads(s, &lower, 0)
            };
            let is_listed = |w: &str| -> bool { self.is_verified_word_with_overlay(w, &overlay) };
            let is_pn = |w: &str| -> bool { self.is_person_name(self.front_of(w), &overlay) };
            let raw_inner_caps = inner_capitals(&raw_word);
            let may_be_meant = |w: &str| -> bool {
                if !overlay.ignored_lower.is_empty()
                    && w.split(' ')
                        .any(|part| !self.may_be_offered(self.front_of(part), &overlay))
                {
                    return false;
                }
                if is_alone && w.len() == 1 && !cands_idx.contains_key(w) {
                    return false;
                }
                if !typed.has_chosen && !has_inner_cap {
                    return true;
                }
                let letters = if lower.contains('\'') {
                    w.to_string()
                } else {
                    w.replace('\'', "")
                };
                if letters.len() != lower.len() || w.contains(' ') || !typed.reads(&letters, &lower, 0)
                {
                    return false;
                }
                !has_inner_cap || inner_capitals(&shown_as(w)) == raw_inner_caps
            };
            let mq = MeantWordQuestion {
                typed: &lower,
                on_screen: &on_screen_low,
                presses,
                touches: &cal.touches,
                keys: cal.keys,
                previous: &question.previous,
                is_known: is_known_word || is_known_person_name,
                are_typed: &are_typed,
                scored: &scored_for_rule,
                fronts,
                joined,
                short_for: &short_for_rule,
                never: &never_set,
                personal: &model,
                own: &own,
                is_listed: &is_listed,
                is_person_name: &is_pn,
                may_be_meant: &may_be_meant,
            };
            Some(self.meant_word.choose(&mq, weighed_buf.as_mut()))
        };

        if let (Some(dest), Some(src)) = (readings, weighed_buf) {
            for r in src {
                let disp = if r.word == on_screen_low {
                    letters_as.clone()
                } else {
                    shown_as(&r.word)
                };
                dest.push(WordReading {
                    word: disp,
                    evidence: r.evidence,
                    lead: r.lead,
                });
            }
        }

        let verdict = chosen.as_ref().map(|it| RuleVerdict {
            version: self.rule.version.clone(),
            letters: letters_as.clone(),
            other: it.other.as_deref().map(&shown_as),
            margin: it.margin,
            chance: it.chance,
        });
        let another = chosen
            .as_ref()
            .map(|c| c.word.as_str())
            .filter(|&w| w != on_screen_low);
        let written_as = another.map(&shown_as).unwrap_or_else(|| letters_as.clone());
        let change: Option<TapSuggestion> = if written_as == *on_screen {
            None
        } else {
            let kind = another
                .and_then(|a| meant_map.get(a).map(|(_, k)| *k))
                .unwrap_or_else(|| {
                    if written_as.contains(' ') {
                        TapSuggestionKind::Split
                    } else if another.is_some()
                        && (written_as.contains('\'') || written_as.contains('\u{2019}'))
                    {
                        TapSuggestionKind::Contraction
                    } else {
                        TapSuggestionKind::Correction
                    }
                });
            Some(TapSuggestion::new(written_as.clone(), question.may_change, kind))
        };

        let same_letters: Vec<TapSuggestion> = if lower.contains('\'') {
            Vec::new()
        } else {
            let mut out = Vec::new();
            let mut seen_inputs = Vec::new();
            for s in [&written_as, on_screen] {
                if !seen_inputs.contains(&s) {
                    seen_inputs.push(s);
                }
            }
            for s in seen_inputs {
                let s_low = letters_of(s);
                if let Some(twin) = self.general.with_same_letters(&s_low) {
                    if self.is_verified_word_with_overlay(twin, &overlay)
                        && self.may_be_offered(twin, &overlay)
                    {
                        let disp = shown_as(twin);
                        if disp != written_as {
                            let kind = if disp.contains('\'') {
                                TapSuggestionKind::Contraction
                            } else if disp == *on_screen {
                                TapSuggestionKind::Literal
                            } else {
                                TapSuggestionKind::Correction
                            };
                            out.push(TapSuggestion::new(disp, false, kind));
                        }
                    }
                }
            }
            out
        };

        let for_letter: Vec<TapSuggestion> = if !is_alone {
            Vec::new()
        } else {
            let mut out = Vec::new();
            for c in &cands_vec {
                if c.norm_lower.len() == 1 && c.norm_lower != lower && c.display != written_as && c.display != *on_screen {
                    out.push(TapSuggestion::new(
                        c.display.clone(),
                        false,
                        TapSuggestionKind::Correction,
                    ));
                }
            }
            let mut short_vals: Vec<&str> = short_for_letter_to_word
                .values()
                .map(String::as_str)
                .collect();
            short_vals.sort_unstable();
            for w in short_vals {
                let disp = shown_as(w);
                if disp != written_as && disp != *on_screen {
                    out.push(TapSuggestion::new(
                        disp,
                        false,
                        TapSuggestionKind::Correction,
                    ));
                }
            }
            out
        };

        let build_list = |sorted_idxs: &[usize], all: &[ScoredCand], beside: &[TapSuggestion]| -> Vec<TapSuggestion> {
            let mut first: Vec<TapSuggestion> = Vec::new();
            if let Some(ref ch) = change {
                first.push(ch.clone());
            }
            first.extend(beside.iter().cloned());
            let other: Vec<TapSuggestion> = same_letters
                .iter()
                .filter(|same| !first.iter().any(|f| f.word == same.word))
                .cloned()
                .collect();
            let others: Vec<usize> = sorted_idxs
                .iter()
                .copied()
                .filter(|&idx| {
                    let disp = &all[idx].display;
                    !first.iter().any(|f| f.word == *disp)
                        && !other.iter().any(|o| o.word == *disp)
                        && !for_letter.iter().any(|fl| fl.word == *disp)
                })
                .collect();
            let change_slot = if change.is_some() { 1 } else { 0 };
            let places = max_results.saturating_sub(other.len() + change_slot);
            let mut shown: Vec<usize> = others.iter().copied().take(places).collect();
            let pushed_out = others.iter().copied().skip(shown.len()).find(|&idx| {
                let c = &all[idx];
                if manual_literal {
                    c.norm_lower == lower
                } else {
                    is_exact_name_match(c) || is_unique_prefix_name_match(c, all)
                }
            });
            let has_name = !manual_literal
                && sorted_idxs.iter().any(|&idx| {
                    let c = &all[idx];
                    c.is_person_name
                        && (shown.contains(&idx)
                            || change.as_ref().map_or(false, |ch| c.display == ch.word))
                });
            if let Some(po) = pushed_out {
                if !has_name && !shown.is_empty() {
                    let last = shown.len() - 1;
                    shown[last] = po;
                }
            }
            let rest: Vec<TapSuggestion> = shown
                .iter()
                .map(|&idx| TapSuggestion::new(all[idx].display.clone(), false, all[idx].kind))
                .collect();
            let ahead = rest
                .iter()
                .position(|it| it.word == written_as)
                .map_or(0, |p| p + 1);
            let mut res = first;
            res.extend(rest[..ahead].iter().cloned());
            res.extend(other);
            res.extend(rest[ahead..].iter().cloned());
            res.extend(for_letter.iter().cloned());
            res
        };

        let candidates = build_list(&found_indices, &cands_vec, &[]);

        let row = if include_row {
            if on_merged_keys {
                self.add_merged_key_exact_candidates(
                    &raw_word,
                    &lower,
                    &ctx,
                    &overlay,
                    |w| typed.same_keys(w, &lower),
                    is_mid_sentence_explicit_cap,
                    &mut |d, k, s, fpn| push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, true, fpn),
                );
            }
            if has_slips && is_known_word && keep_literal {
                self.add_unrestricted_osa_candidates(&raw_word, &lower, &ctx, tap_dist_sq, &mut |d, k, s| {
                    push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false);
                });
            } else if has_slips
                && is_known_word
                && known_entry.is_some()
                && !is_user_word
                && curated.is_none()
            {
                let ke = known_entry.unwrap();
                let literal_bits = self.lm_bits(ke.rank, ke.word_id, &lower, &ctx);
                if let Some(dist_sq) = tap_dist_sq {
                    if extended_known {
                        push_cand(
                            &mut cands_vec,
                            &mut cands_idx,
                            raw_word.clone(),
                            TapSuggestionKind::Literal,
                            spatial_cost_for_word(&lower, dist_sq) + literal_bits - 1.2,
                            false,
                            false,
                            false,
                        );
                    }
                    let lit_floor = cands_idx
                        .get(&lower)
                        .map(|&idx| cands_vec[idx].score)
                        .unwrap_or(literal_bits)
                        + 0.35;
                    self.add_real_word_neighbors(
                        &raw_word,
                        &lower,
                        ke,
                        &ctx,
                        false,
                        lit_floor,
                        &mut |d, k, s| push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false),
                    );
                } else {
                    let lit_score = literal_bits
                        - if ke.rank <= REAL_WORD_COMMON_RANK {
                            2.2
                        } else {
                            1.6
                        };
                    push_cand(
                        &mut cands_vec,
                        &mut cands_idx,
                        style_candidate(&raw_word, &ke.display),
                        TapSuggestionKind::Literal,
                        lit_score,
                        false,
                        false,
                        false,
                    );
                    self.add_real_word_neighbors(
                        &raw_word,
                        &lower,
                        ke,
                        &ctx,
                        true,
                        lit_score + 0.35,
                        &mut |d, k, s| push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, false),
                    );
                }
            }
            for (phrase, sc) in unfinished_chains.into_iter().chain(split_chips) {
                push_cand(&mut cands_vec, &mut cands_idx, phrase, TapSuggestionKind::Split, sc, false, false, false);
            }
            if is_ascii_letters && (1..=20).contains(&lower.len()) {
                if lower.len() == 1 && known_entry.is_some() {
                    push_cand(
                        &mut cands_vec,
                        &mut cands_idx,
                        raw_word.clone(),
                        TapSuggestionKind::Literal,
                        -1.0,
                        false,
                        false,
                        false,
                    );
                }
                self.add_prefix_completions(
                    &raw_word,
                    &lower,
                    tap_points,
                    &ctx,
                    is_known_word,
                    &overlay,
                    &typed,
                    is_mid_sentence_explicit_cap,
                    &mut |d, k, s, fpn| push_cand(&mut cands_vec, &mut cands_idx, d, k, s, false, false, fpn),
                );
            }
            let beside = letters_beside(&candidates);
            let row_sorted = rank_cands(&mut cands_vec);
            let words = build_list(&row_sorted, &cands_vec, &beside);
            let places = max_results + beside.len();
            if question.forms.is_empty()
                || lower.len() < 2
                || (manual_literal && words.len() >= places)
            {
                Some(words)
            } else {
                let forms: Vec<String> = question
                    .forms
                    .punctuated_protected_forms()
                    .iter()
                    .filter(|form| {
                        let skel: String = style_norm(form)
                            .chars()
                            .filter(|c| c.is_ascii_lowercase())
                            .collect();
                        skel.len() == lower.len()
                            && typed.reads(&skel, &lower, 0)
                            && !words.iter().any(|w| w.word.eq_ignore_ascii_case(form))
                    })
                    .take(2)
                    .cloned()
                    .collect();
                let mut final_row: Vec<TapSuggestion> = words
                    .into_iter()
                    .take(places.saturating_sub(forms.len()))
                    .collect();
                for f in forms {
                    final_row.push(TapSuggestion::new(f, false, TapSuggestionKind::Correction));
                }
                Some(final_row)
            }
        } else {
            None
        };

        WordDecisionOutput {
            candidates,
            verdict,
            row,
            readings: None,
            continuation,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_merged_key_exact_candidates<F, P>(
        &self,
        raw_word: &str,
        lower: &str,
        ctx: &ScoreCtx<'_>,
        overlay: &UserOverlay,
        matches: F,
        is_mid_sentence_explicit_cap: bool,
        push_merged: &mut P,
    ) where
        F: Fn(&str) -> bool,
        P: FnMut(String, TapSuggestionKind, f32, bool),
    {
        let geom = &ctx.cal.geometry;
        if !lower.bytes().any(|b| geom.is_merged_char(b)) {
            return;
        }
        let len = lower.len();

        for (c_low, c_disp) in &overlay.custom_order {
            if c_low.len() == len && matches(c_low) {
                push_merged(
                    style_candidate(raw_word, c_disp),
                    TapSuggestionKind::Correction,
                    self.saved_word_bits(c_low, ctx) - 2.6,
                    false,
                );
            }
        }

        let mut learned_sorted: Vec<&str> = ctx
            .personal
            .learned_words
            .iter()
            .map(String::as_str)
            .collect();
        learned_sorted.sort_unstable();
        for word in learned_sorted {
            if word.len() != len
                || !matches(word)
                || overlay.ignored_lower.contains(word)
                || overlay.custom_lower_to_display.contains_key(word)
                || overlay.contact_letters_to_display.contains_key(word)
            {
                continue;
            }
            let score = self.lm_bits(EXTENDED_HUNSPELL_RANK, -1, word, ctx) - 2.6;
            let form = ctx.personal.display_for_learned_word(word).unwrap_or(word);
            push_merged(
                style_candidate(raw_word, form),
                TapSuggestionKind::Correction,
                score,
                false,
            );
        }

        if overlay.ignored_lower.contains(lower)
            && !overlay.custom_lower_to_display.contains_key(lower)
            && !self.entry_by_lower.contains_key(lower)
        {
            push_merged(
                raw_word.to_string(),
                TapSuggestionKind::Literal,
                self.lm_bits(EXTENDED_HUNSPELL_RANK, -1, lower, ctx) - 2.6,
                false,
            );
        }

        for (c_letters, c_disp) in &overlay.contact_letters_to_display {
            if c_letters.len() != len || !matches(c_letters) {
                continue;
            }
            let lex = self.entry_of(c_letters);
            if !is_mid_sentence_explicit_cap && lex.map_or(false, |e| !e.is_person_name) {
                continue;
            }
            let score = self.lm_bits(CONTACT_NAME_RANK, -1, c_letters, ctx) - 2.6;
            let styled = style_candidate(raw_word, c_disp);
            let kind = if c_letters == lower && styled == raw_word {
                TapSuggestionKind::Literal
            } else {
                TapSuggestionKind::Correction
            };
            push_merged(styled, kind, score, true);
        }

        let lb = lower.as_bytes();
        let g0_single = [lb[0]];
        let g1_single = [lb[1]];
        let g0 = {
            let b = geom.merged_group_bytes(lb[0]);
            if b.is_empty() { &g0_single[..] } else { b }
        };
        let g1 = {
            let b = geom.merged_group_bytes(lb[1]);
            if b.is_empty() { &g1_single[..] } else { b }
        };
        for &a in g0 {
            if !a.is_ascii_lowercase() {
                continue;
            }
            let row_off = (a - b'a') as usize * 26;
            for &b in g1 {
                if !b.is_ascii_lowercase() {
                    continue;
                }
                for &idx in &self.by_first_two_letters[row_off + (b - b'a') as usize] {
                    let entry = &self.entries[idx];
                    let w = &entry.lower;
                    if w.len() != len || entry.is_no_suggest || !matches(w) {
                        continue;
                    }
                    let score = self.lm_bits(entry.rank, entry.word_id, w, ctx) - 2.6;
                    let styled = style_candidate(raw_word, &entry.display);
                    let kind = if w == lower && styled == raw_word {
                        TapSuggestionKind::Literal
                    } else {
                        TapSuggestionKind::Correction
                    };
                    push_merged(styled, kind, score, false);
                }
            }
        }

        for c in &default_contractions().list {
            if c.letters.len() != len || !matches(&c.letters) {
                continue;
            }
            let score =
                self.lm_bits(c.rank, self.listed_words.id_of(&c.lower), &c.lower, ctx) - 2.6;
            push_merged(
                style_candidate(raw_word, &c.display),
                TapSuggestionKind::Contraction,
                score,
                false,
            );
        }
    }

    fn score_spatial_neighbors<P>(
        &self,
        raw_word: &str,
        lower: &str,
        tap_points: &[SwipePoint],
        tap_dist_sq: &[f32],
        ctx: &ScoreCtx<'_>,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32),
    {
        let len = lower.len();
        let Some(bucket) = self.by_length.get(len) else {
            return;
        };
        let lb = lower.as_bytes();
        let curated_map = curated_auto_map();
        let contr_table = default_contractions();

        let mut mut_buf = lb.to_vec();
        for pos in 0..len {
            let pt = tap_points[pos];
            let near_keys = ctx.cal.geometry.nearest_key_indices(pt.x, pt.y, 1.65, 5);
            let orig = lb[pos];
            for k_idx in near_keys {
                let sub = b'a' + k_idx as u8;
                if sub == orig {
                    continue;
                }
                mut_buf[pos] = sub;
                let mutated = std::str::from_utf8(&mut_buf).unwrap();
                let curated = curated_map.get(mutated).map(String::as_str).or_else(|| {
                    contr_table
                        .by_letters
                        .get(mutated)
                        .map(|&ci| contr_table.list[ci].display.as_str())
                });
                let Some(cur_disp) = curated else {
                    continue;
                };
                let target_low = cur_disp.to_ascii_lowercase();
                let target_entry = self.entry_of(&target_low);
                let rank = target_entry.map_or(250, |e| e.rank);
                let wid = target_entry.map_or(-1, |e| e.word_id);
                let touch = spatial_cost_for_word(mutated, tap_dist_sq)
                    + 1.4
                    + if cur_disp.contains('\'') { 0.9 } else { 0.0 };
                let uni = self.lm_bits(rank, wid, &target_low, ctx);
                let styled = style_candidate(raw_word, cur_disp);
                let kind = if styled.contains('\'') {
                    TapSuggestionKind::Contraction
                } else {
                    TapSuggestionKind::Correction
                };
                push(styled, kind, touch + uni);
            }
            mut_buf[pos] = orig;
        }

        let geom = &ctx.cal.geometry;
        let max_diffs = if len <= 12 { 2 } else { 1 };
        let radius1_sq = 1.75f32 * 1.75;
        let radius2_sq = 1.6f32 * 1.6;
        let close_sub_sq = 0.55f32 * 0.55;

        for &idx in bucket {
            let entry = &self.entries[idx];
            let wb = entry.lower.as_bytes();
            let mut diffs = 0usize;
            let mut spatial_cost = 0.0f32;
            let mut max_sub_dist_sq = 0.0f32;
            let mut conf_discount = 0.0f32;
            let mut rejected = false;
            for i in 0..len {
                let ch = wb[i];
                if !ch.is_ascii_lowercase() {
                    rejected = true;
                    break;
                }
                let d2 = tap_dist_sq[i * 26 + (ch - b'a') as usize];
                if !geom.same_key(ch, lb[i]) {
                    diffs += 1;
                    if diffs > max_diffs {
                        rejected = true;
                        break;
                    }
                    let radius_limit_sq = if max_diffs == 2 && diffs == 2 {
                        radius2_sq
                    } else {
                        radius1_sq
                    };
                    if d2 > radius_limit_sq {
                        rejected = true;
                        break;
                    }
                    if d2 > max_sub_dist_sq {
                        max_sub_dist_sq = d2;
                    }
                    conf_discount += ctx.personal.substitution_cost_discount(lb[i], ch);
                }
                spatial_cost += 2.6 * d2;
            }
            if rejected {
                continue;
            }
            if diffs == 0 {
                if entry.lower != lower {
                    continue;
                }
                let disp = if entry.lower == "i" {
                    "I".to_string()
                } else {
                    style_candidate(raw_word, &entry.display)
                };
                push(
                    disp,
                    TapSuggestionKind::Literal,
                    spatial_cost + self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx),
                );
            } else {
                let edit_penalty = if diffs == 1 && max_sub_dist_sq <= close_sub_sq {
                    0.55
                } else if diffs == 1 {
                    1.15
                } else {
                    2.75
                };
                let touch = spatial_cost + (edit_penalty - conf_discount).max(0.25);
                let uni = self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx);
                let styled = style_candidate(raw_word, &entry.display);
                let kind = if styled.contains('\'') {
                    TapSuggestionKind::Contraction
                } else {
                    TapSuggestionKind::Correction
                };
                push(styled, kind, touch + uni);
            }
        }
    }

    fn add_unrestricted_osa_candidates<P>(
        &self,
        raw_word: &str,
        lower: &str,
        ctx: &ScoreCtx<'_>,
        tap_dist_sq: Option<&[f32]>,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32),
    {
        let geom = &ctx.cal.geometry;
        let layout = self.layout_keys_for(geom);
        let lower_keys = layout.spell(lower);
        let lb = lower.as_bytes();
        let m = lb.len();
        let m_mask = geom.key_mask(letter_bitmask(lower));
        let mut extra_press_cost = [0.0f32; MAX_SPATIAL_LEN];
        if tap_dist_sq.is_some() {
            fill_extra_press_costs(lb, geom, &mut extra_press_cost);
        }
        let mut typed_key_counts = [0i32; 26];
        for b in lower_keys.bytes() {
            typed_key_counts[(b - b'a') as usize] += 1;
        }
        let min_len = m.saturating_sub(2).max(2);
        let max_len = (m + 2).min(MAX_SPATIAL_LEN);

        for target_len in min_len..=max_len {
            let bucket = &self.by_length[target_len];
            let len_diff = target_len.abs_diff(m);
            let max_a_only: u32 = match target_len as isize - m as isize {
                2 => 0,
                1 => 1,
                _ => 2,
            };
            let max_b_only: u32 = match m as isize - target_len as isize {
                2 => 0,
                1 => 1,
                _ => 2,
            };
            let bucket_masks = &layout.masks[target_len];
            let bucket_keys = &layout.spellings[target_len];
            let min_shared = m.max(target_len).saturating_sub(2);

            for (index, &entry_idx) in bucket.iter().enumerate() {
                let w_mask = bucket_masks[index];
                if (m_mask & !w_mask).count_ones() > max_a_only {
                    continue;
                }
                if (w_mask & !m_mask).count_ones() > max_b_only {
                    continue;
                }
                let w_keys = &bucket_keys[index];
                let mut shared_counts = typed_key_counts;
                let mut shared = 0usize;
                for b in w_keys.bytes() {
                    let slot = &mut shared_counts[(b - b'a') as usize];
                    if *slot > 0 {
                        *slot -= 1;
                        shared += 1;
                    }
                }
                if shared < min_shared {
                    continue;
                }
                let dist = osa_distance_max2_with_keys(&lower_keys, w_keys, None);
                if dist == 0 || dist > 2 {
                    continue;
                }
                let entry = &self.entries[entry_idx];
                let wb = entry.lower.as_bytes();

                let channel_cost: f32;
                if dist == 1 {
                    if target_len == m {
                        let mut diff_pos = 0usize;
                        let mut diffs = 0usize;
                        for i in 0..m {
                            if !geom.same_key(wb[i], lb[i]) {
                                diffs += 1;
                                diff_pos = i;
                            }
                        }
                        if diffs == 1 {
                            if tap_dist_sq.is_some() {
                                continue;
                            }
                            let kd = geom.distance(lb[diff_pos], wb[diff_pos]).min(2.5);
                            let conf = ctx
                                .personal
                                .substitution_cost_discount(lb[diff_pos], wb[diff_pos]);
                            channel_cost = (1.6 + 1.15 * kd * kd - conf).max(0.6);
                        } else {
                            channel_cost = 2.4;
                        }
                    } else if target_len == m + 1 {
                        let mut pos = 0usize;
                        while pos < m && geom.same_key(lb[pos], wb[pos]) {
                            pos += 1;
                        }
                        let ch = wb[pos];
                        let prev_c = if pos > 0 { wb[pos - 1] } else { 0 };
                        let next_c = if pos + 1 < wb.len() { wb[pos + 1] } else { 0 };
                        channel_cost = if (prev_c != 0 && geom.same_key(ch, prev_c))
                            || (next_c != 0 && geom.same_key(ch, next_c))
                        {
                            2.4
                        } else if (prev_c != 0 && geom.distance(ch, prev_c) <= 1.25)
                            || (next_c != 0 && geom.distance(ch, next_c) <= 1.25)
                        {
                            3.0
                        } else {
                            3.9
                        };
                    } else {
                        let mut pos = 0usize;
                        while pos < target_len && geom.same_key(lb[pos], wb[pos]) {
                            pos += 1;
                        }
                        let ch = lb[pos];
                        let prev_c = if pos > 0 { lb[pos - 1] } else { 0 };
                        let next_c = if pos + 1 < m { lb[pos + 1] } else { 0 };
                        channel_cost = if (prev_c != 0 && geom.same_key(ch, prev_c))
                            || (next_c != 0 && geom.same_key(ch, next_c))
                        {
                            2.1
                        } else if (prev_c != 0 && geom.distance(ch, prev_c) <= 1.25)
                            || (next_c != 0 && geom.distance(ch, next_c) <= 1.25)
                        {
                            2.6
                        } else {
                            3.3
                        };
                    }
                } else {
                    let same_set = target_len == m && same_key_counts(lb, wb, geom);
                    let mut smart_cost: Option<f32> = None;
                    if target_len == m && !same_set {
                        let mut diffs = 0usize;
                        let mut p1 = 0usize;
                        let mut p2 = 0usize;
                        for i in 0..m {
                            if !geom.same_key(lb[i], wb[i]) {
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
                        if diffs == 2 && m >= 4 {
                            let d1 = geom.distance(lb[p1], wb[p1]);
                            let d2 = geom.distance(lb[p2], wb[p2]);
                            if d1 <= 1.55 && d2 <= 1.55 {
                                let conf = ctx.personal.substitution_cost_discount(lb[p1], wb[p1])
                                    + ctx.personal.substitution_cost_discount(lb[p2], wb[p2]);
                                smart_cost = Some((2.85 + 0.9 * (d1 + d2) - conf).max(1.8));
                            }
                        }
                    } else if target_len + 1 == m && m >= 4 {
                        let mut best_dup = f32::INFINITY;
                        for del_idx in 0..m {
                            let is_dup = (del_idx > 0
                                && geom.same_key(lb[del_idx], lb[del_idx - 1]))
                                || (del_idx + 1 < m && geom.same_key(lb[del_idx], lb[del_idx + 1]));
                            if !is_dup {
                                continue;
                            }
                            let mut diffs = 0usize;
                            let mut sub_kd = 0.0f32;
                            let mut conf = 0.0f32;
                            let mut wi = 0usize;
                            for i in 0..m {
                                if i == del_idx {
                                    continue;
                                }
                                if !geom.same_key(lb[i], wb[wi]) {
                                    diffs += 1;
                                    if diffs > 1 {
                                        break;
                                    }
                                    sub_kd = geom.distance(lb[i], wb[wi]);
                                    conf = ctx.personal.substitution_cost_discount(lb[i], wb[wi]);
                                }
                                wi += 1;
                            }
                            if diffs == 1 && sub_kd <= 1.55 {
                                let c = (2.8 + 1.0 * sub_kd - conf).max(1.8);
                                if c < best_dup {
                                    best_dup = c;
                                }
                            }
                        }
                        if best_dup.is_finite() {
                            smart_cost = Some(best_dup);
                        }
                    }

                    if smart_cost.is_none() {
                        if !same_set {
                            if m < 5 || target_len < 4 {
                                continue;
                            }
                            if len_diff == 2 && (m < 6 || target_len < 5) {
                                continue;
                            }
                        } else if m < 4 {
                            continue;
                        }
                    }
                    channel_cost = smart_cost.unwrap_or(if same_set {
                        4.6
                    } else if len_diff == 1 {
                        5.7
                    } else {
                        6.3
                    });
                }

                let cost = match tap_dist_sq {
                    Some(dsq) => tap_aligned_edit_cost(lb, wb, dsq, ctx, &extra_press_cost),
                    None => channel_cost,
                };
                let styled = style_candidate(raw_word, &entry.display);
                let kind = if styled.contains('\'') {
                    TapSuggestionKind::Contraction
                } else {
                    TapSuggestionKind::Correction
                };
                push(
                    styled,
                    kind,
                    cost + self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_real_word_neighbors<P>(
        &self,
        raw_word: &str,
        lower: &str,
        known_entry: &LexEntry,
        ctx: &ScoreCtx<'_>,
        allow_same_length: bool,
        lit_floor_score: f32,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32),
    {
        let lb = lower.as_bytes();
        let m = lb.len();
        let known_rank = known_entry.rank;
        if known_rank < REAL_WORD_COMMON_RANK && ctx.prev_id < 0 && ctx.prev_norm.is_none() {
            return;
        }
        let geom = &ctx.cal.geometry;
        let layout = self.layout_keys_for(geom);
        let lower_keys = layout.spell(lower);
        let m_mask = geom.key_mask(letter_bitmask(lower));
        let known_lm = self.lm_bits(known_rank, known_entry.word_id, lower, ctx);
        let min_len = m.saturating_sub(1).max(2);
        let max_len = (m + 1).min(MAX_SPATIAL_LEN);

        for target_len in min_len..=max_len {
            if !allow_same_length && target_len == m {
                continue;
            }
            let bucket = &self.by_length[target_len];
            let max_a_only: u32 = if target_len > m { 1 } else { 2 };
            let max_b_only: u32 = if m > target_len { 1 } else { 2 };
            let bucket_masks = &layout.masks[target_len];
            let bucket_keys = &layout.spellings[target_len];

            for (index, &entry_idx) in bucket.iter().enumerate() {
                let entry = &self.entries[entry_idx];
                if entry.rank > REAL_WORD_COMMON_RANK {
                    break;
                }
                let w_mask = bucket_masks[index];
                if (m_mask & !w_mask).count_ones() > max_a_only {
                    continue;
                }
                if (w_mask & !m_mask).count_ones() > max_b_only {
                    continue;
                }
                if entry.lower == lower {
                    continue;
                }
                if osa_distance_max2_with_keys(&lower_keys, &bucket_keys[index], None) != 1 {
                    continue;
                }
                let cand_lm = self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx);
                let has_prev = ctx.prev_id >= 0 || ctx.prev_norm.is_some();
                let contextually_favored = has_prev && (known_lm - cand_lm) >= 0.85;
                let much_commoner = known_rank >= REAL_WORD_COMMON_RANK
                    && (known_rank >= entry.rank * 8 || contextually_favored);
                if !much_commoner && !(has_prev && (known_lm - cand_lm) >= 1.15) {
                    continue;
                }
                let channel_cost = if target_len == m {
                    let wb = entry.lower.as_bytes();
                    let mut diff_pos = 0usize;
                    let mut diffs = 0usize;
                    for i in 0..m {
                        if !geom.same_key(wb[i], lb[i]) {
                            diffs += 1;
                            diff_pos = i;
                        }
                    }
                    if diffs == 1 {
                        let kd = geom.distance(lb[diff_pos], wb[diff_pos]);
                        if kd > 1.5 && !contextually_favored {
                            continue;
                        }
                        let conf = ctx
                            .personal
                            .substitution_cost_discount(lb[diff_pos], wb[diff_pos]);
                        (1.6 + 0.85 * kd.min(2.0) - conf).max(0.8)
                    } else {
                        2.3
                    }
                } else {
                    2.1
                };
                let raw_score =
                    cand_lm + channel_cost - if contextually_favored { 0.45 } else { 0.0 };
                let final_score = lit_floor_score.max(raw_score);
                push(
                    style_candidate(raw_word, &entry.display),
                    TapSuggestionKind::Correction,
                    final_score,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_missing_apostrophe_and_custom_candidates<P>(
        &self,
        raw_word: &str,
        lower: &str,
        tap_dist_sq: Option<&[f32]>,
        ctx: &ScoreCtx<'_>,
        overlay: &UserOverlay,
        is_mid_sentence_explicit_cap: bool,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32, bool),
    {
        for ap in 1..lower.len() {
            let with_ap = format!("{}'{}", &lower[..ap], &lower[ap..]);
            if let Some(entry) = self.entry_of(&with_ap) {
                push(
                    style_candidate(raw_word, &entry.display),
                    TapSuggestionKind::Contraction,
                    MISSED_APOSTROPHE_COST + self.lm_bits(entry.rank, entry.word_id, &with_ap, ctx),
                    false,
                );
            }
        }

        let geom = &ctx.cal.geometry;
        if (2..=10).contains(&lower.len()) {
            let lb = lower.as_bytes();
            for spec in &default_contractions().list {
                let stripped = &spec.letters;
                if stripped.len().abs_diff(lower.len()) > 1 {
                    continue;
                }
                let key_edits = osa_distance_max2_with_keys(lower, stripped, Some(geom));
                if key_edits == 0 && stripped != lower {
                    let target_low = &spec.lower;
                    let te = self.entry_of(target_low);
                    push(
                        style_candidate(raw_word, &spec.display),
                        TapSuggestionKind::Contraction,
                        MISSED_APOSTROPHE_COST
                            + self.lm_bits(
                                te.map_or(spec.rank, |e| e.rank),
                                te.map_or(-1, |e| e.word_id),
                                target_low,
                                ctx,
                            ),
                        false,
                    );
                } else if key_edits == 1 {
                    let target_low = &spec.lower;
                    let te = self.entry_of(target_low);
                    let rank = te.map_or(spec.rank, |e| e.rank);
                    let wid = te.map_or(-1, |e| e.word_id);
                    let sb = stripped.as_bytes();
                    let channel_cost = if lb.len() == sb.len() {
                        let mut diffs = 0usize;
                        let mut diff_pos = 0usize;
                        for i in 0..lb.len() {
                            if !geom.same_key(lb[i], sb[i]) {
                                diffs += 1;
                                diff_pos = i;
                            }
                        }
                        if diffs == 1 {
                            let kd = geom.distance(lb[diff_pos], sb[diff_pos]);
                            let conf = ctx
                                .personal
                                .substitution_cost_discount(lb[diff_pos], sb[diff_pos]);
                            if let Some(dsq) = tap_dist_sq {
                                let mut read_b = lb.to_vec();
                                read_b[diff_pos] = sb[diff_pos];
                                let read_s = std::str::from_utf8(&read_b).unwrap();
                                let spatial_sum = spatial_cost_for_word(read_s, dsq);
                                let far_extra = if kd > 1.55 { 1.50 } else { 0.0 };
                                (spatial_sum + 1.25 + far_extra - conf).max(1.1)
                            } else {
                                (1.25 + 0.95 * kd * kd - conf).max(1.2)
                            }
                        } else {
                            2.45 + if tap_dist_sq.is_some() { 0.6 } else { 0.0 }
                        }
                    } else {
                        3.10 + if tap_dist_sq.is_some() { 0.7 } else { 0.0 }
                    };
                    push(
                        style_candidate(raw_word, &spec.display),
                        TapSuggestionKind::Contraction,
                        channel_cost + self.lm_bits(rank, wid, target_low, ctx),
                        false,
                    );
                }
            }
        }

        for (c_low, c_disp) in &overlay.custom_order {
            if c_low == lower || c_low.len() > MAX_SPATIAL_LEN {
                continue;
            }
            let d = osa_distance_max2_with_keys(lower, c_low, Some(geom));
            if d == 1 || d == 2 {
                let touch = if d == 1 { 2.2 } else { 5.0 };
                push(
                    style_candidate(raw_word, c_disp),
                    TapSuggestionKind::Correction,
                    touch + self.saved_word_bits(c_low, ctx),
                    false,
                );
            }
        }

        for (c_letters, c_disp) in &overlay.contact_letters_to_display {
            if c_letters == lower || c_letters.len() > MAX_SPATIAL_LEN {
                continue;
            }
            let lex = self.entry_of(c_letters);
            if !is_mid_sentence_explicit_cap && lex.map_or(false, |e| !e.is_person_name) {
                continue;
            }
            let d = osa_distance_max2_with_keys(lower, c_letters, Some(geom));
            if d == 1 || d == 2 {
                let touch = if d == 1 { 2.2 } else { 5.2 };
                let cost = touch + self.lm_bits(CONTACT_NAME_RANK, -1, c_letters, ctx);
                push(
                    style_candidate(raw_word, c_disp),
                    TapSuggestionKind::Correction,
                    cost,
                    true,
                );
            }
        }
    }

    fn add_correlated_drift_candidates<P>(
        &self,
        raw_word: &str,
        lower: &str,
        tap_points: Option<&[SwipePoint]>,
        ctx: &ScoreCtx<'_>,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32),
    {
        let lb = lower.as_bytes();
        let len = lb.len();
        let Some(bucket) = self.by_length.get(len) else {
            return;
        };
        let kx = &ctx.cal.key_x;
        let ky = &ctx.cal.key_y;
        let key_width = ctx.cal.geometry.key_width;
        let mut tx = [0.0f32; 16];
        let mut ty = [0.0f32; 16];
        for i in 0..len {
            if let Some(pt) = tap_points.map(|pts| pts[i]) {
                tx[i] = pt.x;
                ty[i] = pt.y;
            } else {
                let idx = (lb[i] - b'a') as usize;
                tx[i] = kx[idx];
                ty[i] = ky[idx];
            }
        }
        let max_diffs = (len / 2).max(3).min(4);
        let mut dx_arr = [0.0f32; 16];
        let mut dy_arr = [0.0f32; 16];

        for &entry_idx in bucket {
            let entry = &self.entries[entry_idx];
            if entry.rank > 15_000 {
                break;
            }
            let wb = entry.lower.as_bytes();
            let mut diffs = 0usize;
            let mut sum_dx = 0.0f32;
            let mut sum_dy = 0.0f32;
            let mut conf_discount = 0.0f32;
            let mut rejected = false;
            for i in 0..len {
                let c = wb[i];
                if !c.is_ascii_lowercase() {
                    rejected = true;
                    break;
                }
                let idx = (c - b'a') as usize;
                let dx = (tx[i] - kx[idx]) / key_width;
                let dy = ty[i] - ky[idx];
                if !ctx.cal.geometry.same_key(c, lb[i]) {
                    diffs += 1;
                    if diffs > max_diffs || dx * dx + dy * dy > 5.06 {
                        rejected = true;
                        break;
                    }
                    conf_discount += ctx.personal.substitution_cost_discount(lb[i], c);
                }
                dx_arr[i] = dx;
                dy_arr[i] = dy;
                sum_dx += dx;
                sum_dy += dy;
            }
            if rejected || diffs < 2 {
                continue;
            }
            let mean_dx = (sum_dx / len as f32).clamp(-0.85, 0.85);
            let mean_dy = (sum_dy / len as f32).clamp(-0.85, 0.85);
            let mut resid_sum_sq = 0.0f32;
            let mut raw_sum_sq = 0.0f32;
            let mut max_resid_sq = 0.0f32;
            for i in 0..len {
                let rdx = dx_arr[i] - mean_dx;
                let rdy = dy_arr[i] - mean_dy;
                let r2 = rdx * rdx + rdy * rdy;
                resid_sum_sq += r2;
                raw_sum_sq += dx_arr[i] * dx_arr[i] + dy_arr[i] * dy_arr[i];
                if r2 > max_resid_sq {
                    max_resid_sq = r2;
                }
            }
            if max_resid_sq > 2.25 || (resid_sum_sq / len as f32) > 0.72 {
                continue;
            }
            let drift_penalty = 1.6 * (mean_dx * mean_dx + mean_dy * mean_dy);
            let effective_spatial = raw_sum_sq.min(resid_sum_sq + drift_penalty);
            let touch =
                (2.1 + 1.85 * effective_spatial + 0.45 * diffs as f32 - conf_discount).max(1.2);
            let score = touch + self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx);
            push(
                style_candidate(raw_word, &entry.display),
                TapSuggestionKind::Correction,
                score,
            );
        }
    }

    fn fuzzy_words(
        &self,
        raw: &str,
        max_rank: i32,
        limit: usize,
        layout: &LayoutKeys,
    ) -> Vec<(usize, f32)> {
        let geom = &layout.geometry;
        if raw.is_empty() || limit == 0 {
            return Vec::new();
        }
        if raw.len() == 1 {
            return ["a", "i"].into_iter()
                .filter(|s| geom.same_key(s.as_bytes()[0], raw.as_bytes()[0]))
                .filter_map(|s| self.entry_by_lower.get(s).map(|&idx| (idx, 0.0)))
                .collect();
        }
        // A literal dictionary hit does not exhaust the words on these keys.
        if geom.has_merged_keys {
            let exact: Vec<_> = layout.by_spelling.get(&layout.spell(raw)).into_iter().flatten()
                .map(|&idx| (idx, &self.entries[idx]))
                .take_while(|(_, e)| e.rank <= max_rank || (raw.len() >= 3 && e.rank <= EXACT_SPLIT_MAX_RANK))
                .filter(|(_, e)| !e.is_no_suggest && !e.exact_only)
                .map(|(idx, _)| (idx, 0.0))
                .collect();
            if !exact.is_empty() {
                return exact;
            }
        }
        let contr = default_contractions();
        if let Some(&ci) = contr.by_letters.get(raw) {
            let spec = &contr.list[ci];
            if skip_stripped_set().contains(raw) && spec.rank <= max_rank {
                if let Some(&idx) = self.entry_by_lower.get(&spec.lower) {
                    return vec![(idx, 0.15)];
                }
            }
        }
        if let Some(&idx) = self.entry_by_lower.get(raw) {
            let e = &self.entries[idx];
            if !e.is_no_suggest
                && !e.exact_only
                && (e.rank <= max_rank || (raw.len() >= 3 && e.rank <= EXACT_SPLIT_MAX_RANK))
            {
                return vec![(idx, 0.0)];
            }
        }
        if raw.len() < 2 {
            return Vec::new();
        }
        let Some(bucket) = self.by_length.get(raw.len()) else {
            return Vec::new();
        };
        let rb = raw.as_bytes();
        let mut out: Vec<(usize, f32, f32)> = Vec::with_capacity(limit + 1);
        for &idx in bucket {
            let cand = &self.entries[idx];
            if cand.rank > max_rank {
                break;
            }
            if cand.is_no_suggest || cand.exact_only {
                continue;
            }
            let wb = cand.lower.as_bytes();
            let mut diffs = 0usize;
            let mut pos1 = 0usize;
            let mut pos2 = 0usize;
            for k in 0..wb.len() {
                if !geom.same_key(wb[k], rb[k]) {
                    diffs += 1;
                    if diffs == 1 {
                        pos1 = k;
                    } else if diffs == 2 {
                        pos2 = k;
                    } else {
                        break;
                    }
                }
            }
            let edit_cost = if diffs == 1 {
                let kd = geom.distance(rb[pos1], wb[pos1]);
                if kd > 1.45 {
                    continue;
                }
                0.95 + 0.75 * kd
            } else if diffs == 2 && pos2 == pos1 + 1 && geom.same_key(rb[pos1], wb[pos2]) && geom.same_key(rb[pos2], wb[pos1])
            {
                1.35
            } else {
                continue;
            };
            let sort_score =
                edit_cost + (((cand.rank + 10) as f64).ln() / std::f64::consts::LN_2) as f32 * 0.28;
            if out.len() < limit || sort_score < out.last().unwrap().2 {
                let mut ins = out.len();
                while ins > 0 && sort_score < out[ins - 1].2 {
                    ins -= 1;
                }
                out.insert(ins, (idx, edit_cost, sort_score));
                if out.len() > limit {
                    out.pop();
                }
            }
        }
        out.into_iter().map(|(i, c, _)| (i, c)).collect()
    }

    fn best_fuzzy_prefix_word(
        &self,
        raw_prefix: &str,
        max_rank: i32,
        geom: &KeyGeometry,
    ) -> Option<(usize, f32)> {
        if !(2..=8).contains(&raw_prefix.len()) {
            return None;
        }
        let mut best_entry: Option<usize> = None;
        let mut best_cost = f32::INFINITY;
        let mut scan_prefix = |pref: &str, sub_penalty: f32| {
            let pb = pref.as_bytes();
            if pb.len() < 2 || !pb[0].is_ascii_lowercase() || !pb[1].is_ascii_lowercase() {
                return;
            }
            let bucket =
                &self.by_first_two_letters[(pb[0] - b'a') as usize * 26 + (pb[1] - b'a') as usize];
            for &idx in bucket {
                let cand = &self.entries[idx];
                if cand.rank > max_rank {
                    break;
                }
                if cand.lower.len() < pref.len() || !cand.lower.starts_with(pref) {
                    continue;
                }
                let extra_len = (cand.lower.len() - pref.len()).min(4) as f32;
                let cost = sub_penalty
                    + 0.35 * extra_len
                    + (((cand.rank + 10) as f64).ln() / std::f64::consts::LN_2) as f32 * 0.28;
                if cost < best_cost {
                    best_cost = cost;
                    best_entry = Some(idx);
                }
                break;
            }
        };
        scan_prefix(raw_prefix, 0.2);
        let mut chars = raw_prefix.as_bytes().to_vec();
        for pos in 0..chars.len() {
            let orig = chars[pos];
            if !orig.is_ascii_lowercase() {
                continue;
            }
            let orig_idx = (orig - b'a') as usize;
            let near = geom.nearest_key_indices(geom.key_x(orig_idx), geom.key_y(orig_idx), 1.4, 6);
            for k_idx in near {
                let sub = b'a' + k_idx as u8;
                if sub == orig {
                    continue;
                }
                chars[pos] = sub;
                let kd = geom.distance(orig, sub);
                scan_prefix(std::str::from_utf8(&chars).unwrap(), 1.45 + 0.7 * kd);
            }
            chars[pos] = orig;
        }
        best_entry.map(|idx| (idx, best_cost))
    }

    fn add_multi_word_chain_splits<P>(
        &self,
        raw_word: &str,
        lower: &str,
        tap_points: Option<&[SwipePoint]>,
        ctx: &ScoreCtx<'_>,
        push: &mut P,
    ) -> Vec<(String, f32)>
    where
        P: FnMut(String, TapSuggestionKind, f32),
    {
        #[derive(Clone)]
        struct BeamState {
            pos: usize,
            words: Vec<usize>,
            cost: f32,
            fuzzy_count: usize,
        }
        let len = lower.len();
        let lb = lower.as_bytes();
        let geom = &ctx.cal.geometry;
        let layout = self.layout_keys_for(geom);
        let mut beam = vec![BeamState {
            pos: 0,
            words: Vec::new(),
            cost: 0.0,
            fuzzy_count: 0,
        }];
        let mut finished: Vec<BeamState> = Vec::with_capacity(8);
        let mut unfinished: Vec<BeamState> = Vec::with_capacity(8);

        for step in 0..4usize {
            let mut next_beam: Vec<BeamState> = Vec::with_capacity(24);
            for st in &beam {
                let pos = st.pos;
                if pos >= len {
                    continue;
                }
                let remaining = len - pos;
                let last_word = st.words.last().map(|&idx| &self.entries[idx]);
                let max_seg_len = remaining.min(9);
                for seg_len in 1..=max_seg_len {
                    let end_pos = pos + seg_len;
                    let seg = &lower[pos..end_pos];
                    if end_pos == len {
                        if let Some((entry_idx, edit_cost)) =
                            self.fuzzy_words(seg, 3_000, 1, &layout).into_iter().next()
                        {
                            if !st.words.is_empty() {
                                let next_fuzzy =
                                    st.fuzzy_count + if edit_cost > 0.2 { 1 } else { 0 };
                                if next_fuzzy <= 2 {
                                    let entry = &self.entries[entry_idx];
                                    let lm = self.chain_word_bits(entry, last_word, ctx);
                                    let mut words = st.words.clone();
                                    words.push(entry_idx);
                                    finished.push(BeamState {
                                        pos: end_pos,
                                        words,
                                        cost: st.cost + edit_cost + lm,
                                        fuzzy_count: next_fuzzy,
                                    });
                                }
                            }
                        } else if st.words.len() >= 2 && (3..=6).contains(&seg_len) {
                            if let Some((entry_idx, edit_cost)) =
                                self.best_fuzzy_prefix_word(seg, 1_200, geom)
                            {
                                let next_fuzzy =
                                    st.fuzzy_count + if edit_cost > 0.3 { 1 } else { 0 };
                                if next_fuzzy <= 2 {
                                    let entry = &self.entries[entry_idx];
                                    let lm = self.chain_word_bits(entry, last_word, ctx);
                                    let mut words = st.words.clone();
                                    words.push(entry_idx);
                                    unfinished.push(BeamState {
                                        pos: end_pos,
                                        words,
                                        cost: st.cost + edit_cost + lm + 0.9,
                                        fuzzy_count: next_fuzzy,
                                    });
                                }
                            }
                        }
                        continue;
                    }
                    if step >= 3 {
                        continue;
                    }
                    let matched = self.fuzzy_words(seg, 2_000, 1, &layout).into_iter().next();
                    let Some((entry_idx, edit_cost)) = matched else {
                        continue;
                    };
                    let next_fuzzy = st.fuzzy_count + if edit_cost > 0.2 { 1 } else { 0 };
                    if next_fuzzy > 2 {
                        continue;
                    }
                    let entry = &self.entries[entry_idx];
                    let lm = self.chain_word_bits(entry, last_word, ctx);

                    let boundary_char = lb[end_pos];
                    if geom.is_space_neighbor(boundary_char) && end_pos + 1 < len {
                        let ev = missed_space_evidence(
                            boundary_char,
                            tap_points.map(|pts| pts[end_pos]),
                            ctx.cal,
                        );
                        let mut words = st.words.clone();
                        words.push(entry_idx);
                        next_beam.push(BeamState {
                            pos: end_pos + 1,
                            words,
                            cost: st.cost + edit_cost + lm + 0.85 + ev.cost(),
                            fuzzy_count: next_fuzzy,
                        });
                    }
                    if edit_cost <= 0.2 && entry.rank <= 1_500 {
                        let mut words = st.words.clone();
                        words.push(entry_idx);
                        next_beam.push(BeamState {
                            pos: end_pos,
                            words,
                            cost: st.cost + edit_cost + lm + 1.85,
                            fuzzy_count: next_fuzzy,
                        });
                    }
                }
            }
            if next_beam.is_empty() {
                break;
            }
            next_beam.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            next_beam.truncate(10);
            beam = next_beam;
        }

        let format_chains = |mut chains: Vec<BeamState>| -> Vec<(String, f32)> {
            chains.retain(|st| st.words.len() >= 3);
            chains.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            chains.truncate(3);
            chains
                .into_iter()
                .map(|st| {
                    let phrase = st
                        .words
                        .iter()
                        .map(|&idx| self.split_display(&self.entries[idx], ctx))
                        .collect::<Vec<_>>()
                        .join(" ");
                    (style_candidate(raw_word, &phrase), 4.1 + st.cost)
                })
                .collect()
        };

        for (phrase, sc) in format_chains(finished) {
            push(phrase, TapSuggestionKind::Split, sc);
        }
        format_chains(unfinished)
    }

    fn add_space_splits<P>(
        &self,
        raw_word: &str,
        lower: &str,
        tap_points: Option<&[SwipePoint]>,
        tap_dist_sq: Option<&[f32]>,
        ctx: &ScoreCtx<'_>,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32, bool),
    {
        let lb = lower.as_bytes();
        let geom = &ctx.cal.geometry;
        let layout = self.layout_keys_for(geom);
        let split_spatial_cost = |left_low: &str, right_low: &str, right_start: usize| -> f32 {
            let Some(dsq) = tap_dist_sq else {
                return 0.0;
            };
            let mut sum = 0.0f32;
            let l_bytes = left_low.as_bytes();
            let l_len = l_bytes.len().min(right_start);
            for k in 0..l_len {
                if l_bytes[k].is_ascii_lowercase() {
                    sum += 2.6 * dsq[k * 26 + (l_bytes[k] - b'a') as usize];
                }
            }
            let r_bytes = right_low.as_bytes();
            let r_max = r_bytes.len().min(lower.len() - right_start);
            for k in 0..r_max {
                if r_bytes[k].is_ascii_lowercase() {
                    sum += 2.6 * dsq[(right_start + k) * 26 + (r_bytes[k] - b'a') as usize];
                }
            }
            sum
        };

        for i in 1..lower.len() {
            let left_matches = self.fuzzy_words(&lower[..i], 3_500, 2, &layout);
            if left_matches.is_empty() {
                continue;
            }
            let right_matches = self.fuzzy_words(&lower[i..], 3_500, 3, &layout);
            if right_matches.is_empty() {
                continue;
            }
            let allow_both_fuzzy = i >= 4 && (lower.len() - i) >= 4;
            for &(l_idx, left_edit) in &left_matches {
                let left = &self.entries[l_idx];
                for &(r_idx, right_edit) in &right_matches {
                    if left_edit > 0.2 && right_edit > 0.2 && !allow_both_fuzzy {
                        continue;
                    }
                    let right = &self.entries[r_idx];
                    if (left.lower.len() == 1 && right.rank > 2_500)
                        || (right.lower.len() == 1 && left.rank > 2_500)
                    {
                        continue;
                    }
                    let pair_cost = self.pair_phrase_score(left, right, ctx);
                    let phrase = format!(
                        "{} {}",
                        self.split_display(left, ctx),
                        self.split_display(right, ctx)
                    );
                    let edit_extra = left_edit + right_edit;
                    let has_fuzzy = edit_extra > 0.2;
                    let both_fuzzy = left_edit > 0.2 && right_edit > 0.2;
                    let has_bigram = (left.word_id >= 0
                        && right.word_id >= 0
                        && self
                            .listed_words
                            .pairs
                            .lookup_half_bits(left.word_id, right.word_id)
                            > 0)
                        || ctx.personal.bigram_boost_bits(Some(&left.lower), &right.lower) > 0.0;
                    let fuzzy_overhead = if has_fuzzy { 1.0 } else { 0.0 };
                    let ungram_fuzzy = if has_fuzzy && !has_bigram { 1.35 } else { 0.0 };
                    let rare_ungram = if !has_bigram && left.rank.max(right.rank) > 12_000 {
                        2.2
                    } else {
                        0.0
                    };
                    let spatial = split_spatial_cost(&left.lower, &right.lower, i);
                    let touch = 3.6
                        + spatial
                        + fuzzy_overhead
                        + edit_extra
                        + if both_fuzzy { 0.5 } else { 0.0 };
                    push(
                        style_candidate(raw_word, &phrase),
                        TapSuggestionKind::Split,
                        touch + ungram_fuzzy + rare_ungram + pair_cost,
                        !has_fuzzy,
                    );
                }
            }
        }

        for i in 1..(lower.len() - 1) {
            let mid = lb[i];
            if !geom.is_space_neighbor(mid) {
                continue;
            }
            let left_matches = self.fuzzy_words(&lower[..i], 3_000, 2, &layout);
            if left_matches.is_empty() {
                continue;
            }
            let right_matches = self.fuzzy_words(&lower[i + 1..], 3_000, 3, &layout);
            if right_matches.is_empty() {
                continue;
            }
            let ev = missed_space_evidence(mid, tap_points.map(|pts| pts[i]), ctx.cal);
            for &(l_idx, left_edit) in &left_matches {
                let left = &self.entries[l_idx];
                for &(r_idx, right_edit) in &right_matches {
                    if left_edit > 0.2 && right_edit > 0.2 {
                        continue;
                    }
                    let right = &self.entries[r_idx];
                    if (left.lower.len() == 1 && right.rank > 2_500)
                        || (right.lower.len() == 1 && left.rank > 2_500)
                    {
                        continue;
                    }
                    let pair_cost = self.pair_phrase_score(left, right, ctx);
                    let phrase = format!(
                        "{} {}",
                        self.split_display(left, ctx),
                        self.split_display(right, ctx)
                    );
                    let edit_extra = left_edit + right_edit;
                    let has_fuzzy = edit_extra > 0.2;
                    let has_bigram = (left.word_id >= 0
                        && right.word_id >= 0
                        && self
                            .listed_words
                            .pairs
                            .lookup_half_bits(left.word_id, right.word_id)
                            > 0)
                        || ctx.personal.bigram_boost_bits(Some(&left.lower), &right.lower) > 0.0;
                    let fuzzy_overhead = if has_fuzzy { 1.0 } else { 0.0 };
                    let ungram_fuzzy = if has_fuzzy && !has_bigram { 1.35 } else { 0.0 };
                    let ungram_neighbor = if !has_bigram && !ev.is_low { 1.45 } else { 0.0 };
                    let rare_ungram = if !has_bigram && left.rank.max(right.rank) > 12_000 {
                        2.2
                    } else {
                        0.0
                    };
                    let spatial = split_spatial_cost(&left.lower, &right.lower, i + 1);
                    let touch = 3.8 + spatial + ev.cost() + fuzzy_overhead + edit_extra;
                    push(
                        style_candidate(raw_word, &phrase),
                        TapSuggestionKind::Split,
                        touch + ungram_fuzzy + ungram_neighbor + rare_ungram + pair_cost,
                        !has_fuzzy,
                    );
                }
            }
        }
    }

    /// Computes exact prefix continuation count and 1-edit-protected next-key bitmasks from the
    /// shared physical-key prefix trie plus active personal/custom/contact words.
    fn compute_continuation(
        &self,
        lower: &str,
        typed: &TypedLetters,
        geom: &Arc<KeyGeometry>,
        overlay: &UserOverlay,
        model: &PersonalTypingModel,
    ) -> ContinuationAdvice {
        let layout = self.layout_keys_for(geom);
        let trie = &layout.prefix_trie;
        let all = trie.all_letter_keys;
        let l = lower.len();
        let prefix_keys: Vec<u8> = lower.bytes().map(|b| geom.key_index_of(b) as u8).collect();

        let mut seen_exact: HashSet<&str> = HashSet::with_capacity(8);
        let mut exact_keys = 0u32;

        if let Some(node) = trie.walk_keys(&prefix_keys) {
            let mut base_hits: Vec<(u32, u8)> = Vec::with_capacity(6);
            trie.collect_longer_terms(node, &self.entries, 6, &mut base_hits, &|entry| {
                !overlay.ignored_lower.contains(&entry.lower)
                    && (!typed.has_chosen || typed.reads(&entry.lower, lower, 0))
            });
            for (ti, next_key) in base_hits {
                let w = self.entries[ti as usize].lower.as_str();
                if seen_exact.insert(w) {
                    exact_keys |= 1u32 << next_key;
                    if seen_exact.len() >= 6 {
                        break;
                    }
                }
            }
        }

        if seen_exact.len() < 6 {
            let personal_iter = overlay
                .custom_lower_to_display
                .keys()
                .chain(model.learned_words.iter())
                .chain(overlay.contact_lower_to_display.keys());
            for w in personal_iter {
                if w.len() <= l
                    || overlay.ignored_lower.contains(w)
                    || !w.bytes().all(|b| b.is_ascii_lowercase())
                {
                    continue;
                }
                if typed.reads(w, lower, 0) && seen_exact.insert(w.as_str()) {
                    exact_keys |= 1u32 << geom.key_index_of(w.as_bytes()[l]);
                    if seen_exact.len() >= 6 {
                        break;
                    }
                }
            }
        }

        let exact_longer_count = seen_exact.len() as u32;
        if exact_longer_count == 0 || exact_longer_count >= 6 {
            return ContinuationAdvice {
                exact_longer_count,
                exact_keys,
                possible_keys: all,
                all_letter_keys: all,
            };
        }

        let mut possible_keys = exact_keys;
        trie.protect_one_edit_next_keys(&prefix_keys, &typed.chosen, &mut possible_keys);

        if possible_keys != all {
            let personal_iter = overlay
                .custom_lower_to_display
                .keys()
                .chain(model.learned_words.iter())
                .chain(overlay.contact_lower_to_display.keys());
            for w in personal_iter {
                if w.len() < l
                    || overlay.ignored_lower.contains(w)
                    || !w.bytes().all(|b| b.is_ascii_lowercase())
                {
                    continue;
                }
                let wb = w.as_bytes();
                for pl in (l.saturating_sub(1))..=(l + 1) {
                    if w.len() > pl && osa_distance_max2_with_keys(&w[..pl], lower, Some(geom)) <= 1 {
                        possible_keys |= 1u32 << geom.key_index_of(wb[pl]);
                        if possible_keys == all {
                            break;
                        }
                    }
                }
                if possible_keys == all {
                    break;
                }
            }
        }

        ContinuationAdvice {
            exact_longer_count,
            exact_keys,
            possible_keys,
            all_letter_keys: all,
        }
    }

    /// Manual-only recovery for long unknown runs (`len >= 6`):
    /// 1) 2-word splits where one half matches exact physical keys and the other has 1 missing/extra letter (OSA == 1).
    /// 2) Unfinished-tail splits where `0..i` is an exact word and `i..n` is a strict prefix of a real longer word.
    fn add_varlen_and_tail_splits<P>(
        &self,
        raw_word: &str,
        lower: &str,
        typed: &TypedLetters,
        ctx: &ScoreCtx<'_>,
        push_chip: &mut P,
    ) where
        P: FnMut(String, f32),
    {
        let n = lower.len();
        if n < 6 {
            return;
        }
        let geom = &ctx.cal.geometry;
        let layout = self.layout_keys_for(geom);
        let trie = &layout.prefix_trie;

        let exact_slice = |slice: &str, from: usize, max_rank: i32| -> Vec<usize> {
            let mut out = Vec::new();
            if geom.has_merged_keys {
                if let Some(bucket) = layout.by_spelling.get(&layout.spell(slice)) {
                    for &idx in bucket {
                        let e = &self.entries[idx];
                        if e.rank > max_rank {
                            break;
                        }
                        if e.is_no_suggest || e.exact_only {
                            continue;
                        }
                        if typed.has_chosen {
                            let wb = e.lower.as_bytes();
                            let sb = slice.as_bytes();
                            if (0..slice.len()).any(|k| typed.chosen[from + k] && wb[k] != sb[k]) {
                                continue;
                            }
                        }
                        out.push(idx);
                        if out.len() >= 2 {
                            break;
                        }
                    }
                }
            } else if let Some(&idx) = self.entry_by_lower.get(slice) {
                let e = &self.entries[idx];
                if !e.is_no_suggest && !e.exact_only && e.rank <= max_rank {
                    out.push(idx);
                }
            }
            out
        };

        for i in 2..=(n - 2) {
            let left_exact = exact_slice(&lower[..i], 0, 6_000);
            let right_exact = exact_slice(&lower[i..], i, 6_000);

            // 1a. Exact left + variable-length OSA==1 right (len >= 4)
            if !left_exact.is_empty() && n - i >= 4 {
                let r_var = trie.varlen_osa1_matches(
                    &lower[i..],
                    &typed.chosen[i..],
                    &self.entries,
                    geom,
                    4_000,
                    2,
                );
                for &l_idx in &left_exact {
                    let left = &self.entries[l_idx];
                    for &(r_idx, r_edit) in &r_var {
                        let right = &self.entries[r_idx];
                        let phrase = format!(
                            "{} {}",
                            self.split_display(left, ctx),
                            self.split_display(right, ctx)
                        );
                        let sc = 4.6 + r_edit + self.pair_phrase_score(left, right, ctx);
                        push_chip(style_candidate(raw_word, &phrase), sc);
                    }
                }
            }

            // 1b. Variable-length OSA==1 left (len >= 4) + exact right
            if !right_exact.is_empty() && i >= 4 {
                let l_var = trie.varlen_osa1_matches(
                    &lower[..i],
                    &typed.chosen[..i],
                    &self.entries,
                    geom,
                    4_000,
                    2,
                );
                for &(l_idx, l_edit) in &l_var {
                    let left = &self.entries[l_idx];
                    for &r_idx in &right_exact {
                        let right = &self.entries[r_idx];
                        let phrase = format!(
                            "{} {}",
                            self.split_display(left, ctx),
                            self.split_display(right, ctx)
                        );
                        let sc = 4.6 + l_edit + self.pair_phrase_score(left, right, ctx);
                        push_chip(style_candidate(raw_word, &phrase), sc);
                    }
                }
            }

            // 2. Exact left + unfinished tail prefix (`len >= 2`) with real longer completion
            if !left_exact.is_empty() && n - i >= 2 {
                let tail = &lower[i..];
                let tail_keys: Vec<u8> = tail.bytes().map(|b| geom.key_index_of(b) as u8).collect();
                if let Some(u) = trie.walk_keys(&tail_keys) {
                    let nd = &trie.nodes[u as usize];
                    if nd.longer_count > 0 {
                        for &r_u32 in &nd.best_longer {
                            if r_u32 == u32::MAX {
                                break;
                            }
                            let right = &self.entries[r_u32 as usize];
                            if right.rank > 6_000 {
                                continue;
                            }
                            if typed.has_chosen {
                                let wb = right.lower.as_bytes();
                                let tb = tail.as_bytes();
                                if (0..tail.len()).any(|k| typed.chosen[i + k] && wb[k] != tb[k]) {
                                    continue;
                                }
                            }
                            let extra_len = right.lower.len().saturating_sub(tail.len()).min(6) as f32;
                            for &l_idx in &left_exact {
                                let left = &self.entries[l_idx];
                                let phrase = format!(
                                    "{} {}",
                                    self.split_display(left, ctx),
                                    self.split_display(right, ctx)
                                );
                                let sc = 4.5 + 0.35 * extra_len + self.pair_phrase_score(left, right, ctx);
                                push_chip(style_candidate(raw_word, &phrase), sc);
                            }
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_prefix_matches<P>(
        &self,
        raw_word: &str,
        lower: &str,
        prefix: &str,
        extra_penalty: f32,
        max_rank: i32,
        ctx: &ScoreCtx<'_>,
        hits: &mut usize,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32, bool),
    {
        let pb = prefix.as_bytes();
        let p_len = pb.len();
        if p_len == 0 || !pb[0].is_ascii_lowercase() {
            return;
        }
        let first_idx = (pb[0] - b'a') as usize;
        if p_len == 1 {
            let bucket = &self.by_first_letter[first_idx];
            let limit = bucket.len().min(500);
            for &idx in &bucket[..limit] {
                let entry = &self.entries[idx];
                if entry.rank > max_rank {
                    break;
                }
                if entry.lower == lower {
                    continue;
                }
                let extra_len = entry.lower.len().saturating_sub(1).max(1) as f32;
                let cache_bonus = if ctx.seen_words.contains(&entry.lower) {
                    CONTEXT_CACHE_BONUS
                } else {
                    0.0
                };
                let score = self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx)
                    + 0.22 * extra_len
                    + 1.6
                    + extra_penalty
                    - cache_bonus;
                push(
                    style_candidate(raw_word, &entry.display),
                    TapSuggestionKind::Completion,
                    score,
                    false,
                );
                *hits += 1;
            }
            return;
        }
        if pb[1].is_ascii_lowercase() {
            let bucket = &self.by_first_two_letters[first_idx * 26 + (pb[1] - b'a') as usize];
            if p_len == 2 {
                let limit = bucket.len().min(120);
                for &idx in &bucket[..limit] {
                    let entry = &self.entries[idx];
                    if entry.rank > max_rank {
                        break;
                    }
                    if entry.lower == lower {
                        continue;
                    }
                    let extra_len = entry.lower.len().saturating_sub(2).max(1) as f32;
                    let cache_bonus = if ctx.seen_words.contains(&entry.lower) {
                        CONTEXT_CACHE_BONUS
                    } else {
                        0.0
                    };
                    let score = self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx)
                        + 0.22 * extra_len
                        + 1.6
                        + extra_penalty
                        - cache_bonus;
                    push(
                        style_candidate(raw_word, &entry.display),
                        TapSuggestionKind::Completion,
                        score,
                        false,
                    );
                    *hits += 1;
                }
                return;
            }
            let third = pb[2];
            let mut matched = 0usize;
            for &idx in bucket {
                let entry = &self.entries[idx];
                if entry.rank > max_rank {
                    break;
                }
                let wb = entry.lower.as_bytes();
                if wb.len() < p_len || wb[2] != third || !entry.lower.starts_with(prefix) {
                    continue;
                }
                matched += 1;
                if entry.lower != lower {
                    let extra_len = entry.lower.len().saturating_sub(p_len).max(1) as f32;
                    let cache_bonus = if ctx.seen_words.contains(&entry.lower) {
                        CONTEXT_CACHE_BONUS
                    } else {
                        0.0
                    };
                    let score = self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx)
                        + 0.22 * extra_len
                        + 1.6
                        + extra_penalty
                        - cache_bonus;
                    push(
                        style_candidate(raw_word, &entry.display),
                        TapSuggestionKind::Completion,
                        score,
                        false,
                    );
                    *hits += 1;
                }
                if matched >= 120 {
                    break;
                }
            }
            return;
        }
        let bucket = &self.by_first_letter[first_idx];
        let mut matched = 0usize;
        for &idx in bucket {
            let entry = &self.entries[idx];
            if entry.rank > max_rank {
                break;
            }
            if !entry.lower.starts_with(prefix) {
                continue;
            }
            matched += 1;
            if entry.lower != lower {
                let extra_len = entry.lower.len().saturating_sub(p_len).max(1) as f32;
                let cache_bonus = if ctx.seen_words.contains(&entry.lower) {
                    CONTEXT_CACHE_BONUS
                } else {
                    0.0
                };
                let score = self.lm_bits(entry.rank, entry.word_id, &entry.lower, ctx)
                    + 0.22 * extra_len
                    + 1.6
                    + extra_penalty
                    - cache_bonus;
                push(
                    style_candidate(raw_word, &entry.display),
                    TapSuggestionKind::Completion,
                    score,
                    false,
                );
                *hits += 1;
            }
            if matched >= 120 {
                break;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_prefix_completions<P>(
        &self,
        raw_word: &str,
        lower: &str,
        tap_points: Option<&[SwipePoint]>,
        ctx: &ScoreCtx<'_>,
        is_known_word: bool,
        overlay: &UserOverlay,
        typed: &TypedLetters,
        is_mid_sentence_explicit_cap: bool,
        push: &mut P,
    ) where
        P: FnMut(String, TapSuggestionKind, f32, bool),
    {
        let mut hits = 0usize;
        self.collect_prefix_matches(raw_word, lower, lower, 0.0, i32::MAX, ctx, &mut hits, push);

        let geom = &ctx.cal.geometry;
        if geom.has_merged_keys
            && (2..=12).contains(&lower.len())
            && lower.bytes().any(|b| geom.is_merged_char(b))
        {
            let merged_max_rank = if lower.len() <= 2 {
                4_000
            } else if lower.len() == 3 {
                12_000
            } else {
                25_000
            };
            let lb = lower.as_bytes();
            let g0_single = [lb[0]];
            let g1_single = [lb[1]];
            let g0 = {
                let b = geom.merged_group_bytes(lb[0]);
                if b.is_empty() { &g0_single[..] } else { b }
            };
            let g1 = {
                let b = geom.merged_group_bytes(lb[1]);
                if b.is_empty() { &g1_single[..] } else { b }
            };
            for &a in g0 {
                if !a.is_ascii_lowercase() {
                    continue;
                }
                let row_off = (a - b'a') as usize * 26;
                for &b in g1 {
                    if !b.is_ascii_lowercase() {
                        continue;
                    }
                    let bucket = &self.by_first_two_letters[row_off + (b - b'a') as usize];
                    let mut matched = 0usize;
                    for &idx in bucket {
                        let entry = &self.entries[idx];
                        if entry.rank > merged_max_rank {
                            let allow = (entry.is_person_name
                                || entry.rank == EXTENDED_HUNSPELL_RANK)
                                && lower.len() >= 4;
                            if !allow {
                                continue;
                            }
                        }
                        let w = &entry.lower;
                        if w.len() <= lower.len() || entry.is_no_suggest || !typed.reads(w, lower, 0)
                        {
                            continue;
                        }
                        matched += 1;
                        let extra_len = (w.len() - lower.len()).max(1) as f32;
                        let cache_bonus = if ctx.seen_words.contains(w) {
                            CONTEXT_CACHE_BONUS
                        } else {
                            0.0
                        };
                        let score = self.lm_bits(entry.rank, entry.word_id, w, ctx)
                            + 0.22 * extra_len
                            + 1.65
                            - cache_bonus;
                        push(
                            style_candidate(raw_word, &entry.display),
                            TapSuggestionKind::Completion,
                            score,
                            false,
                        );
                        hits += 1;
                        if matched >= 32 {
                            break;
                        }
                    }
                }
            }
        }

        for ctx_word in ctx.seen_words {
            if ctx_word == lower || !ctx_word.starts_with(lower) {
                continue;
            }
            if overlay.ignored_lower.contains(ctx_word) {
                continue;
            }
            let entry = self.entry_of(ctx_word);
            if !overlay.custom_lower_to_display.contains_key(ctx_word)
                && entry.map_or(true, |e| e.is_no_suggest)
            {
                continue;
            }
            let rank = entry.map_or(2500, |e| e.rank);
            let wid = entry.map_or(-1, |e| e.word_id);
            let disp = entry.map_or(ctx_word.as_str(), |e| e.display.as_str());
            let extra_len = (ctx_word.len() - lower.len()).max(1) as f32;
            let score = self.lm_bits(rank, wid, ctx_word, ctx) + 0.22 * extra_len + 1.6
                - CONTEXT_CACHE_BONUS;
            push(
                style_candidate(raw_word, disp),
                TapSuggestionKind::Completion,
                score,
                false,
            );
            hits += 1;
        }

        let personal_prefix = |word: &str| -> bool {
            word.len() > lower.len()
                && (word.starts_with(lower) || (lower.len() >= 2 && typed.reads(word, lower, 0)))
        };
        for word in &ctx.personal.learned_words {
            if !personal_prefix(word)
                || overlay.ignored_lower.contains(word)
                || overlay.custom_lower_to_display.contains_key(word)
                || overlay.contact_letters_to_display.contains_key(word)
            {
                continue;
            }
            let score = self.lm_bits(EXTENDED_HUNSPELL_RANK, -1, word, ctx)
                + 0.22 * (word.len() - lower.len()) as f32
                + 1.6;
            push(word.clone(), TapSuggestionKind::Completion, score, false);
            hits += 1;
        }
        for (c_low, c_disp) in &overlay.custom_order {
            if personal_prefix(c_low) {
                let score = self.saved_word_bits(c_low, ctx)
                    + 0.22 * (c_low.len() - lower.len()) as f32
                    + 1.4;
                push(
                    style_candidate(raw_word, c_disp),
                    TapSuggestionKind::Completion,
                    score,
                    false,
                );
                hits += 1;
            }
        }

        if !overlay.contact_letters_to_display.is_empty() && lower.len() >= 2 {
            for (c_letters, c_disp) in &overlay.contact_letters_to_display {
                if c_letters.len() <= lower.len() {
                    continue;
                }
                let lex = self.entry_of(c_letters);
                if !is_mid_sentence_explicit_cap && lex.map_or(false, |e| !e.is_person_name) {
                    continue;
                }
                let direct = c_letters.starts_with(lower);
                let merged = !direct && lower.len() >= 3 && typed.reads(c_letters, lower, 0);
                if !direct && !merged {
                    continue;
                }
                let extra_len = (c_letters.len() - lower.len()).max(1) as f32;
                let cache_bonus = if ctx.seen_words.contains(c_letters) {
                    CONTEXT_CACHE_BONUS
                } else {
                    0.0
                };
                let score = self.lm_bits(CONTACT_NAME_RANK, -1, c_letters, ctx)
                    + 0.22 * extra_len
                    + 1.6
                    - cache_bonus;
                push(
                    style_candidate(raw_word, c_disp),
                    TapSuggestionKind::Completion,
                    score,
                    true,
                );
                hits += 1;
            }
        }

        if !is_known_word && hits == 0 && (3..=10).contains(&lower.len()) {
            let rank_cap = if lower.len() == 3 { 3_500 } else { 15_000 };
            let spatial_offset = if tap_points.is_some() { 0.75 } else { 0.0 };
            let mut sub_probes_order: Vec<String> = Vec::with_capacity(24);
            let mut sub_probes_pen: HashMap<String, f32> = HashMap::with_capacity(24);
            let mut chars = lower.as_bytes().to_vec();
            for pos in 0..chars.len() {
                let orig = chars[pos];
                if !orig.is_ascii_lowercase() {
                    continue;
                }
                let (qx, qy) = match tap_points.map(|pts| pts[pos]) {
                    Some(pt) => (pt.x, pt.y),
                    None => (
                        ctx.cal.key_x[(orig - b'a') as usize],
                        ctx.cal.key_y[(orig - b'a') as usize],
                    ),
                };
                let near = geom.nearest_key_indices(qx, qy, 1.45, 4);
                for k_idx in near {
                    let sub = b'a' + k_idx as u8;
                    if sub == orig {
                        continue;
                    }
                    let kd = geom.distance(orig, sub);
                    if kd > 1.45 {
                        continue;
                    }
                    chars[pos] = sub;
                    let probe = std::str::from_utf8(&chars).unwrap().to_string();
                    let conf = ctx.personal.substitution_cost_discount(orig, sub);
                    let pen = (2.25 + 0.75 * kd - conf).max(1.5) + spatial_offset;
                    match sub_probes_pen.get_mut(&probe) {
                        Some(prev) => {
                            if pen < *prev {
                                *prev = pen;
                            }
                        }
                        None => {
                            sub_probes_order.push(probe.clone());
                            sub_probes_pen.insert(probe, pen);
                        }
                    }
                }
                chars[pos] = orig;
            }
            for probe in &sub_probes_order {
                self.collect_prefix_matches(
                    raw_word,
                    lower,
                    probe,
                    sub_probes_pen[probe],
                    rank_cap,
                    ctx,
                    &mut hits,
                    push,
                );
            }

            if lower.len() >= 4 {
                let mut edit_probes: Vec<String> = Vec::with_capacity(16);
                let mut edit_seen: HashSet<String> = HashSet::new();
                let mut add_ep = |s: String| {
                    if edit_seen.insert(s.clone()) {
                        edit_probes.push(s);
                    }
                };
                for pos in 1..lower.len() {
                    add_ep(format!("{}{}", &lower[..pos], &lower[pos + 1..]));
                }
                let lb = lower.as_bytes();
                for i in 1..(lower.len() - 1) {
                    if lb[i] != lb[i + 1] {
                        let mut sw = lb.to_vec();
                        sw.swap(i, i + 1);
                        add_ep(String::from_utf8(sw).unwrap());
                    }
                }
                for pos in 2..=lower.len() {
                    let pre = &lower[..pos];
                    let post = &lower[pos..];
                    for vowel in ['a', 'e', 'i', 'o', 'u'] {
                        add_ep(format!("{pre}{vowel}{post}"));
                    }
                }
                for probe in &edit_probes {
                    if !sub_probes_pen.contains_key(probe) {
                        self.collect_prefix_matches(
                            raw_word,
                            lower,
                            probe,
                            3.2 + spatial_offset,
                            rank_cap,
                            ctx,
                            &mut hits,
                            push,
                        );
                    }
                }
            }
        }
    }

    fn split_display(&self, entry: &LexEntry, ctx: &ScoreCtx<'_>) -> String {
        if let Some(uf) = self.user_form(&entry.lower, ctx.overlay, ctx.personal, None) {
            return uf.to_string();
        }
        if entry.is_proper_noun {
            entry.lower.clone()
        } else {
            entry.display.clone()
        }
    }

    fn pair_phrase_score(&self, left: &LexEntry, right: &LexEntry, ctx: &ScoreCtx<'_>) -> f32 {
        let left_cost = self.lm_bits(left.rank, left.word_id, &left.lower, ctx);
        let right_cost = self.lm_bits_for_prev(
            right.rank,
            right.word_id,
            &right.lower,
            left.word_id,
            Some(&left.lower),
            ctx,
            0,
        );
        (left_cost + right_cost) * 0.56
    }

    fn chain_word_bits(
        &self,
        entry: &LexEntry,
        last: Option<&LexEntry>,
        ctx: &ScoreCtx<'_>,
    ) -> f32 {
        self.lm_bits_for_prev(
            entry.rank,
            entry.word_id,
            &entry.lower,
            last.map_or(ctx.prev_id, |l| l.word_id),
            last.map(|l| l.lower.as_str()).or(ctx.prev_norm),
            ctx,
            0,
        ) * 0.55
    }

    fn saved_word_bits(&self, word_lower: &str, ctx: &ScoreCtx<'_>) -> f32 {
        let entry = self.entry_of(word_lower);
        self.lm_bits_for_prev(
            entry.map_or(EXTENDED_HUNSPELL_RANK, |e| e.rank),
            entry.map_or(-1, |e| e.word_id),
            word_lower,
            ctx.prev_id,
            ctx.prev_norm,
            ctx,
            1,
        )
    }

    #[inline]
    fn lm_bits(&self, rank: i32, word_id: i32, word_lower: &str, ctx: &ScoreCtx<'_>) -> f32 {
        self.lm_bits_for_prev(
            rank,
            word_id,
            word_lower,
            ctx.prev_id,
            ctx.prev_norm,
            ctx,
            0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn lm_bits_for_prev(
        &self,
        rank: i32,
        word_id: i32,
        word_lower: &str,
        prev_id: i32,
        prev_norm: Option<&str>,
        ctx: &ScoreCtx<'_>,
        least_uses: i32,
    ) -> f32 {
        let uni = (((rank + 10) as f64).ln() / std::f64::consts::LN_2) as f32;
        let static_bits = if prev_id >= 0 && word_id >= 0 {
            let q = self.listed_words.pairs.lookup_half_bits(prev_id, word_id);
            if q > 0 {
                q as f32 * 0.5
            } else {
                uni + 3.5
            }
        } else {
            uni + if prev_id >= 0 { 3.5 } else { 0.0 }
        };
        let personal_uni = ctx.personal.usage_bits(word_lower, rank, least_uses);
        let personal_bi = ctx.personal.bigram_boost_bits(prev_norm, word_lower);
        let doc_ctx = if ctx.seen_words.contains(word_lower) {
            DOCUMENT_CONTEXT_CORR_BONUS
        } else {
            0.0
        };
        let pn_pen = if self.entry_of(word_lower).map_or(false, |e| e.is_proper_noun) {
            PROPER_NOUN_PRIOR_PENALTY
        } else {
            0.0
        };
        (static_bits - personal_uni) * 0.45 + pn_pen - personal_bi - doc_ctx
    }
}

fn geometries_equal(a: &KeyGeometry, b: &KeyGeometry) -> bool {
    if a.geometry_id.is_some() || b.geometry_id.is_some() {
        return a.geometry_id == b.geometry_id;
    }
    a.same_positions(b)
        && a.row_width == b.row_width
        && a.tap_letters == b.tap_letters
        && a.key_width == b.key_width
        && a.space_below_x
            .iter()
            .zip(b.space_below_x.iter())
            .all(|(x, y)| (x.is_nan() && y.is_nan()) || x == y)
}

fn build_tap_dist_sq_table(
    tap_points: &[SwipePoint],
    len: usize,
    cal: &CalibratedKeyCenters,
) -> Vec<f32> {
    let mut table = vec![0.0f32; len * 26];
    let key_width = cal.geometry.key_width;
    for i in 0..len {
        let pt = tap_points[i];
        let base = i * 26;
        for k in 0..26 {
            let dx = (pt.x - cal.key_x[k]) / key_width;
            let dy = pt.y - cal.key_y[k];
            table[base + k] = dx * dx * cal.x_weight[k] + dy * dy;
        }
    }
    table
}

fn spatial_cost_for_word(word: &str, tap_dist_sq: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    for (i, b) in word.bytes().enumerate() {
        sum += 2.6 * tap_dist_sq[i * 26 + (b - b'a') as usize];
    }
    sum
}

fn fill_extra_press_costs(typed: &[u8], geom: &KeyGeometry, out: &mut [f32; MAX_SPATIAL_LEN]) {
    let m = typed.len();
    for i in 0..m {
        let ch = typed[i];
        let prev = if i > 0 { typed[i - 1] } else { 0 };
        let next = if i + 1 < m { typed[i + 1] } else { 0 };
        out[i] = if (prev != 0 && geom.same_key(ch, prev)) || (next != 0 && geom.same_key(ch, next))
        {
            EXTRA_PRESS_DOUBLED_COST
        } else if (prev != 0 && geom.distance(ch, prev) <= 1.25)
            || (next != 0 && geom.distance(ch, next) <= 1.25)
        {
            EXTRA_PRESS_NEAR_COST
        } else {
            EXTRA_PRESS_FAR_COST
        };
    }
}

fn tap_aligned_edit_cost(
    typed: &[u8],
    word: &[u8],
    tap_dist_sq: &[f32],
    ctx: &ScoreCtx<'_>,
    extra: &[f32; MAX_SPATIAL_LEN],
) -> f32 {
    let geom = &ctx.cal.geometry;
    let m = typed.len();
    let n = word.len();
    let cols = n + 1;
    let mut dp = [0.0f32; (MAX_SPATIAL_LEN + 1) * (MAX_SPATIAL_LEN + 3)];
    let mut missed = [0.0f32; MAX_SPATIAL_LEN + 2];
    for j in 0..n {
        let ch = word[j];
        let prev = if j > 0 { word[j - 1] } else { 0 };
        let next = if j + 1 < n { word[j + 1] } else { 0 };
        missed[j] = if (prev != 0 && geom.same_key(ch, prev))
            || (next != 0 && geom.same_key(ch, next))
        {
            MISSED_LETTER_DOUBLED_COST
        } else if (prev != 0 && geom.distance(ch, prev) <= 1.25)
            || (next != 0 && geom.distance(ch, next) <= 1.25)
        {
            MISSED_LETTER_NEAR_COST
        } else {
            MISSED_LETTER_FAR_COST
        };
    }
    dp[0] = 0.0;
    for j in 1..=n {
        dp[j] = dp[j - 1] + missed[j - 1];
    }
    for i in 1..=m {
        let row = i * cols;
        let up = row - cols;
        let t = typed[i - 1];
        let tap_row = (i - 1) * 26;
        dp[row] = dp[up] + extra[i - 1];
        for j in 1..=n {
            let c = word[j - 1];
            let sub_pen = if geom.same_key(t, c) {
                0.0
            } else {
                (ALIGNED_SLIP_COST - ctx.personal.substitution_cost_discount(t, c)).max(0.25)
            };
            let mut v = dp[up + j - 1] + 2.6 * tap_dist_sq[tap_row + (c - b'a') as usize] + sub_pen;
            let ext = dp[up + j] + extra[i - 1];
            if ext < v {
                v = ext;
            }
            let mis = dp[row + j - 1] + missed[j - 1];
            if mis < v {
                v = mis;
            }
            if i >= 2
                && j >= 2
                && geom.same_key(typed[i - 2], c)
                && geom.same_key(t, word[j - 2])
            {
                let swap = dp[up - cols + j - 2]
                    + 2.6 * tap_dist_sq[tap_row - 26 + (c - b'a') as usize]
                    + 2.6 * tap_dist_sq[tap_row + (word[j - 2] - b'a') as usize]
                    + SWAPPED_PRESSES_COST;
                if swap < v {
                    v = swap;
                }
            }
            dp[row + j] = v;
        }
    }
    dp[m * cols + n]
}

fn missed_space_evidence(
    letter: u8,
    press: Option<SwipePoint>,
    cal: &CalibratedKeyCenters,
) -> MissedSpaceEvidence {
    let z = cal.geometry.spreads_from_space(
        letter,
        press,
        cal.key_x[(letter - b'a') as usize],
        cal.space_reach,
    );
    let reach_cost = if z > SPACE_REACH_FREE_SIGMAS {
        0.5 * (z * z - SPACE_REACH_FREE_SIGMAS * SPACE_REACH_FREE_SIGMAS)
    } else {
        0.0
    };
    MissedSpaceEvidence {
        is_low: press.map_or(false, |p| cal.geometry.faces_space(letter, p)),
        reach_cost,
    }
}

fn style_candidate(input: &str, candidate: &str) -> String {
    let mut out = candidate.to_string();
    if input.chars().next().map_or(false, char::is_uppercase) {
        let is_all_caps = input.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && !input.chars().any(|c| c.is_alphabetic() && c.is_lowercase());
        if is_all_caps && !out.starts_with("I'") && out != "I" {
            out = out.to_uppercase();
        } else {
            out = with_first_capital(&out);
        }
    }
    if input.contains('\u{2019}') {
        out = out.replace('\'', "\u{2019}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RULE_JSON: &str = r#"{
      "fitted": {"by": "test"},
      "spread": {"share of the board's width": 0.0265, "share of a row's height": 0.1533},
      "strayPresses": 0.02,
      "odds": {
        "own pair of words": 0.0962,
        "own word": 0.2734,
        "general pair of words": 0.2602,
        "general word": 0.3336,
        "known word": 0.0114,
        "word of the web list": 0.0014,
        "spelling": 0.0239
      },
      "lead": 1.0,
      "whileTyping": {
        "one letter on each key": {"complete word": 3.0, "lead": 1.0, "strayPresses": 0.0001},
        "several letters on a key": {"complete word": 3.0, "lead": 1.25, "strayPresses": 0.02}
      },
      "weights": {
        "one letter on each key": {
          "touch": 0.5831, "swapped letters": -3.6193, "extra presses": -4.9136,
          "missed letters": -1.859, "slips per letter": -4.8493, "odds": 0.6102,
          "typed": -0.1775, "typed, unknown": -3.6601, "typed, unknown: letters": 0.3559,
          "typed, unknown: spelling": -1.9047, "two words": -2.3235, "Space on a letter": -2.3152,
          "person's name": 0.4385, "scored, behind the best": -0.4296,
          "scored first": 3.082, "scored second": 2.766, "scored later": 2.8825
        },
        "several letters on a key": {
          "touch": 0.4129, "swapped letters": -7.3006, "extra presses": -5.3574,
          "missed letters": -3.5563, "slips per letter": -1.4482, "odds": 0.7442,
          "typed": -0.0522, "typed, unknown": -3.2745, "typed, unknown: letters": 0.4527,
          "typed, unknown: spelling": -2.3369, "two words": -2.9858, "Space on a letter": -3.0003,
          "person's name": 0.4581, "scored, behind the best": -0.3045,
          "scored first": 4.5824, "scored second": 4.2748, "scored later": 3.4697
        }
      }
    }"#;

    #[test]
    fn tap_suggester_decides_curated_typo_and_extracts_active_word() {
        let rule = MeantWordRule::parse(SAMPLE_RULE_JSON).unwrap();
        let suggester = TapWordSuggester::from_assets(
            "the\nand\nthat\nhello\nworld\nbeautiful\n",
            "",
            LexiconFilter::Unfiltered,
            rule,
            "",
            "",
            "u you never\n",
        )
        .unwrap();
        let q = WordQuestion {
            word: "teh".to_string(),
            previous: String::new(),
            is_letter_here: false,
            presses: Vec::new(),
            may_change: true,
            letters_follow: false,
            kept: false,
            automatic_capitals: false,
            expands_shorthands: true,
            literal: false,
            profile: "standard".to_string(),
            forms: Arc::new(PersonalFormIndex::default()),
        };
        let dec = suggester.decide(&q, &HashSet::new(), ROW_WORDS, true, true);
        assert_eq!(dec.candidates[0].word, "the");
        assert!(dec.candidates[0].auto_commit);
        assert!(dec.readings.as_ref().unwrap().len() >= 2);
        assert!(dec.row.is_some());

        let slice = extract_active_word("hello wor", "ld!", &PersonalFormIndex::default()).unwrap();
        assert_eq!(slice.word, "world");
        assert_eq!(slice.chars_before_cursor, 3);
        assert_eq!(slice.chars_after_cursor, 2);
    }

    #[test]
    fn merged_split_matches_and_literal_locks() {
        let s = TapWordSuggester::from_assets(
            "the\nthat\ngame\nplayer\npray\nplay\nhello\nworld\n",
            "", LexiconFilter::Unfiltered, MeantWordRule::parse(SAMPLE_RULE_JSON).unwrap(),
            "", "", "u you never\n",
        ).unwrap();
        let groups = ["qwer", "t", "yuh", "okp", "aczx", "s", "dfb", "ijgv", "n", "ml"];
        let mut g = KeyGeometry::qwerty_classic();
        g.has_merged_keys = true;
        for group in groups {
            for c in group.bytes() {
                let i = (c - b'a') as usize;
                g.key_of[i] = group.as_bytes()[0] - b'a';
                g.merged_groups[i] = group.into();
                g.tap_letters[i] = group.as_bytes()[0];
            }
        }
        let layout = s.layout_keys_for(&Arc::new(g.clone()));
        let matches = |raw| s.fuzzy_words(raw, 3500, 1, &layout).into_iter()
            .map(|(i, cost)| (s.entries[i].lower.as_str(), cost)).collect::<Vec<_>>();
        assert!(matches("iamq").contains(&("game", 0.0)));
        assert!(matches("omayqq").contains(&("player", 0.0)));
        assert!(matches("iamaq").iter().all(|(_, cost)| *cost != 0.0));
        assert!(matches("imaq").contains(&("game", 1.35)));
        let mut q = WordQuestion {
            word: "teh".into(), previous: String::new(), is_letter_here: false,
            presses: "teh".chars().map(|ch| TapPress {
                chosen: true, typed: true, ..TapPress::simple(ch, None)
            }).collect(),
            may_change: true, letters_follow: false, kept: false,
            automatic_capitals: false, expands_shorthands: true, literal: false,
            profile: "standard".into(), forms: Arc::new(PersonalFormIndex::default()),
        };
        for merged in [false, true] {
            if merged { s.update_layout_geometry(Arc::new(g.clone()), None); }
            let d = s.decide(&q, &HashSet::new(), ROW_WORDS, true, true);
            assert!(d.verdict.is_none() && !d.candidates.iter().any(|c| c.auto_commit));
        }
        q.word = "TEH".into();
        q.presses = q.word.chars().map(|ch| TapPress { typed: true, ..TapPress::simple(ch, None) }).collect();
        s.update_layout_geometry(Arc::new(KeyGeometry::qwerty_classic()), None);
        let caps = s.decide(&q, &HashSet::new(), ROW_WORDS, true, false);
        assert!(caps.verdict.is_none() && !caps.candidates.iter().any(|c| c.auto_commit));
        s.update_layout_geometry(Arc::new(g), None);
        q.word = "iamqomayqq".into();
        q.presses.clear();
        let d = s.decide(&q, &HashSet::new(), ROW_WORDS, true, false);
        let boundary = s.decide(&q, &HashSet::new(), ROW_WORDS, false, false);
        assert_eq!(d.candidates, boundary.candidates);
        assert_eq!(d.verdict, boundary.verdict);
        assert!(d.row.unwrap().iter().any(|c| c.word == "game player"));
        q.may_change = false;
        let manual = s.decide(&q, &HashSet::new(), ROW_WORDS, true, false);
        assert!(manual.row.unwrap().iter().any(|c| c.word == "game player" && !c.auto_commit));
    }

    #[test]
    fn extract_active_word_excludes_latin_accents_but_allows_cjk_neighbors() {
        assert!(extract_active_word("mañ", "ana", &PersonalFormIndex::default()).is_none());
        let cjk = extract_active_word("中文hello", "", &PersonalFormIndex::default()).unwrap();
        assert_eq!(cjk.word, "hello");
    }

    #[test]
    fn literal_flag_continuation_advice_and_varlen_tail_splits() {
        let s = TapWordSuggester::from_assets(
            "the\nmap\nthem\ngame\nplayer\nplay\nplaying\nplanet\nplant\nhello\nworld\n",
            "",
            LexiconFilter::Unfiltered,
            MeantWordRule::parse(SAMPLE_RULE_JSON).unwrap(),
            "",
            "",
            "u you never\n",
        )
        .unwrap();
        let groups = ["qwer", "t", "yuh", "okp", "aczx", "s", "dfb", "ijgv", "n", "ml"];
        let mut g = KeyGeometry::qwerty_classic();
        g.has_merged_keys = true;
        for group in groups {
            for c in group.bytes() {
                let i = (c - b'a') as usize;
                g.key_of[i] = group.as_bytes()[0] - b'a';
                g.merged_groups[i] = group.into();
                g.tap_letters[i] = group.as_bytes()[0];
            }
        }
        s.update_layout_geometry(Arc::new(g.clone()), None);

        // 1. Token-level literal flag protects an arbitrary string from read() and decide() auto-changes and suppresses continuation.
        let mut lit_q = WordQuestion {
            word: "teh".into(),
            previous: String::new(),
            is_letter_here: false,
            presses: "teh".chars().map(|ch| TapPress::simple(ch, None)).collect(),
            may_change: true,
            letters_follow: true,
            kept: false,
            automatic_capitals: false,
            expands_shorthands: true,
            literal: true,
            profile: "standard".into(),
            forms: Arc::new(PersonalFormIndex::default()),
        };
        assert!(s.read(&lit_q, &KeptWords::default(), true).is_none());
        let lit_dec = s.decide(&lit_q, &HashSet::new(), ROW_WORDS, true, false);
        assert!(lit_dec.verdict.is_none());
        assert!(!lit_dec.candidates.iter().any(|c| c.auto_commit));
        assert!(lit_dec.continuation.is_none());

        // 2. ContinuationAdvice at >= 4 letters ("play" -> "player", "playing" => exact 2, protects 1-edit keys too).
        lit_q.literal = false;
        lit_q.word = "play".into();
        lit_q.presses = "play".chars().map(|ch| TapPress { chosen: true, typed: true, ..TapPress::simple(ch, None) }).collect();
        let cont_dec = s.decide(&lit_q, &HashSet::new(), ROW_WORDS, true, false);
        // All chosen -> literal true -> continuation None
        assert!(cont_dec.continuation.is_none());

        lit_q.presses = "omay".chars().map(|ch| TapPress::simple(ch, None)).collect();
        lit_q.word = "omay".into();
        let cont_merged = s.decide(&lit_q, &HashSet::new(), ROW_WORDS, true, false);
        let c = cont_merged.continuation.expect("expected continuation at len 4");
        assert_eq!(c.exact_longer_count, 2); // player, playing
        let bit_e = 1u32 << g.key_index_of(b'e');
        let bit_i = 1u32 << g.key_index_of(b'i');
        assert_ne!(c.exact_keys & bit_e, 0);
        assert_ne!(c.exact_keys & bit_i, 0);
        assert_eq!(c.possible_keys & c.exact_keys, c.exact_keys);

        // 3. Variable-length OSA==1 split ("iamqomayqqq" = game + playerr; "iamqomaqq" = game + plaer) -> manual chip "game player".
        lit_q.presses.clear();
        for noisy in ["iamqomayqqq", "iamqomaqq", "iamqoma"] {
            lit_q.word = noisy.into();
            let dec = s.decide(&lit_q, &HashSet::new(), ROW_WORDS, true, false);
            assert!(
                dec.row.as_ref().unwrap().iter().any(|cand| cand.word == "game player" && !cand.auto_commit),
                "expected manual chip 'game player' for {noisy}, got {:?}",
                dec.row
            );
            // Boundary-only decide must NOT auto-commit variable-length or unfinished-tail chips.
            let bnd = s.decide(&lit_q, &HashSet::new(), ROW_WORDS, false, false);
            assert!(!bnd.candidates.iter().any(|cand| cand.word == "game player" && cand.auto_commit));
        }

        // 4. Classic "themap" prefers complete "the map" ahead of unfinished "them ..."
        s.update_layout_geometry(Arc::new(KeyGeometry::qwerty_classic()), None);
        lit_q.word = "themap".into();
        let themap = s.decide(&lit_q, &HashSet::new(), ROW_WORDS, true, false);
        let row = themap.row.unwrap();
        let pos_the_map = row.iter().position(|c| c.word == "the map").expect("expected 'the map'");
        assert_eq!(pos_the_map, 0);
    }
}
