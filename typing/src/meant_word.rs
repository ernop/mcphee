use crate::geometry::{KeyGeometry, SwipePoint, ROW_ASPECT};
use crate::lexicon::{
    default_contractions, is_apostrophe, letter_index, letter_order_of, letters_only, share_at,
    LetterGroup, ListedWords, SwipeBigramTable, WordsByBeginning, WordsByLetters, APOSTROPHE,
    SUBJECTS,
};
use crate::personal_model::PersonalTypingModel;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::sync::{Arc, OnceLock};

pub const EVIDENCE_COUNT: usize = 17;

/// Mirror of `TapStreamBuffer.Entry` for pure-Rust `PressReading`, `LiveReading`, and `TapWordSuggester`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TapPress {
    pub ch: char,
    #[serde(default)]
    pub point: Option<SwipePoint>,
    #[serde(default)]
    pub is_space: bool,
    #[serde(default)]
    pub key: Option<char>,
    #[serde(default)]
    pub was_read: bool,
    #[serde(default)]
    pub chosen: bool,
    #[serde(default)]
    pub whole: bool,
    #[serde(default)]
    pub again: bool,
    #[serde(default)]
    pub is_only_letter: bool,
    #[serde(default)]
    pub typed: Option<bool>,
}

impl TapPress {
    pub fn simple(ch: char, point: Option<SwipePoint>) -> Self {
        Self {
            ch,
            point,
            is_space: ch == ' ',
            key: Some(ch),
            was_read: false,
            chosen: false,
            whole: false,
            again: false,
            is_only_letter: false,
            typed: Some(point.is_some()),
        }
    }

    #[inline]
    pub fn key_char(&self) -> char {
        self.key.unwrap_or(self.ch)
    }

    #[inline]
    pub fn is_typed(&self) -> bool {
        self.typed.unwrap_or(self.chosen || self.point.is_some())
    }

    #[inline]
    pub fn is_known(&self) -> bool {
        self.is_typed() || self.whole
    }

    #[inline]
    pub fn is_certain(&self) -> bool {
        self.chosen || self.whole || self.again
    }

    #[inline]
    pub fn is_readable(&self) -> bool {
        self.point.is_some() || self.is_certain()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Evidence {
    #[serde(rename = "touch")]
    Touch = 0,
    #[serde(rename = "swapped letters")]
    Swapped = 1,
    #[serde(rename = "extra presses")]
    Extra = 2,
    #[serde(rename = "missed letters")]
    Missed = 3,
    #[serde(rename = "slips per letter")]
    SlipsPerLetter = 4,
    #[serde(rename = "odds")]
    Odds = 5,
    #[serde(rename = "typed")]
    Typed = 6,
    #[serde(rename = "typed, unknown")]
    TypedUnknown = 7,
    #[serde(rename = "typed, unknown: letters")]
    TypedUnknownLetters = 8,
    #[serde(rename = "typed, unknown: spelling")]
    TypedUnknownSpelling = 9,
    #[serde(rename = "two words")]
    TwoWords = 10,
    #[serde(rename = "Space on a letter")]
    SpaceOnLetter = 11,
    #[serde(rename = "person's name")]
    Person = 12,
    #[serde(rename = "scored, behind the best")]
    ScoredBehind = 13,
    #[serde(rename = "scored first")]
    ScoredFirst = 14,
    #[serde(rename = "scored second")]
    ScoredSecond = 15,
    #[serde(rename = "scored later")]
    ScoredLater = 16,
}

pub const ALL_EVIDENCE: [Evidence; EVIDENCE_COUNT] = [
    Evidence::Touch,
    Evidence::Swapped,
    Evidence::Extra,
    Evidence::Missed,
    Evidence::SlipsPerLetter,
    Evidence::Odds,
    Evidence::Typed,
    Evidence::TypedUnknown,
    Evidence::TypedUnknownLetters,
    Evidence::TypedUnknownSpelling,
    Evidence::TwoWords,
    Evidence::SpaceOnLetter,
    Evidence::Person,
    Evidence::ScoredBehind,
    Evidence::ScoredFirst,
    Evidence::ScoredSecond,
    Evidence::ScoredLater,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuleKeys {
    #[serde(rename = "one letter on each key")]
    OneLetter = 0,
    #[serde(rename = "several letters on a key")]
    SeveralLetters = 1,
}

impl RuleKeys {
    #[inline]
    pub fn of(board: &KeyGeometry) -> Self {
        if board.has_merged_keys {
            Self::SeveralLetters
        } else {
            Self::OneLetter
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spread {
    #[serde(rename = "share of the board's width")]
    pub x: f32,
    #[serde(rename = "share of a row's height")]
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mixture {
    #[serde(rename = "own pair of words")]
    pub own_pair: f32,
    #[serde(rename = "own word")]
    pub own_word: f32,
    #[serde(rename = "general pair of words")]
    pub general_pair: f32,
    #[serde(rename = "general word")]
    pub general_word: f32,
    #[serde(rename = "known word")]
    pub known_word: f32,
    #[serde(rename = "word of the web list")]
    pub web_word: f32,
    pub spelling: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WhileTyping {
    #[serde(rename = "complete word")]
    pub whole: f32,
    pub lead: f32,
    #[serde(rename = "strayPresses")]
    pub stray_presses: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct MeantWordRuleRaw {
    #[allow(dead_code)]
    fitted: serde_json::Map<String, serde_json::Value>,
    spread: Spread,
    #[serde(rename = "strayPresses")]
    stray_presses: f32,
    odds: Mixture,
    lead: f32,
    #[serde(rename = "whileTyping")]
    while_typing: HashMap<RuleKeys, WhileTyping>,
    weights: HashMap<RuleKeys, HashMap<Evidence, f32>>,
}

#[derive(Debug, Clone)]
pub struct MeantWordRule {
    pub spread: Spread,
    pub stray_presses: f32,
    pub odds: Mixture,
    pub lead: f32,
    pub version: String,
    while_typing: [WhileTyping; 2],
    by_keys: [[f32; EVIDENCE_COUNT]; 2],
}

impl MeantWordRule {
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: MeantWordRuleRaw =
            serde_json::from_str(text).map_err(|e| format!("Invalid meant-word-rule.json: {e}"))?;
        let mut by_keys = [[0.0f32; EVIDENCE_COUNT]; 2];
        let mut while_typing_arr = [
            WhileTyping {
                whole: 0.0,
                lead: 0.0,
                stray_presses: 0.0,
            };
            2
        ];
        for keys in [RuleKeys::OneLetter, RuleKeys::SeveralLetters] {
            let wt = raw
                .while_typing
                .get(&keys)
                .copied()
                .ok_or_else(|| format!("WHILE_TYPING_MISSING {keys:?}"))?;
            while_typing_arr[keys as usize] = wt;
            let known = raw
                .weights
                .get(&keys)
                .ok_or_else(|| format!("MEANT_WORD_WEIGHTS_MISSING {keys:?}"))?;
            for ev in ALL_EVIDENCE {
                let w = known
                    .get(&ev)
                    .copied()
                    .ok_or_else(|| format!("MEANT_WORD_WEIGHT_MISSING {ev:?}"))?;
                by_keys[keys as usize][ev as usize] = w;
            }
        }
        Ok(Self {
            spread: raw.spread,
            stray_presses: raw.stray_presses,
            odds: raw.odds,
            lead: raw.lead,
            version: Self::version_of(text),
            while_typing: while_typing_arr,
            by_keys,
        })
    }

    #[inline]
    pub fn weights(&self, keys: RuleKeys) -> &[f32; EVIDENCE_COUNT] {
        &self.by_keys[keys as usize]
    }

    #[inline]
    pub fn while_typing(&self, keys: RuleKeys) -> WhileTyping {
        self.while_typing[keys as usize]
    }

    /// Git blob SHA-1 truncated to 12 lowercase hex characters (`git hash-object`).
    pub fn version_of(text: &str) -> String {
        let bytes = text.as_bytes();
        let header = format!("blob {}\0", bytes.len());
        let digest = sha1_two_chunks(header.as_bytes(), bytes);
        let mut hex = String::with_capacity(12);
        for &b in &digest[..6] {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        hex
    }
}

/// Minimal FIPS 180-4 SHA-1 for git-blob `MeantWordRule::version_of` (zero external deps).
fn sha1_two_chunks(a: &[u8], b: &[u8]) -> [u8; 20] {
    let total_len = a.len() + b.len();
    let mut data = Vec::with_capacity(total_len + 72);
    data.extend_from_slice(a);
    data.extend_from_slice(b);
    data.push(0x80);
    while (data.len() % 64) != 56 {
        data.push(0);
    }
    let bit_len = (total_len as u64) * 8;
    data.extend_from_slice(&bit_len.to_be_bytes());

    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    for chunk in data.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a0, mut b0, mut c0, mut d0, mut e0) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b0 & c0) | ((!b0) & d0), 0x5A82_7999u32),
                20..=39 => (b0 ^ c0 ^ d0, 0x6ED9_EBA1u32),
                40..=59 => ((b0 & c0) | (b0 & d0) | (c0 & d0), 0x8F1B_BCDCu32),
                _ => (b0 ^ c0 ^ d0, 0xCA62_C1D6u32),
            };
            let temp = a0
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e0)
                .wrapping_add(k)
                .wrapping_add(wi);
            e0 = d0;
            d0 = c0;
            c0 = b0.rotate_left(30);
            b0 = a0;
            a0 = temp;
        }
        h0 = h0.wrapping_add(a0);
        h1 = h1.wrapping_add(b0);
        h2 = h2.wrapping_add(c0);
        h3 = h3.wrapping_add(d0);
        h4 = h4.wrapping_add(e0);
    }

    let mut out = [0u8; 20];
    for (i, h) in [h0, h1, h2, h3, h4].iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&h.to_be_bytes());
    }
    out
}

#[inline]
pub fn letters_of(word: &str) -> String {
    word.replace('\u{2019}', "'").to_ascii_lowercase()
}

// =========================================================================
// GeneralWords (exact port of GeneralWords.kt)
// =========================================================================

const GW_COMMON: i32 = 5_000;
const GW_COMMON_WEIGHT: f32 = 4.0;
const GW_OTHER: usize = APOSTROPHE + 1;
const GW_EDGE: usize = 28;
const GW_LETTERS: usize = 29;
const GW_LEAST_SPELLING: f32 = -60.0;

