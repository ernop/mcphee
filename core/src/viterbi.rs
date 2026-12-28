use crate::spec::McPheeSpec;
use crate::text::{edit_distance, polish_pronoun_i, with_first_capital};
use serde::{Deserialize, Serialize};

#[inline]
fn is_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Noisy-channel edit cost in bits for `observed -> candidate` (lower = more likely typo).
pub fn channel_cost(spec: &McPheeSpec, observed: &str, candidate: &str) -> f64 {
    if observed == candidate {
        return 0.0;
    }
    let v = &spec.viterbi;
    let cc = &v.channel_costs;
    let ab = observed.as_bytes();
    let bb = candidate.as_bytes();
    let la = ab.len();
    let lb = bb.len();
    if la.abs_diff(lb) > 2 {
        return cc.fallback;
    }
    if observed.replace('\'', "") == candidate.replace('\'', "") {
        return cc.apostrophe;
    }

    let d = edit_distance(observed, candidate);
    if d == 1 {
        let mut p = 0usize;
        while p < la && p < lb && ab[p] == bb[p] {
            p += 1;
        }
        if la == lb {
            if p + 1 < la && ab[p] == bb[p + 1] && ab[p + 1] == bb[p] {
                return cc.transposition;
            }
            let ca = ab[p];
            let cb = bb[p];
            let kd = spec.qwerty_dist(ca, cb);
            if kd <= v.near_key_dist {
                return cc.near_sub;
            }
            if is_vowel(ca) && is_vowel(cb) {
                return cc.vowel_sub;
            }
            if kd <= v.med_key_dist {
                return cc.med_sub;
            }
            return cc.far_sub;
        }
        let longer = if la > lb { ab } else { bb };
        let extra_ch = longer[p];
        let prev_ch = if p > 0 { Some(longer[p - 1]) } else { None };
        let next_ch = if p + 1 < longer.len() {
            Some(longer[p + 1])
        } else {
            None
        };
        if prev_ch == Some(extra_ch) || next_ch == Some(extra_ch) {
            return cc.doubled_letter;
        }
        if extra_ch == b'\'' {
            return cc.apostrophe;
        }
        if prev_ch.map_or(false, |c| spec.qwerty_dist(extra_ch, c) <= v.near_key_dist)
            || next_ch.map_or(false, |c| spec.qwerty_dist(extra_ch, c) <= v.near_key_dist)
        {
            return cc.near_ins_del;
        }
        return cc.other_ins_del;
    }
    if d == 2 {
        return cc.edit2;
    }
    cc.fallback
}

pub fn style_phrase_rewrite(original_text: &str, phrase_lower: &str) -> String {
    let mut out = if is_phrase_initial_cap(original_text) {
        with_first_capital(phrase_lower)
    } else {
        phrase_lower.to_string()
    };
    if original_text.contains('\u{2019}') && out.contains('\'') {
        out = out.replace('\'', "\u{2019}");
    }
    polish_pronoun_i(&out)
}

fn is_phrase_initial_cap(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    // Matches /^[A-Z][a-z'\u2019]*/ (first letter capital, next char if alphabetic is not upper)
    match chars.next() {
        None => true,
        Some(c) => !c.is_ascii_uppercase(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViterbiHypothesis {
    pub text: String,
    pub words: Vec<String>,
    pub score: f64,
    pub char_edits: usize,
    pub space_edits: usize,
}

#[derive(Debug, Clone)]
pub struct ContextualRankResult {
    pub suggestions: Vec<String>,
    pub best: String,
    pub margin: f64,
    pub confident: bool,
}