#[derive(Debug, Clone)]
pub struct GeneralWordInput {
    pub text: String,
    pub rank: i32,
    pub list_id: i32,
    pub may_be_written: bool,
}

#[derive(Clone)]
pub struct GeneralWords {
    words: Vec<GeneralWordInput>,
    pub texts: Vec<String>,
    pub order: Vec<usize>,
    pub known: Vec<String>,
    pub known_order: Vec<usize>,
    offered_of_known: usize,
    places: HashMap<String, usize>,
    list_ids: Vec<i32>,
    shares: Vec<f32>,
    spellings: Vec<f32>,
    next_letter: Vec<f32>,
    web: HashSet<String>,
    same_letters: HashMap<String, String>,
    subject_of: HashMap<String, i32>,
    pub subjects: Vec<String>,
    pub unlike_their_counts: Vec<String>,
    pub known_share: f32,
}

impl GeneralWords {
    pub fn new(
        mut ranked: Vec<GeneralWordInput>,
        known_offered: Vec<String>,
        known_typed: Vec<String>,
        web: HashSet<String>,
    ) -> Self {
        ranked.sort_by_key(|w| w.rank);
        let texts: Vec<String> = ranked.iter().map(|w| w.text.clone()).collect();
        let order = letter_order_of(&texts);
        let offered_of_known = known_offered.len();
        let mut known = Vec::with_capacity(known_offered.len() + known_typed.len());
        known.extend(known_offered);
        known.extend(known_typed);
        let known_order = letter_order_of(&known);

        let mut places = HashMap::with_capacity(ranked.len() * 2);
        for (i, w) in ranked.iter().enumerate() {
            places.insert(w.text.clone(), i);
        }
        let list_ids: Vec<i32> = ranked.iter().map(|w| w.list_id).collect();

        let total: f64 = ranked
            .iter()
            .map(|w| share_at(w.rank.max(0) as usize))
            .sum();
        let shares: Vec<f32> = ranked
            .iter()
            .map(|w| {
                if total > 0.0 {
                    (share_at(w.rank.max(0) as usize) / total) as f32
                } else {
                    0.0
                }
            })
            .collect();

        let mut pairs = vec![0.0f32; GW_LETTERS * GW_LETTERS];
        let mut next_letter = vec![0.0f32; GW_LETTERS * GW_LETTERS * GW_LETTERS];
        for w in &ranked {
            let weight = if w.rank < GW_COMMON {
                GW_COMMON_WEIGHT
            } else {
                1.0
            };
            for_each_trigram(&w.text, |two, next| {
                pairs[two] += weight;
                next_letter[two * GW_LETTERS + next] += weight;
            });
        }
        for (i, slot) in next_letter.iter_mut().enumerate() {
            *slot = ((*slot + 0.1) / (pairs[i / GW_LETTERS] + 3.0)).ln();
        }
        let spellings: Vec<f32> = ranked
            .iter()
            .map(|w| spelled_with(&next_letter, &w.text))
            .collect();

        let mut same_letters: HashMap<String, String> = HashMap::new();
        for w in &texts {
            if w.contains('\'') {
                let stripped = letters_only(w);
                same_letters.insert(stripped.clone(), w.clone());
                same_letters.insert(w.clone(), stripped);
            }
        }

        let mut clause_beginnings: HashSet<String> = HashSet::new();
        for s in SUBJECTS {
            clause_beginnings.insert(s.to_string());
        }
        for c in &default_contractions().list {
            if c.begins_clause {
                clause_beginnings.insert(c.lower.clone());
            }
        }
        let mut subject_of: HashMap<String, i32> = HashMap::with_capacity(clause_beginnings.len());
        let mut subjects: Vec<String> = Vec::new();
        for word in &clause_beginnings {
            let front = word.split('\'').next().unwrap_or(word);
            let idx = SUBJECTS
                .iter()
                .position(|&s| s == front)
                .map(|p| p as i32)
                .unwrap_or(SUBJECTS.len() as i32);
            subject_of.insert(word.clone(), idx);
            if idx < SUBJECTS.len() as i32 {
                subjects.push(word.clone());
            }
        }
        subjects.sort_unstable();

        let mut unlike_set: HashSet<String> = clause_beginnings;
        for k in same_letters.keys() {
            unlike_set.insert(k.clone());
        }
        let mut unlike_vec: Vec<String> = unlike_set.into_iter().collect();
        unlike_vec.sort_unstable();
        let unlike_ord = letter_order_of(&unlike_vec);
        let unlike_their_counts: Vec<String> =
            unlike_ord.into_iter().map(|i| unlike_vec[i].clone()).collect();
        let known_share = 1.0f32 / (known.len() as f32 + 1.0);

        Self {
            words: ranked,
            texts,
            order,
            known,
            known_order,
            offered_of_known,
            places,
            list_ids,
            shares,
            spellings,
            next_letter,
            web,
            same_letters,
            subject_of,
            subjects,
            unlike_their_counts,
            known_share,
        }
    }

    pub fn offered_order(&self) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|&i| self.words[i].may_be_written)
            .collect()
    }

    pub fn known_offered_order(&self) -> Vec<usize> {
        self.known_order
            .iter()
            .copied()
            .filter(|&i| i < self.offered_of_known)
            .collect()
    }

    #[inline]
    pub fn rank_at(&self, place: usize) -> i32 {
        self.words[place].rank
    }

    #[inline]
    pub fn offers(&self, word: &str) -> bool {
        self.place_of(word)
            .map_or(false, |p| self.words[p].may_be_written)
    }

    #[inline]
    pub fn place_of(&self, word: &str) -> Option<usize> {
        self.places.get(word).copied()
    }

    #[inline]
    pub fn with_same_letters(&self, word: &str) -> Option<&str> {
        self.same_letters.get(word).map(String::as_str)
    }

    #[inline]
    pub fn subject_of(&self, word: &str) -> i32 {
        self.subject_of.get(word).copied().unwrap_or(-1)
    }

    #[inline]
    pub fn share(&self, place: Option<usize>) -> f32 {
        place.map_or(0.0, |p| self.shares[p])
    }

    #[inline]
    pub fn web_share(&self, word: &str) -> f32 {
        if self.web.contains(word) {
            1.0 / self.web.len() as f32
        } else {
            0.0
        }
    }

    #[inline]
    pub fn pair_id_at(&self, place: usize) -> i32 {
        self.list_ids[place]
    }

    #[inline]
    pub fn pair_id(&self, word: &str) -> i32 {
        self.places.get(word).map_or(-1, |&p| self.list_ids[p])
    }

    #[inline]
    pub fn spelling(&self, word: &str, place: Option<usize>) -> f32 {
        match place {
            Some(p) => self.spellings[p],
            None => spelled_with(&self.next_letter, word),
        }
    }

    #[inline]
    pub fn next_letter_log(&self, letters: &str, next: usize) -> f32 {
        let mut rev = letters.chars().rev();
        let b = rev.next().map_or(GW_EDGE, gw_letter);
        let a = rev.next().map_or(GW_EDGE, gw_letter);
        self.next_letter[(a * GW_LETTERS + b) * GW_LETTERS + next]
    }

    pub fn spelling_from(&self, word: &str, from_char: usize) -> f32 {
        let chars: Vec<char> = word.chars().collect();
        let n = chars.len();
        let mut sum = 0.0f64;
        for it in from_char..=n {
            let a = if it > 1 { gw_letter(chars[it - 2]) } else { GW_EDGE };
            let b = if it > 0 { gw_letter(chars[it - 1]) } else { GW_EDGE };
            let next = if it == n { GW_EDGE } else { gw_letter(chars[it]) };
            sum += self.next_letter[(a * GW_LETTERS + b) * GW_LETTERS + next] as f64;
        }
        sum as f32
    }
}

#[inline]
fn gw_letter(ch: char) -> usize {
    if ch.is_ascii_lowercase() || ch == '\'' {
        letter_index(ch as u8)
    } else {
        GW_OTHER
    }
}

fn for_each_trigram<F: FnMut(usize, usize)>(word: &str, mut each: F) {
    let mut a = GW_EDGE;
    let mut b = GW_EDGE;
    for ch in word.chars() {
        let c = gw_letter(ch);
        each(a * GW_LETTERS + b, c);
        a = b;
        b = c;
    }
    each(a * GW_LETTERS + b, GW_EDGE);
}

fn spelled_with(next_letter: &[f32], word: &str) -> f32 {
    let mut sum = 0.0f32;
    for_each_trigram(word, |two, next| {
        sum += next_letter[two * GW_LETTERS + next];
    });
    sum.max(GW_LEAST_SPELLING)
}

// =========================================================================
// TouchChances (exact port of TouchChances.kt)
// =========================================================================

pub struct TouchChances {
    geometry: Arc<KeyGeometry>,
    center_x: [f32; 26],
    center_y: [f32; 26],
    sx: f32,
    sy: f32,
    aimed: f64,
    stray: f32,
    peak: f64,
    only_stray: f32,
    beyond: f64,
    on_keys: OnceLock<[f32; 26 * 26]>,
}

impl TouchChances {
    pub fn new(
        geometry: Arc<KeyGeometry>,
        center_x: [f32; 26],
        center_y: [f32; 26],
        spread: Spread,
        stray_presses: f32,
    ) -> Self {
        let sx = spread.x * geometry.row_width;
        let sy = spread.y * ROW_ASPECT;
        let aimed = 1.0 - stray_presses as f64;
        let stray = stray_presses / geometry.letters_area;
        let peak = aimed / (2.0 * PI * sx as f64 * sy as f64);
        let only_stray = stray.ln();
        let beyond = (peak / stray as f64).ln() + 9.2;
        Self {
            geometry,
            center_x,
            center_y,
            sx,
            sy,
            aimed,
            stray,
            peak,
            only_stray,
            beyond,
            on_keys: OnceLock::new(),
        }
    }

    #[inline]
    pub fn may_mean_space(&self, letter: u8, point: Option<SwipePoint>) -> bool {
        self.geometry.may_mean_space(letter, point)
    }

    pub fn of_point(&self, point: SwipePoint, into: &mut [f32], at: usize) {
        for letter in 0..26 {
            let dx = (point.x - self.center_x[letter]) / self.sx;
            let dy = (point.y - self.center_y[letter]) / self.sy;
            let off = 0.5 * (dx * dx + dy * dy) as f64;
            into[at + letter] = if off > self.beyond {
                self.only_stray
            } else {
                (self.stray as f64 + self.peak * (-off).exp()).ln() as f32
            };
        }
    }

    pub fn of_key(&self, typed: u8, into: &mut [f32], at: usize) {
        let table = self.on_keys.get_or_init(|| {
            let mut tbl = [0.0f32; 26 * 26];
            for key in 0..26 {
                let room = self.geometry.room_of(key);
                for letter in 0..26 {
                    let mut on_key = 0.0f64;
                    for strip in &room.strips {
                        let across = Self::below((strip.right - self.center_x[letter]) / self.sx)
                            - Self::below((strip.left - self.center_x[letter]) / self.sx);
                        let down = Self::below((strip.bottom - self.center_y[letter]) / self.sy)
                            - Self::below((strip.top - self.center_y[letter]) / self.sy);
                        on_key += self.aimed * across * down;
                    }
                    tbl[key * 26 + letter] =
                        (self.stray as f64 + on_key / room.area as f64).ln() as f32;
                }
            }
            tbl
        });
        let base = (typed - b'a') as usize * 26;
        into[at..at + 26].copy_from_slice(&table[base..base + 26]);
    }

    /// Abramowitz & Stegun 26.2.17 standard normal CDF (within 1e-7).
    pub fn below(z: f32) -> f64 {
        let zd = z as f64;
        let t = 1.0 / (1.0 + 0.2316419 * zd.abs());
        let tail = (-0.5 * zd * zd).exp() / (2.0 * PI).sqrt()
            * t
            * (0.319381530
                + t * (-0.356563782
                    + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
        if z >= 0.0 {
            1.0 - tail
        } else {
            tail
        }
    }
}

// =========================================================================
// PressReading (exact port of PressReading.kt)
// =========================================================================

pub const PRESS_SLIP: f32 = 6.0;
pub const PRESS_IMPOSSIBLE: f32 = -1e6;
const ONE_SWAPPED: u32 = 1;
const ONE_EXTRA: u32 = 1 << 8;
const ONE_MISSED: u32 = 1 << 16;
const ONE_ON_SPACE: u32 = 1 << 24;
const SPACE_CODE: usize = 26;

pub struct PressReading {
    pub size: usize,
    pub fit: Vec<f32>,
    pub best: Vec<f32>,
    pub above_space: Vec<bool>,
    certain: Vec<bool>,
    pub touch: f32,
    pub swapped: i32,
    pub extra: i32,
    pub missed: i32,
    pub on_space: i32,
    letters: Vec<usize>,
    score: Vec<f32>,
    slips: Vec<u32>,
}

impl PressReading {
    pub fn new(typed: &str, presses: &[TapPress], touches: &TouchChances) -> Self {
        let typed_chars: Vec<char> = typed.chars().collect();
        debug_assert!(presses.is_empty() || presses.len() == typed_chars.len());
        let size = typed_chars
            .iter()
            .filter(|c| c.is_ascii_lowercase())
            .count();
        let mut fit = vec![0.0f32; size * 26];
        let mut best = vec![0.0f32; size];
        let mut above_space = vec![false; size];
        let mut certain = vec![false; size];

        let mut i = 0usize;
        for (at, &ch) in typed_chars.iter().enumerate() {
            if !ch.is_ascii_lowercase() {
                continue;
            }
            let letter = ch as u8;
            let press = presses.get(at);
            let row = i * 26;
            above_space[i] = touches.may_mean_space(letter, press.and_then(|p| p.point));
            if let Some(p) = press {
                if p.is_certain() {
                    certain[i] = true;
                    above_space[i] = false;
                    fit[row..row + 26].fill(PRESS_IMPOSSIBLE);
                    fit[row + (letter - b'a') as usize] = 0.0;
                } else if let Some(pt) = p.point {
                    touches.of_point(pt, &mut fit, row);
                } else {
                    let k = p.ch.to_ascii_lowercase();
                    let kb = if k.is_ascii_lowercase() { k as u8 } else { letter };
                    touches.of_key(kb, &mut fit, row);
                }
            } else {
                touches.of_key(letter, &mut fit, row);
            }
            for &v in &fit[row..row + 26] {
                if v > best[i] {
                    best[i] = v;
                }
            }
            i += 1;
        }
        Self {
            size,
            fit,
            best,
            above_space,
            certain,
            touch: 0.0,
            swapped: 0,
            extra: 0,
            missed: 0,
            on_space: 0,
            letters: Vec::with_capacity(24),
            score: Vec::new(),
            slips: Vec::new(),
        }
    }

    pub fn align(&mut self, word: &str) -> bool {
        self.letters.clear();
        for ch in word.chars() {
            if ch.is_ascii_lowercase() {
                self.letters.push((ch as u8 - b'a') as usize);
            } else if ch == ' ' {
                self.letters.push(SPACE_CODE);
            } else if ch != '\'' {
                return false;
            }
        }
        let m = self.letters.len();
        let width = m + 1;
        let cells = (self.size + 1) * width;
        if self.score.len() < cells {
            self.score.resize(cells, 0.0);
            self.slips.resize(cells, 0);
        }
        self.score[0] = 0.0;
        self.slips[0] = 0;
        for j in 1..=m {
            let is_space = self.letters[j - 1] == SPACE_CODE;
            self.score[j] = if is_space {
                self.score[j - 1]
            } else {
                self.score[j - 1] - PRESS_SLIP
            };
            self.slips[j] = if is_space {
                self.slips[j - 1]
            } else {
                self.slips[j - 1] + ONE_MISSED
            };
        }
        for i in 1..=self.size {
            let row = i * width;
            let press = (i - 1) * 26;
            let drop = if self.certain[i - 1] {
                PRESS_IMPOSSIBLE
            } else {
                -PRESS_SLIP
            };
            self.score[row] = self.score[row - width] + drop;
            self.slips[row] = self.slips[row - width] + ONE_EXTRA;
            for j in 1..=m {
                let cell = row + j;
                let lj = self.letters[j - 1];
                let is_space = lj == SPACE_CODE;
                let mut top = self.score[cell - width - 1]
                    + if !is_space {
                        self.fit[press + lj]
                    } else if self.above_space[i - 1] {
                        -PRESS_SLIP
                    } else {
                        PRESS_IMPOSSIBLE
                    };
                let mut how = if is_space {
                    self.slips[cell - width - 1] + ONE_ON_SPACE
                } else {
                    self.slips[cell - width - 1]
                };
                let dropped = self.score[cell - width] + drop;
                if dropped > top {
                    top = dropped;
                    how = self.slips[cell - width] + ONE_EXTRA;
                }
                let skipped = if is_space {
                    self.score[cell - 1]
                } else {
                    self.score[cell - 1] - PRESS_SLIP
                };
                if skipped > top {
                    top = skipped;
                    how = if is_space {
                        self.slips[cell - 1]
                    } else {
                        self.slips[cell - 1] + ONE_MISSED
                    };
                }
                if i > 1 && j > 1 && !is_space && self.letters[j - 2] != SPACE_CODE {
                    let prev_l = self.letters[j - 2];
                    let crossed = self.score[cell - 2 * width - 2]
                        + self.fit[press - 26 + lj]
                        + self.fit[press + prev_l]
                        - PRESS_SLIP;
                    if crossed > top {
                        top = crossed;
                        how = self.slips[cell - 2 * width - 2] + ONE_SWAPPED;
                    }
                }
                self.score[cell] = top;
                self.slips[cell] = how;
            }
        }
        let how = self.slips[cells - 1];
        self.swapped = (how & 0xFF) as i32;
        self.extra = ((how >> 8) & 0xFF) as i32;
        self.missed = ((how >> 16) & 0xFF) as i32;
        self.on_space = (how >> 24) as i32;
        self.touch = self.score[cells - 1]
            + PRESS_SLIP * (self.swapped + self.extra + self.missed + self.on_space) as f32;
        m > 0 && self.score[cells - 1] > PRESS_IMPOSSIBLE / 2.0
    }
}

// =========================================================================
// NearestWords (exact port of NearestWords.kt)
// =========================================================================

const NEAREST_STEPS: f32 = 1024.0;

pub struct BestList {
    most: usize,
    pub places: Vec<usize>,
    fits: Vec<f32>,
    pub size: usize,
    pub bar: f32,
}

impl BestList {
    pub fn new(most: usize) -> Self {
        Self {
            most,
            places: vec![0; most],
            fits: vec![0.0; most],
            size: 0,
            bar: f32::NEG_INFINITY,
        }
    }

    #[inline]
    pub fn fit_at(&self, i: usize) -> f32 {
        self.fits[i]
    }

    pub fn offer(&mut self, place: usize, fit: f32) {
        if self.most == 0 {
            return;
        }
        if fit < self.bar
            || (fit == self.bar && (self.size < self.most || place > self.places[self.most - 1]))
        {
            return;
        }
        let mut i = if self.size < self.most {
            let cur = self.size;
            self.size += 1;
            cur
        } else {
            self.most - 1
        };
        while i > 0
            && (self.fits[i - 1] < fit
                || (self.fits[i - 1] == fit && self.places[i - 1] > place))
        {
            self.fits[i] = self.fits[i - 1];
            self.places[i] = self.places[i - 1];
            i -= 1;
        }
        self.fits[i] = fit;
        self.places[i] = place;
        if self.size == self.most {
            self.bar = self.fits[self.most - 1];
        }
    }
}

pub struct FoundNearest {
    pub same_number: BestList,
    pub swapped: BestList,
    pub one_press_too_many: BestList,
    pub one_letter_missed: BestList,
}

impl FoundNearest {
    pub fn new(
        same_number: usize,
        swapped: usize,
        one_press_too_many: usize,
        one_letter_missed: usize,
    ) -> Self {
        Self {
            same_number: BestList::new(same_number),
            swapped: BestList::new(swapped),
            one_press_too_many: BestList::new(one_press_too_many),
            one_letter_missed: BestList::new(one_letter_missed),
        }
    }

    pub fn for_each<F: FnMut(usize)>(&self, mut action: F) {
        for best in [
            &self.same_number,
            &self.swapped,
            &self.one_press_too_many,
            &self.one_letter_missed,
        ] {
            for i in 0..best.size {
                action(best.places[i]);
            }
        }
    }
}

pub struct NearestWords {
    n: usize,
    fit: Vec<f32>,
    best: Vec<f32>,
    after: Vec<f32>,
    in_order: Vec<f32>,
    slipped: Vec<f32>,
}

impl NearestWords {
    pub fn new(reading: &PressReading) -> Self {
        let n = reading.size;
        let fit: Vec<f32> = reading
            .fit
            .iter()
            .map(|&v| (v * NEAREST_STEPS).round_ties_even() / NEAREST_STEPS)
            .collect();
        let mut best = vec![0.0f32; n];
        for p in 0..n {
            let mut m = 0.0f32;
            for l in 0..26 {
                let v = fit[p * 26 + l];
                if v > m {
                    m = v;
                }
            }
            best[p] = m;
        }
        let mut after = vec![0.0f32; n + 1];
        for i in (0..n).rev() {
            after[i] = after[i + 1] + best[i];
        }
        Self {
            n,
            fit,
            best,
            after,
            in_order: vec![0.0; n + 2],
            slipped: vec![0.0; n + 2],
        }
    }

    pub fn search(&mut self, words: &WordsByLetters, found: &mut FoundNearest, offset: usize) {
        self.search_in_order(words.of(self.n), 0, &mut found.same_number, 0.0, |b, place, fit| {
            b.offer(offset + place, fit);
        });
        if self.n >= 2 {
            self.one_slip(words.of(self.n), 2, 2, &mut found.swapped, offset);
        }
        if self.n >= 3 {
            self.one_slip(words.of(self.n - 1), 1, 0, &mut found.one_press_too_many, offset);
        }
        if self.n >= 2 {
            self.one_slip(words.of(self.n + 1), 0, 1, &mut found.one_letter_missed, offset);
        }
    }

    pub fn search_part<F>(
        &mut self,
        words: &WordsByLetters,
        from: usize,
        count: usize,
        found: &mut BestList,
        mut frequency: F,
    ) where
        F: FnMut(usize) -> f32,
    {
        let group = words.of(count);
        let Some(first) = group.first else {
            return;
        };
        let most = frequency(first);
        self.search_in_order(group, from, found, most, |b, place, fit| {
            b.offer(place, fit + frequency(place));
        });
    }

    fn search_in_order<F>(
        &mut self,
        group: &LetterGroup,
        from: usize,
        found: &mut BestList,
        most: f32,
        mut offer: F,
    ) where
        F: FnMut(&mut BestList, usize, f32),
    {
        let count = group.count;
        if count == 0 || group.places.is_empty() {
            return;
        }
        let rest = self.after[from + count];
        self.in_order[0] = 0.0;
        let letters = &group.letters;
        let none = count + 1;
        let mut given_up = none;
        for w in 0..group.places.len() {
            let mut j = group.shared[w] as usize;
            if j >= given_up {
                continue;
            }
            given_up = none;
            let word = w * count;
            while j < count {
                let letter = letters[word + j] as usize;
                let v = self.in_order[j] + self.fit[(from + j) * 26 + letter];
                self.in_order[j + 1] = v;
                let bound = v + (self.after[from + j + 1] - rest) + most;
                j += 1;
                if bound < found.bar {
                    given_up = j;
                    break;
                }
            }
            if given_up == none {
                offer(found, group.places[w], self.in_order[count]);
            }
        }
    }

    fn one_slip(
        &mut self,
        group: &LetterGroup,
        presses_taken: isize,
        letters_taken: isize,
        found: &mut BestList,
        offset: usize,
    ) {
        let count = group.count;
        if count == 0 || group.places.is_empty() {
            return;
        }
        let ahead = presses_taken - letters_taken;
        let swap = letters_taken == 2;
        self.in_order[0] = 0.0;
        self.slipped[0] = if letters_taken == 0 {
            0.0
        } else {
            f32::NEG_INFINITY
        };
        let letters = &group.letters;
        let none = count + 1;
        let mut given_up = none;
        for w in 0..group.places.len() {
            let mut j = group.shared[w] as usize;
            if j >= given_up {
                continue;
            }
            given_up = none;
            let word = w * count;
            while j < count {
                let letter = letters[word + j] as usize;
                let last = if j > 0 {
                    letters[word + j - 1] as isize
                } else {
                    -1
                };
                let here = if j < self.n {
                    self.in_order[j] + self.fit[j * 26 + letter]
                } else {
                    f32::NEG_INFINITY
                };
                let slip = if !swap {
                    if letters_taken == 0 {
                        here
                    } else {
                        self.in_order[j]
                    }
                } else if j == 0 || letter as isize == last {
                    f32::NEG_INFINITY
                } else {
                    self.in_order[j - 1]
                        + self.fit[(j - 1) * 26 + letter]
                        + self.fit[j * 26 + last as usize]
                };
                self.in_order[j + 1] = here;
                let p_idx = j as isize + ahead;
                self.slipped[j + 1] = if p_idx < 0 {
                    slip
                } else {
                    slip.max(self.slipped[j] + self.fit[p_idx as usize * 26 + letter])
                };
                let mut bound = (if j < self.n {
                    here + self.after[j + 1]
                } else {
                    here
                })
                .max(self.slipped[j + 1] + self.after[(j as isize + 1 + ahead) as usize]);
                if swap && j + 1 < self.n {
                    bound = bound.max(
                        self.in_order[j]
                            + self.best[j]
                            + self.fit[(j + 1) * 26 + letter]
                            + self.after[j + 2],
                    );
                }
                j += 1;
                if bound < found.bar {
                    given_up = j;
                    break;
                }
            }
            if given_up == none {
                found.offer(offset + group.places[w], self.slipped[count]);
            }
        }
    }
}

// =========================================================================
// WordOdds (exact port of WordOdds.kt)
// =========================================================================

const PUBLIC_PART: f64 = 0.3;
const BEGINS_ANYWAY: f32 = 0.02;
const ODDS_LEAST: f32 = -69.0;

pub struct WordOdds {
    general: Arc<GeneralWords>,
    listed_words: Arc<ListedWords>,
    mixture: Mixture,
    pub endings: HashMap<String, f32>,
    pub ending_keys: Vec<String>,
}

impl WordOdds {
    pub fn new(
        general: Arc<GeneralWords>,
        listed_words: Arc<ListedWords>,
        mixture: Mixture,
    ) -> Self {
        let marked: Vec<usize> = general
            .texts
            .iter()
            .enumerate()
            .filter(|(_, w)| w.contains('\''))
            .map(|(i, _)| i)
            .collect();
        let all: f64 = marked
            .iter()
            .map(|&i| general.share(Some(i)) as f64)
            .sum();
        let mut endings = HashMap::new();
        let ending_keys: Vec<String> = ["s", "d", "ll", "re", "ve"]
            .into_iter()
            .map(String::from)
            .collect();
        for ending in &ending_keys {
            let suf = format!("'{ending}");
            let sum: f64 = if all > 0.0 {
                marked
                    .iter()
                    .filter(|&&i| general.texts[i].ends_with(&suf))
                    .map(|&i| general.share(Some(i)) as f64 / all)
                    .sum()
            } else {
                0.0
            };
            endings.insert(ending.clone(), sum as f32);
        }
        Self {
            general,
            listed_words,
            mixture,
            endings,
            ending_keys,
        }
    }

    fn clauses_after(&self, previous: &str, personal: &PersonalTypingModel) -> [f32; 6] {
        let public = self.listed_words.subjects_after(self.general.pair_id(previous));
        let anywhere = self.listed_words.subjects;
        let anywhere_sum: f64 = anywhere.iter().sum();
        let words = public.words * PUBLIC_PART * anywhere_sum;
        let seen = 1.0
            + self
                .general
                .subjects
                .iter()
                .map(|s| personal.bigram_count(previous, s) as f64)
                .sum::<f64>();
        let usual = 1.0
            + personal.uses_after(previous) as f64
                * self
                    .general
                    .subjects
                    .iter()
                    .map(|s| personal.word_share(s) as f64)
                    .sum::<f64>();
        let oftener = |here: f64, any: f64| -> f32 {
            let num = seen + if any > 0.0 { words * here / any } else { 0.0 };
            (num / (usual + words)) as f32
        };
        let mut out = [0.0f32; 6];
        for i in 0..5 {
            out[i] = oftener(public.shares[i], anywhere[i]);
        }
        out[5] = oftener(public.shares.iter().sum(), anywhere_sum);
        out
    }

    pub fn after<'a>(
        &'a self,
        previous: &'a str,
        personal: &'a PersonalTypingModel,
        is_typed: bool,
        is_listed: &'a dyn Fn(&str) -> bool,
    ) -> WordOddsAfter<'a> {
        let id = self.general.pair_id(previous);
        let goes_on = self.listed_words.clause_goes_on_after(id);
        WordOddsAfter {
            parent: self,
            previous,
            personal,
            is_typed,
            is_listed,
            id,
            goes_on,
            clauses: None,
        }
    }
}

pub struct WordOddsAfter<'a> {
    parent: &'a WordOdds,
    previous: &'a str,
    personal: &'a PersonalTypingModel,
    is_typed: bool,
    is_listed: &'a dyn Fn(&str) -> bool,
    id: i32,
    goes_on: bool,
    clauses: Option<[f32; 6]>,
}

impl<'a> WordOddsAfter<'a> {
    fn clauses(&mut self) -> &[f32; 6] {
        if self.clauses.is_none() {
            self.clauses = Some(self.parent.clauses_after(self.previous, self.personal));
        }
        self.clauses.as_ref().unwrap()
    }

    pub fn log_of(&mut self, word: &str) -> f32 {
        if let Some(space) = word.find(' ') {
            let first = &word[..space];
            let second = &word[space + 1..];
            let first_odds = self.odds(first, 0.0).ln();
            let mut next = self
                .parent
                .after(first, self.personal, self.is_typed, self.is_listed);
            return ODDS_LEAST.max(first_odds + next.log_of(second));
        }
        ODDS_LEAST.max(self.odds(word, 0.0).ln())
    }

    pub fn log_of_typed(&mut self, word: &str) -> f32 {
        ODDS_LEAST.max(self.odds(word, self.parent.mixture.web_word).ln())
    }

    fn odds(&mut self, word: &str, web_word: f32) -> f32 {
        let place = self.parent.general.place_of(word);
        let mix = &self.parent.mixture;
        let listed = mix.own_pair * self.own_pair(word)
            + mix.own_word * self.own_word(word)
            + mix.general_pair * self.general_pair(place)
            + mix.general_word * self.general_word(word, place)
            + mix.known_word * self.known_word(word, place)
            + web_word * self.parent.general.web_share(word)
            + mix.spelling * self.parent.general.spelling(word, place).exp();
        if !self.is_typed {
            return listed;
        }
        let Some(mark_byte) = word.rfind('\'') else {
            return listed;
        };
        let behind = &word[mark_byte + 1..];
        let front = &word[..mark_byte];
        let mark_char = front.chars().count();
        let ending = self.parent.endings.get(behind).copied().unwrap_or(0.0);
        let sp_from = self.parent.general.spelling_from(word, mark_char + 1).exp();
        listed + self.odds(front, web_word) * (ending + mix.spelling * sp_from)
    }

    fn own_pair(&mut self, word: &str) -> f32 {
        let prev = self.previous;
        let pers = self.personal;
        self.own_divided(word, |w| pers.pair_share(prev, w))
    }

    fn own_word(&mut self, word: &str) -> f32 {
        let h = self.here(word);
        let pers = self.personal;
        h * self.own_divided(word, |w| pers.word_share(w))
    }

    fn own_divided<U: Fn(&str) -> f32>(&mut self, word: &str, uses: U) -> f32 {
        let Some(other) = self.parent.general.with_same_letters(word) else {
            return uses(word);
        };
        let other_owned = other.to_string();
        let is_plain = !word.contains('\'');
        let certain = if is_plain { 0.0 } else { uses(word) };
        let divided = uses(if is_plain { word } else { &other_owned });
        if divided == 0.0 {
            return certain;
        }
        let odds_w = self.general_odds(word);
        let odds_o = self.general_odds(&other_owned);
        certain + divided * odds_w / (odds_w + odds_o)
    }

    fn general_odds(&mut self, word: &str) -> f32 {
        let place = self.parent.general.place_of(word);
        let mix = &self.parent.mixture;
        mix.general_pair * self.general_pair(place)
            + mix.general_word * self.general_word(word, place)
    }

    fn general_pair(&self, place: Option<usize>) -> f32 {
        match place {
            None => 0.0,
            Some(p) => SwipeBigramTable::share_of(
                self.parent
                    .listed_words
                    .pairs
                    .lookup_half_bits(self.id, self.parent.general.pair_id_at(p)),
            ),
        }
    }

    fn general_word(&mut self, word: &str, place: Option<usize>) -> f32 {
        self.here(word) * self.parent.general.share(place)
    }

    fn here(&mut self, word: &str) -> f32 {
        let subject = self.parent.general.subject_of(word);
        if subject < 0 {
            1.0
        } else if self.goes_on && word.contains('\'') {
            BEGINS_ANYWAY
        } else {
            self.clauses()[subject as usize]
        }
    }

    pub fn above_counts(&mut self, word: &str) -> f64 {
        let place = self.parent.general.place_of(word);
        let mix = &self.parent.mixture;
        let gw = self.general_word(word, place);
        let ow = self.own_word(word);
        let op = self.own_pair(word);
        mix.general_word as f64 * (gw - self.parent.general.share(place)) as f64
            + mix.own_word as f64 * (ow - self.personal.word_share(word)) as f64
            + mix.own_pair as f64 * (op - self.personal.pair_share(self.previous, word)) as f64
    }

    fn known_word(&self, word: &str, place: Option<usize>) -> f32 {
        if place.is_none() && (self.is_listed)(word) {
            self.parent.general.known_share
        } else {
            0.0
        }
    }

    pub fn estimates(&mut self, word: &str) -> [f32; 7] {
        let first = word.split(' ').next().unwrap_or(word);
        let place = self.parent.general.place_of(first);
        [
            self.own_pair(first),
            self.own_word(first),
            self.general_pair(place),
            self.general_word(first, place),
            self.known_word(first, place),
            self.parent.general.web_share(first),
            self.parent.general.spelling(first, place).exp(),
        ]
    }
}

// =========================================================================
// BeginningOdds & LiveReading (exact port of BeginningOdds.kt & LiveReading.kt)
// =========================================================================

pub struct OwnBeginnings {
    pub personal: Arc<PersonalTypingModel>,
    pub written: Arc<WordsByBeginning>,
    pub listed: Arc<WordsByBeginning>,
}

pub struct BeginningOdds {
    general: Arc<GeneralWords>,
    listed_words: Arc<ListedWords>,
    mixture: Mixture,
    odds: WordOdds,
    words: Arc<WordsByBeginning>,
    known: Arc<WordsByBeginning>,
    following_offsets: Vec<u32>,
    following_words: Vec<usize>,
}

impl BeginningOdds {
    pub fn new(
        general: Arc<GeneralWords>,
        listed_words: Arc<ListedWords>,
        mixture: Mixture,
    ) -> Self {
        let odds = WordOdds::new(Arc::clone(&general), Arc::clone(&listed_words), mixture);
        let words = Arc::new(WordsByBeginning::of(&general.texts, &general.order, |i| {
            mixture.general_word as f64 * general.share(Some(i)) as f64
        }));
        let known = Arc::new(WordsByBeginning::of(
            &general.known,
            &general.known_order,
            |_| mixture.known_word as f64 * general.known_share as f64,
        ));
        let mut max_id = 0usize;
        listed_words.pairs.for_each_pair(|first, second, _| {
            if first >= 0 && second >= 0 {
                max_id = max_id.max(first as usize + 1).max(second as usize + 1);
            }
        });
        let (following_offsets, following_words) = if max_id == 0 {
            (Vec::new(), Vec::new())
        } else {
            let mut before_counts = vec![0u32; max_id];
            listed_words.pairs.for_each_pair(|first, second, _| {
                if first >= 0 && second >= 0 {
                    before_counts[second as usize] += 1;
                }
            });
            let mut before_offsets = Vec::with_capacity(max_id + 1);
            let mut total_pairs = 0u32;
            for &c in &before_counts {
                before_offsets.push(total_pairs);
                total_pairs += c;
            }
            before_offsets.push(total_pairs);
            let mut before_cursor = before_offsets[..max_id].to_vec();
            let mut before_firsts = vec![0i32; total_pairs as usize];
            listed_words.pairs.for_each_pair(|first, second, _| {
                if first >= 0 && second >= 0 {
                    let s = second as usize;
                    let slot = before_cursor[s] as usize;
                    before_firsts[slot] = first;
                    before_cursor[s] += 1;
                }
            });

            let mut fol_counts = vec![0u32; max_id];
            for &w in &general.order {
                let pid = general.pair_id_at(w);
                if pid >= 0 && (pid as usize) < max_id {
                    let s = before_offsets[pid as usize] as usize;
                    let e = before_offsets[pid as usize + 1] as usize;
                    for &first in &before_firsts[s..e] {
                        fol_counts[first as usize] += 1;
                    }
                }
            }
            let mut fol_offsets = Vec::with_capacity(max_id + 1);
            let mut total_fol = 0u32;
            for &c in &fol_counts {
                fol_offsets.push(total_fol);
                total_fol += c;
            }
            fol_offsets.push(total_fol);
            let mut fol_cursor = fol_offsets[..max_id].to_vec();
            let mut fol_words = vec![0usize; total_fol as usize];
            for &w in &general.order {
                let pid = general.pair_id_at(w);
                if pid >= 0 && (pid as usize) < max_id {
                    let s = before_offsets[pid as usize] as usize;
                    let e = before_offsets[pid as usize + 1] as usize;
                    for &first in &before_firsts[s..e] {
                        let f = first as usize;
                        let slot = fol_cursor[f] as usize;
                        fol_words[slot] = w;
                        fol_cursor[f] += 1;
                    }
                }
            }
            (fol_offsets, fol_words)
        };
        Self {
            general,
            listed_words,
            mixture,
            odds,
            words,
            known,
            following_offsets,
            following_words,
        }
    }

    pub fn own_words(
        &self,
        personal: Arc<PersonalTypingModel>,
        written_words: &[String],
        listed_extra: &[String],
    ) -> Arc<OwnBeginnings> {
        let written = Arc::new(WordsByBeginning::of_sorted(written_words, |i| {
            self.mixture.own_word as f64 * personal.word_share(&written_words[i]) as f64
        }));
        let ord = letter_order_of(listed_extra);
        let listed = Arc::new(WordsByBeginning::of(listed_extra, &ord, |_| {
            self.mixture.known_word as f64 * self.general.known_share as f64
        }));
        Arc::new(OwnBeginnings {
            personal,
            written,
            listed,
        })
    }

    pub fn after(&self, previous: &str, own: &OwnBeginnings) -> Arc<BeginningAfter> {
        let mut lists: Vec<Arc<WordsByBeginning>> = Vec::with_capacity(7);
        lists.push(Arc::clone(&self.words));
        lists.push(Arc::clone(&self.known));
        lists.push(Arc::clone(&own.written));
        lists.push(Arc::clone(&own.listed));
        let id = self.general.pair_id(previous);
        if id >= 0 && (id as usize + 1) < self.following_offsets.len() {
            let s = self.following_offsets[id as usize] as usize;
            let e = self.following_offsets[id as usize + 1] as usize;
            if s < e {
                lists.push(Arc::new(WordsByBeginning::of(
                    &self.general.texts,
                    &self.following_words[s..e],
                    |it| {
                        self.mixture.general_pair as f64
                            * SwipeBigramTable::share_of(
                                self.listed_words
                                    .pairs
                                    .lookup_half_bits(id, self.general.pair_id_at(it)),
                            ) as f64
                    },
                )));
            }
        }
        if let Some(next) = own.personal.words_after.get(previous) {
            lists.push(Arc::new(WordsByBeginning::of_sorted(next, |it| {
                self.mixture.own_pair as f64 * own.personal.pair_share(previous, &next[it]) as f64
            })));
        }
        let mut after_odds = self.odds.after(previous, &own.personal, false, &|_| false);
        let rest = Arc::new(WordsByBeginning::of_sorted(
            &self.general.unlike_their_counts,
            |it| after_odds.above_counts(&self.general.unlike_their_counts[it]),
        ));
        lists.push(rest);
        Arc::new(BeginningAfter {
            general: Arc::clone(&self.general),
            mixture: self.mixture,
            endings: self.odds.endings.clone(),
            lists,
        })
    }
}

pub struct BeginningAfter {
    general: Arc<GeneralWords>,
    mixture: Mixture,
    endings: HashMap<String, f32>,
    lists: Vec<Arc<WordsByBeginning>>,
}

#[derive(Clone)]
pub enum BeginningNode {
    Undivided {
        letters: String,
        spelling: f32,
        begins: f64,
        whole: f64,
        from: Vec<usize>,
        until: Vec<usize>,
    },
    Divided {
        letters: String,
        front: Arc<BeginningNode>,
        spelling_to_mark: f32,
        behind: String,
        spelling: f32,
        of_front: f64,
        begins: f64,
        whole: f64,
    },
}

impl BeginningNode {
    #[inline]
    pub fn letters(&self) -> &str {
        match self {
            Self::Undivided { letters, .. } | Self::Divided { letters, .. } => letters,
        }
    }

    #[inline]
    pub fn begins(&self) -> f64 {
        match self {
            Self::Undivided { begins, .. } | Self::Divided { begins, .. } => *begins,
        }
    }

    #[inline]
    pub fn whole(&self) -> f64 {
        match self {
            Self::Undivided { whole, .. } | Self::Divided { whole, .. } => *whole,
        }
    }

    #[inline]
    fn spelling(&self) -> f32 {
        match self {
            Self::Undivided { spelling, .. } | Self::Divided { spelling, .. } => *spelling,
        }
    }
}

impl BeginningAfter {
    #[inline]
    fn spelled(&self, spelling: f32) -> f64 {
        self.mixture.spelling as f64 * (spelling as f64).exp()
    }

    pub fn start(&self) -> Arc<BeginningNode> {
        let from = vec![0usize; self.lists.len()];
        let until: Vec<usize> = self.lists.iter().map(|l| l.len()).collect();
        self.make_undivided(String::new(), 0.0, from, until)
    }

    fn make_undivided(
        &self,
        letters: String,
        spelling: f32,
        from: Vec<usize>,
        until: Vec<usize>,
    ) -> Arc<BeginningNode> {
        let mut begins = self.spelled(spelling);
        let mut whole = 0.0f64;
        let depth = letters.len();
        for (i, list) in self.lists.iter().enumerate() {
            if from[i] < until[i] {
                begins += list.share(from[i], until[i]);
                let end_whole = list.first(from[i], until[i], depth, b'a');
                whole += list.share(from[i], end_whole);
            }
        }
        Arc::new(BeginningNode::Undivided {
            letters,
            spelling,
            begins,
            whole,
            from,
            until,
        })
    }

    pub fn alone(&self, node: &BeginningNode) -> f64 {
        match node {
            BeginningNode::Undivided { letters, whole, .. } => {
                *whole + self.spelled(self.general.spelling(letters, self.general.place_of(letters)))
            }
            BeginningNode::Divided {
                letters,
                front,
                whole,
                of_front,
                ..
            } => {
                let front_chars = front.letters().chars().count();
                *whole
                    + *of_front
                        * self.spelled(self.general.spelling_from(letters, front_chars + 1))
                    + self.spelled(self.general.spelling(letters, self.general.place_of(letters)))
            }
        }
    }

    fn make_divided(
        &self,
        front: Arc<BeginningNode>,
        spelling_to_mark: f32,
        behind: String,
        spelling: f32,
    ) -> Arc<BeginningNode> {
        let letters = format!("{}'{behind}", front.letters());
        let of_front = self.alone(&front);
        let mut begins_listed = 0.0f64;
        let mut whole_listed = 0.0f64;
        for list in &self.lists {
            for (k, &v) in &list.with_apostrophe {
                if k.starts_with(&letters) {
                    begins_listed += v;
                }
                if k == &letters {
                    whole_listed += v;
                }
            }
        }
        let behind_part = if behind.is_empty() {
            1.0
        } else {
            let end_sum: f64 = self
                .endings
                .iter()
                .filter(|(k, _)| k.starts_with(&behind))
                .map(|(_, &v)| v as f64)
                .sum();
            end_sum + self.spelled(spelling - spelling_to_mark)
        };
        let begins = self.spelled(spelling) + begins_listed + of_front * behind_part;
        let whole = whole_listed
            + of_front * (self.endings.get(&behind).copied().unwrap_or(0.0) as f64);
        Arc::new(BeginningNode::Divided {
            letters,
            front,
            spelling_to_mark,
            behind,
            spelling,
            of_front,
            begins,
            whole,
        })
    }

    pub fn with_letter(&self, node: &Arc<BeginningNode>, letter: usize) -> Arc<BeginningNode> {
        let spelling = node.spelling() + self.general.next_letter_log(node.letters(), letter);
        if letter == APOSTROPHE {
            return self.make_divided(Arc::clone(node), spelling, String::new(), spelling);
        }
        let ch_byte = b'a' + letter as u8;
        let ch = ch_byte as char;
        match node.as_ref() {
            BeginningNode::Undivided {
                letters,
                from,
                until,
                ..
            } => {
                let depth = letters.len();
                let mut next_from = Vec::with_capacity(self.lists.len());
                let mut next_until = Vec::with_capacity(self.lists.len());
                for (i, list) in self.lists.iter().enumerate() {
                    let f = list.first(from[i], until[i], depth, ch_byte);
                    let u = list.first(f, until[i], depth, ch_byte + 1);
                    next_from.push(f);
                    next_until.push(u);
                }
                let mut next_letters = letters.clone();
                next_letters.push(ch);
                self.make_undivided(next_letters, spelling, next_from, next_until)
            }
            BeginningNode::Divided {
                front,
                spelling_to_mark,
                behind,
                ..
            } => {
                let mut next_behind = behind.clone();
                next_behind.push(ch);
                self.make_divided(Arc::clone(front), *spelling_to_mark, next_behind, spelling)
            }
        }
    }
}

const LIVE_KEPT: usize = 30;
const LIVE_LEAST: f64 = 1e-30;

#[derive(Clone)]
struct LiveCandidate {
    beginning: Arc<BeginningNode>,
    touch: f32,
    number: f32,
}

pub struct LiveReading {
    after: Arc<BeginningAfter>,
    touches: Arc<TouchChances>,
    rule: WhileTyping,
    presses: Vec<TapPress>,
    fits: Vec<[f32; APOSTROPHE + 1]>,
    kept: Vec<Vec<LiveCandidate>>,
    most_gained: f32,
}

impl LiveReading {
    pub fn new(after: Arc<BeginningAfter>, touches: Arc<TouchChances>, rule: WhileTyping) -> Self {
        let start = after.start();
        let start_num = (start.begins() + rule.whole as f64 * start.whole() + LIVE_LEAST).ln() as f32;
        Self {
            after,
            touches,
            rule,
            presses: Vec::new(),
            fits: Vec::new(),
            kept: vec![vec![LiveCandidate {
                beginning: start,
                touch: 0.0,
                number: start_num,
            }]],
            most_gained: (1.0 + rule.whole).ln(),
        }
    }

    fn make_cand(&self, beginning: Arc<BeginningNode>, touch: f32) -> LiveCandidate {
        let number = touch
            + (beginning.begins() + self.rule.whole as f64 * beginning.whole() + LIVE_LEAST).ln()
                as f32;
        LiveCandidate {
            beginning,
            touch,
            number,
        }
    }

    pub fn read(
        &mut self,
        typed: &[TapPress],
        on_screen: &str,
        may_change: bool,
    ) -> Result<String, String> {
        let on_screen_chars: Vec<char> = on_screen.chars().collect();
        if typed.is_empty() || on_screen_chars.len() != typed.len() - 1 {
            return Err(format!(
                "{} presses behind {} letters",
                typed.len(),
                on_screen_chars.len()
            ));
        }
        let mut same = 0usize;
        let max_same = self.presses.len().min(typed.len() - 1);
        while same < max_same && self.presses[same] == typed[same] {
            same += 1;
        }
        while self.presses.len() > same {
            self.presses.pop();
            self.fits.pop();
            self.kept.pop();
        }
        let mut weighed: Vec<LiveCandidate> = Vec::new();
        for k in same..typed.len() {
            let prefix: String = on_screen_chars[..k].iter().collect();
            weighed = self.add(&typed[k], &prefix)?;
        }
        let best = &weighed[0];
        let stays = weighed
            .iter()
            .find(|c| c.beginning.letters().starts_with(on_screen))
            .unwrap_or(best);
        let chosen = if may_change && best.number - stays.number > self.rule.lead {
            best
        } else {
            stays
        };
        Ok(chosen.beginning.letters().to_string())
    }

    fn add(&mut self, press: &TapPress, on_screen: &str) -> Result<Vec<LiveCandidate>, String> {
        let key = press.ch.to_ascii_lowercase();
        let mut fit = [0.0f32; APOSTROPHE + 1];
        let is_certain = key == '\'' || press.is_certain();
        if is_certain {
            let k_idx = letter_index(key as u8);
            for (letter, slot) in fit.iter_mut().enumerate() {
                if letter != k_idx {
                    *slot = PRESS_IMPOSSIBLE;
                }
            }
        } else {
            let pt = press
                .point
                .ok_or_else(|| "PLACE_OF_PRESS_NOT_KNOWN".to_string())?;
            self.touches.of_point(pt, &mut fit, 0);
        }
        let mut before = self.kept.last().unwrap().clone();
        if !before.iter().any(|c| c.beginning.letters() == on_screen) {
            before.push(self.candidate_for(on_screen));
        }
        let mut next: Vec<LiveCandidate> = Vec::new();
        let mut best = BestList::new(LIVE_KEPT);
        let certain_only = [letter_index(key as u8)];
        let all_letters: [usize; 26] = std::array::from_fn(|i| i);
        let letters_slice: &[usize] = if is_certain {
            &certain_only
        } else {
            &all_letters
        };
        for cand in &before {
            let is_screen = cand.beginning.letters() == on_screen;
            for &added in letters_slice {
                if cand.number + self.most_gained + fit[added] < best.bar && !is_screen {
                    continue;
                }
                let next_beg = self.after.with_letter(&cand.beginning, added);
                let nc = self.make_cand(next_beg, cand.touch + fit[added]);
                best.offer(next.len(), nc.number);
                next.push(nc);
            }
        }
        next.sort_by(|a, b| b.number.total_cmp(&a.number));
        self.presses.push(press.clone());
        self.fits.push(fit);
        self.kept
            .push(next.iter().take(LIVE_KEPT).cloned().collect());
        Ok(next)
    }

    fn candidate_for(&self, letters: &str) -> LiveCandidate {
        let mut cur = self.kept[0][0].clone();
        for (k, ch) in letters.chars().enumerate() {
            let idx = letter_index(ch as u8);
            let next_beg = self.after.with_letter(&cur.beginning, idx);
            cur = self.make_cand(next_beg, cur.touch + self.fits[k][idx]);
        }
        cur
    }
}

// =========================================================================
// MeantWord (exact port of MeantWord.kt)
// =========================================================================

const MOST_BEHIND: f32 = 12.0;
const RANK_WEIGHT: f32 = 0.7;
const HALVES: usize = 5;
const PAIRS: usize = 12;

const SCORED_EVIDENCE: [Evidence; 4] = [
    Evidence::ScoredBehind,
    Evidence::ScoredFirst,
    Evidence::ScoredSecond,
    Evidence::ScoredLater,
];
const UNKNOWN_EVIDENCE: [Evidence; 3] = [
    Evidence::TypedUnknown,
    Evidence::TypedUnknownLetters,
    Evidence::TypedUnknownSpelling,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordReading {
    pub word: String,
    pub evidence: Vec<f32>,
    pub lead: f32,
}

impl WordReading {
    #[inline]
    pub fn get(&self, kind: Evidence) -> f32 {
        self.evidence[kind as usize]
    }
}

pub struct OwnWords {
    pub words: Vec<String>,
    pub letters: WordsByLetters,
}

impl OwnWords {
    pub fn new(words: Vec<String>) -> Self {
        let ord = letter_order_of(&words);
        let letters = WordsByLetters::new(&words, &ord);
        Self { words, letters }
    }
}

#[derive(Debug, Clone)]
pub struct ScoredForRule {
    pub word: String,
    pub score: f32,
    pub place: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ChosenWord {
    pub word: String,
    pub other: Option<String>,
    pub margin: Option<f32>,
    pub chance: f32,
}

pub struct MeantWordQuestion<'a> {
    pub typed: &'a str,
    pub on_screen: &'a str,
    pub presses: &'a [TapPress],
    pub touches: &'a TouchChances,
    pub keys: RuleKeys,
    pub previous: &'a str,
    pub is_known: bool,
    pub are_typed: &'a dyn Fn(&str) -> bool,
    pub scored: &'a [ScoredForRule],
    pub fronts: &'a [WordReading],
    pub joined: &'a [WordReading],
    pub short_for: &'a HashMap<String, String>,
    pub never: &'a HashSet<String>,
    pub personal: &'a PersonalTypingModel,
    pub own: &'a OwnWords,
    pub is_listed: &'a dyn Fn(&str) -> bool,
    pub is_person_name: &'a dyn Fn(&str) -> bool,
    pub may_be_meant: &'a dyn Fn(&str) -> bool,
}

pub struct MeantWord {
    general: Arc<GeneralWords>,
    rule: MeantWordRule,
    odds: WordOdds,
    general_letters: WordsByLetters,
    known_letters: WordsByLetters,
}

impl MeantWord {
    pub fn new(
        general: Arc<GeneralWords>,
        listed_words: Arc<ListedWords>,
        rule: MeantWordRule,
    ) -> Self {
        let odds = WordOdds::new(Arc::clone(&general), listed_words, rule.odds);
        let general_letters = WordsByLetters::new(&general.texts, &general.offered_order());
        let known_letters = WordsByLetters::new(&general.known, &general.known_offered_order());
        Self {
            general,
            rule,
            odds,
            general_letters,
            known_letters,
        }
    }

    pub fn is_ending(&self, s: &str) -> bool {
        self.odds.endings.contains_key(s)
    }

    pub fn likelier_spelling(
        &self,
        word: &str,
        previous: &str,
        personal: &PersonalTypingModel,
    ) -> String {
        let Some(other) = self.general.with_same_letters(word) else {
            return word.to_string();
        };
        let mut after = self.odds.after(previous, personal, false, &|_| false);
        if after.log_of(other) > after.log_of(word) {
            other.to_string()
        } else {
            word.to_string()
        }
    }

    pub fn estimates(
        &self,
        word: &str,
        previous: &str,
        personal: &PersonalTypingModel,
        is_listed: &dyn Fn(&str) -> bool,
    ) -> [f32; 7] {
        let mut after = self.odds.after(previous, personal, false, is_listed);
        after.estimates(word)
    }

    pub fn choose(
        &self,
        q: &MeantWordQuestion<'_>,
        mut readings: Option<&mut Vec<WordReading>>,
    ) -> ChosenWord {
        let mut reading = PressReading::new(q.typed, q.presses, q.touches);
        let mut nearest = NearestWords::new(&reading);
        let has_apostrophe = q.typed.contains('\'');
        let mut after = self
            .odds
            .after(q.previous, q.personal, has_apostrophe, q.is_listed);
        let weights = *self.rule.weights(q.keys);
        let rule_lead = self.rule.lead;
        let mut evidence = [0.0f32; EVIDENCE_COUNT];
        let mut seen: HashSet<String> = HashSet::new();

        let is_unknown = !(if q.on_screen == q.typed {
            q.is_known
        } else {
            (q.is_listed)(q.on_screen)
        }) && self.general.with_same_letters(q.on_screen).is_none();

        let mut on_screen_number = 0.0f32;
        let mut other: Option<String> = None;
        #[allow(unused_assignments)]
        let mut other_rank = f32::NEG_INFINITY;
        let mut other_number = 0.0f32;
        let mut other_lead = 0.0f32;
        let mut all_odds = 0.0f64;
        let mut most = f32::NEG_INFINITY;

        let spells = |letters: &str, word: &str| -> bool {
            word == letters || (!letters.contains('\'') && letters_only(word) == letters)
        };
        let miss_only_space = |words: &str| -> bool {
            words.contains(' ') && (q.are_typed)(&words.replace(' ', ""))
        };
        let is_on_the_same_keys = |word: &str| -> bool {
            q.on_screen == q.typed && !word.contains(' ') && (q.are_typed)(&letters_only(word))
        };
        let lead_over = |word: &str| -> f32 {
            if q.never.contains(word) {
                f32::INFINITY
            } else if spells(q.on_screen, word) || is_on_the_same_keys(word) {
                0.0
            } else if is_unknown && miss_only_space(word) {
                -rule_lead
            } else {
                rule_lead
            }
        };
        let may_be = |word: &str| -> bool {
            (!has_apostrophe || word.contains('\'')) && (q.may_be_meant)(word)
        };

        let typed_len_f = q.typed.chars().count() as f32;

        macro_rules! finish_word {
            ($word_str:expr) => {{
                let word_s: &str = $word_str;
                let mut num = 0.0f32;
                for i in 0..EVIDENCE_COUNT {
                    num += weights[i] * evidence[i];
                }
                let lead = lead_over(word_s);
                if word_s == q.on_screen {
                    on_screen_number = num;
                } else if lead.is_finite() {
                    let rank = if lead == 0.0 { num } else { num - rule_lead };
                    if rank > other_rank {
                        other = Some(word_s.to_string());
                        #[allow(unused_assignments)]
                        {
                            other_rank = rank;
                        }
                        other_number = num;
                        other_lead = lead;
                    }
                }
                if num > most {
                    all_odds *= ((most - num) as f64).exp();
                    most = num;
                }
                all_odds += ((num - most) as f64).exp();
                seen.insert(word_s.to_string());
                if let Some(ref mut list) = readings {
                    list.push(WordReading {
                        word: word_s.to_string(),
                        evidence: evidence.to_vec(),
                        lead,
                    });
                }
                evidence.fill(0.0);
            }};
        }

        macro_rules! fill_touched {
            () => {{
                evidence[Evidence::Touch as usize] = reading.touch;
                evidence[Evidence::Swapped as usize] = reading.swapped as f32;
                evidence[Evidence::Extra as usize] = reading.extra as f32;
                evidence[Evidence::Missed as usize] = reading.missed as f32;
                evidence[Evidence::SlipsPerLetter as usize] =
                    (reading.swapped + reading.extra + reading.missed) as f32 / typed_len_f;
                evidence[Evidence::SpaceOnLetter as usize] = reading.on_space as f32;
            }};
        }

        macro_rules! fill_scored {
            ($sc:expr, $top_val:expr) => {{
                let sc_ref: &ScoredForRule = $sc;
                evidence[Evidence::ScoredBehind as usize] = MOST_BEHIND.min(sc_ref.score - $top_val);
                match sc_ref.place {
                    None => {}
                    Some(0) => evidence[Evidence::ScoredFirst as usize] = 1.0,
                    Some(1) => evidence[Evidence::ScoredSecond as usize] = 1.0,
                    Some(_) => evidence[Evidence::ScoredLater as usize] = 1.0,
                }
            }};
        }

        macro_rules! weigh_word {
            ($word_str:expr, $extra_fn:expr) => {{
                let w: &str = $word_str;
                if !seen.contains(w) && (w == q.on_screen || may_be(w)) {
                    let align_target = q.short_for.get(w).map(String::as_str).unwrap_or(w);
                    if reading.align(align_target) {
                        fill_touched!();
                        evidence[Evidence::Odds as usize] = after.log_of(w);
                        if spells(q.typed, w) {
                            evidence[Evidence::Typed as usize] = 1.0;
                        }
                        if w.contains(' ') {
                            evidence[Evidence::TwoWords as usize] = 1.0;
                        }
                        if (q.is_person_name)(w) {
                            evidence[Evidence::Person as usize] = 1.0;
                        }
                        $extra_fn(&mut evidence);
                        finish_word!(w);
                    }
                }
            }};
        }

        // 1. weighTyped
        {
            let word = q.typed;
            let spelled = reading.align(word);
            debug_assert!(spelled, "TYPED_LETTERS_DO_NOT_FIT_THEMSELVES");
            fill_touched!();
            evidence[Evidence::Odds as usize] = after.log_of_typed(word);
            evidence[Evidence::Typed as usize] = 1.0;
            if !q.is_known {
                let wlen = word.chars().count() as f32;
                evidence[Evidence::TypedUnknown as usize] = 1.0;
                evidence[Evidence::TypedUnknownLetters as usize] = wlen;
                evidence[Evidence::TypedUnknownSpelling as usize] =
                    self.general.spelling(word, self.general.place_of(word)) / (wlen + 1.0);
            }
            if (q.is_person_name)(word) {
                evidence[Evidence::Person as usize] = 1.0;
            }
            if let Some(sc) = q
                .scored
                .iter()
                .find(|it| it.word == word || (q.is_known && spells(word, &it.word)))
            {
                let top_all = q
                    .scored
                    .iter()
                    .map(|it| it.score)
                    .fold(f32::INFINITY, f32::min);
                fill_scored!(sc, top_all);
            }
            let after_apos = word.rsplit_once('\'').map_or(word, |(_, b)| b);
            if self.odds.endings.contains_key(after_apos) {
                if let Some(front) = q.fronts.first() {
                    for kind in SCORED_EVIDENCE.iter().chain(UNKNOWN_EVIDENCE.iter()) {
                        evidence[*kind as usize] = front.get(*kind);
                    }
                }
            }
            finish_word!(word);
        }

        // 2. Joined and front apostrophe readings
        for jr in q.joined {
            let word = letters_of(&jr.word);
            if word.contains('\'') && (q.is_listed)(&word) {
                weigh_word!(&word, |ev: &mut [f32; EVIDENCE_COUNT]| {
                    for kind in SCORED_EVIDENCE {
                        ev[kind as usize] = jr.get(kind);
                    }
                });
            }
        }
        let behind = q.typed.rsplit_once('\'').map_or(q.typed, |(_, b)| b);
        let matching_endings: Vec<&str> = self
            .odds
            .ending_keys
            .iter()
            .filter(|e| e.len() == behind.len())
            .map(String::as_str)
            .collect();
        for front in q.fronts {
            let fl = letters_of(&front.word);
            for ending in &matching_endings {
                let combined = format!("{fl}'{ending}");
                weigh_word!(&combined, |ev: &mut [f32; EVIDENCE_COUNT]| {
                    for kind in SCORED_EVIDENCE {
                        ev[kind as usize] = front.get(kind);
                    }
                });
            }
        }

        // 3. One-letter shortFor
        let mut short_keys: Vec<&str> = q.short_for.keys().map(String::as_str).collect();
        short_keys.sort_unstable();
        for w in short_keys {
            weigh_word!(w, |_: &mut [f32; EVIDENCE_COUNT]| {});
        }

        // 4. Scorer candidates (+ same-letter apostrophe twins)
        let top = q
            .scored
            .iter()
            .map(|it| it.score)
            .fold(None::<f32>, |acc, s| Some(acc.map_or(s, |a| a.min(s))))
            .unwrap_or(0.0);
        for sc in q.scored {
            weigh_word!(&sc.word, |ev: &mut [f32; EVIDENCE_COUNT]| {
                ev[Evidence::ScoredBehind as usize] = MOST_BEHIND.min(sc.score - top);
                match sc.place {
                    None => {}
                    Some(0) => ev[Evidence::ScoredFirst as usize] = 1.0,
                    Some(1) => ev[Evidence::ScoredSecond as usize] = 1.0,
                    Some(_) => ev[Evidence::ScoredLater as usize] = 1.0,
                }
            });
            if let Some(twin) = self.general.with_same_letters(&sc.word) {
                if self.general.offers(twin) {
                    weigh_word!(twin, |ev: &mut [f32; EVIDENCE_COUNT]| {
                        ev[Evidence::ScoredBehind as usize] = MOST_BEHIND.min(sc.score - top);
                        match sc.place {
                            None => {}
                            Some(0) => ev[Evidence::ScoredFirst as usize] = 1.0,
                            Some(1) => ev[Evidence::ScoredSecond as usize] = 1.0,
                            Some(_) => ev[Evidence::ScoredLater as usize] = 1.0,
                        }
                    });
                }
            }
        }

        // 5. NearestWords on general + own + known
        let mut near = FoundNearest::new(30, 8, 15, 15);
        nearest.search(&self.general_letters, &mut near, 0);
        nearest.search(&q.own.letters, &mut near, self.general.texts.len());
        let mut near_places = Vec::with_capacity(68);
        near.for_each(|p| near_places.push(p));
        let gen_len = self.general.texts.len();
        for p in near_places {
            let w = if p < gen_len {
                self.general.texts[p].as_str()
            } else {
                q.own.words[p - gen_len].as_str()
            };
            weigh_word!(w, |_: &mut [f32; EVIDENCE_COUNT]| {});
        }

        let mut known_found = FoundNearest::new(12, 8, 6, 6);
        nearest.search(&self.known_letters, &mut known_found, 0);
        let mut known_places = Vec::with_capacity(32);
        known_found.for_each(|p| known_places.push(p));
        for p in known_places {
            weigh_word!(self.general.known[p].as_str(), |_: &mut [f32; EVIDENCE_COUNT]| {});
        }

        // 6. Missed-space pairs
        let scored_pairs: Vec<&ScoredForRule> = q
            .scored
            .iter()
            .filter(|it| miss_only_space(&it.word))
            .collect();
        let pairs = self.find_pairs(&reading, &mut nearest);
        for pair in &pairs {
            let sp_match = if miss_only_space(pair) {
                let p_space = pair.find(' ');
                scored_pairs.iter().find(|it| it.word.find(' ') == p_space).copied()
            } else {
                None
            };
            weigh_word!(pair.as_str(), |ev: &mut [f32; EVIDENCE_COUNT]| {
                if let Some(sc) = sp_match {
                    ev[Evidence::ScoredBehind as usize] = MOST_BEHIND.min(sc.score - top);
                    match sc.place {
                        None => {}
                        Some(0) => ev[Evidence::ScoredFirst as usize] = 1.0,
                        Some(1) => ev[Evidence::ScoredSecond as usize] = 1.0,
                        Some(_) => ev[Evidence::ScoredLater as usize] = 1.0,
                    }
                }
            });
        }

        // 7. Always weigh on_screen
        weigh_word!(q.on_screen, |_: &mut [f32; EVIDENCE_COUNT]| {});
        debug_assert!(
            seen.contains(q.on_screen),
            "LETTERS_ON_SCREEN_DO_NOT_FIT_THE_PRESSES"
        );

        let margin = other.as_ref().map(|_| other_number - other_lead - on_screen_number);
        let changes =
            margin.map_or(false, |m| m > 0.0 || q.never.contains(q.on_screen));
        let chosen_num = if changes {
            other_number
        } else {
            on_screen_number
        };
        let word = if changes {
            other.clone().unwrap()
        } else {
            q.on_screen.to_string()
        };
        ChosenWord {
            word,
            other,
            margin,
            chance: (((chosen_num - most) as f64).exp() / all_odds) as f32,
        }
    }

    fn find_pairs(&self, reading: &PressReading, nearest: &mut NearestWords) -> Vec<String> {
        let n = reading.size;
        if n < 2 {
            return Vec::new();
        }
        let mut left: Vec<Option<BestList>> = (0..=n).map(|_| None).collect();
        let mut right: Vec<Option<BestList>> = (0..=n).map(|_| None).collect();
        for k in 1..n {
            let mut lb = BestList::new(HALVES);
            nearest.search_part(&self.general_letters, 0, k, &mut lb, |p| {
                -RANK_WEIGHT * (self.general.rank_at(p) as f32 + 3.0).ln()
            });
            left[k] = Some(lb);
            let mut rb = BestList::new(HALVES);
            nearest.search_part(&self.general_letters, k, n - k, &mut rb, |p| {
                -RANK_WEIGHT * (self.general.rank_at(p) as f32 + 3.0).ln()
            });
            right[k] = Some(rb);
        }
        let mut pairs = BestList::new(PAIRS);
        for k in 1..n {
            for low in 0..=1usize {
                if low == 1 && (k + 1 >= n || !reading.above_space[k]) {
                    continue;
                }
                let a = left[k].as_ref().unwrap();
                let b = right[k + low].as_ref().unwrap();
                for i in 0..a.size {
                    for j in 0..b.size {
                        let code = ((k * 2 + low) * HALVES + i) * HALVES + j;
                        pairs.offer(code, a.fit_at(i) + b.fit_at(j));
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(pairs.size);
        for p in 0..pairs.size {
            let code = pairs.places[p];
            let low = (code / (HALVES * HALVES)) % 2;
            let k = code / (HALVES * HALVES * 2);
            let a = left[k].as_ref().unwrap().places[(code / HALVES) % HALVES];
            let b = right[k + low].as_ref().unwrap().places[code % HALVES];
            out.push(format!("{} {}", self.general.texts[a], self.general.texts[b]));
        }
        out
    }
}

/// Checks if two characters count as the same letter (case-insensitive or both apostrophes).
#[inline]
pub fn is_same_letter(one: char, other: char) -> bool {
    one.eq_ignore_ascii_case(&other)
        || one.to_lowercase().eq(other.to_lowercase())
        || (is_apostrophe(one) && is_apostrophe(other))
}

#[inline]
pub fn with_case_of(other: char, ch: char) -> char {
    if other.is_uppercase() {
        ch.to_ascii_uppercase()
    } else {
        ch.to_ascii_lowercase()
    }
}

pub fn touched_letters(word: &str, presses: &[TapPress]) -> String {
    if presses.is_empty() {
        return word.to_string();
    }
    word.chars()
        .enumerate()
        .map(|(i, wch)| {
            let key = presses[i].key_char();
            if is_same_letter(key, wch) {
                wch
            } else {
                with_case_of(wch, key)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_git_blob_version_matches_git_hash_object() {
        // Known git blob hash of "hello\n": ce013625030ba8dba906f756967f9e9ca394464a
        assert_eq!(MeantWordRule::version_of("hello\n"), "ce013625030b");
    }

    #[test]
    fn touch_chances_normal_cdf_matches_reference() {
        assert!((TouchChances::below(0.0) - 0.5).abs() < 1e-6);
        assert!((TouchChances::below(1.96) - 0.9750021).abs() < 1e-5);
        assert!((TouchChances::below(-1.96) - 0.0249979).abs() < 1e-5);
    }

    #[test]
    fn press_reading_aligns_exact_swap_extra_and_missed() {
        let geom = Arc::new(KeyGeometry::qwerty_classic());
        let touches = TouchChances::new(
            Arc::clone(&geom),
            geom.key_x,
            geom.key_y,
            Spread { x: 0.0265, y: 0.1533 },
            0.02,
        );
        let mut pr = PressReading::new("teh", &[], &touches);
        assert!(pr.align("the"));
        assert_eq!(pr.swapped, 1);
        assert_eq!(pr.extra, 0);
        assert_eq!(pr.missed, 0);

        let mut pr2 = PressReading::new("thhe", &[], &touches);
        assert!(pr2.align("the"));
        assert_eq!(pr2.extra, 1);

        let mut pr3 = PressReading::new("te", &[], &touches);
        assert!(pr3.align("the"));
        assert_eq!(pr3.missed, 1);
    }
}
