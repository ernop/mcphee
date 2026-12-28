use crate::origins::OriginsData;
use crate::spec::McPheeSpec;
use crate::text::{match_word_case, spelling_key};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct RootEntry {
    pub code: String,
    pub deep: String,
    pub ancestry: String,
}

#[derive(Debug, Clone)]
pub struct VerbInfl {
    pub past: String,
    pub part: String,
    pub pres3: String,
    pub gerund: String,
}

#[derive(Debug, Clone)]
pub struct AdjInfl {
    pub comp: String,
    pub sup: String,
}

#[derive(Debug, Clone)]
struct SurfaceSlot {
    lemma: String,
    pos: String,
    slot: String,
}

#[derive(Debug, Clone)]
struct SenseRecord {
    pos: String,
    gloss: String,
    members: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ThesaurusData {
    pub roots: HashMap<String, RootEntry>,
    pub verbs: HashMap<String, VerbInfl>,
    pub nouns: HashMap<String, String>,
    pub adjs: HashMap<String, AdjInfl>,
    surface_to_slots: HashMap<String, Vec<SurfaceSlot>>,
    senses: Vec<SenseRecord>,
    by_word: HashMap<String, Vec<usize>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordAncestry {
    pub code: String,
    pub label: String,
    pub group: String,
    pub germanic: bool,
    pub deep_code: String,
    pub deep_label: String,
    pub ancestry: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynonymItem {
    pub text: String,
    pub lemma: String,
    pub code: String,
    pub label: String,
    pub deep_code: String,
    pub ancestry: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynonymGroup {
    pub id: String,
    pub label: String,
    pub items: Vec<SynonymItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynonymSense {
    pub pos: String,
    pub pos_label: String,
    pub gloss: String,
    pub slot: String,
    pub groups: Vec<SynonymGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynonymLookupResult {
    pub word: String,
    pub lemma: String,
    pub slot: String,
    pub slot_label: String,
    pub origin: Option<WordAncestry>,
    pub senses: Vec<SynonymSense>,
}

fn is_aux_participle(w: &str) -> bool {
    matches!(
        w,
        "be" | "am"
            | "is"
            | "are"
            | "was"
            | "were"
            | "been"
            | "being"
            | "have"
            | "has"
            | "had"
            | "having"
            | "get"
            | "gets"
            | "got"
            | "gotten"
    )
}

fn is_noun_determiner(w: &str) -> bool {
    matches!(
        w,
        "the"
            | "a"
            | "an"
            | "this"
            | "that"
            | "these"
            | "those"
            | "my"
            | "your"
            | "his"
            | "her"
            | "its"
            | "our"
            | "their"
            | "some"
            | "many"
            | "few"
            | "several"
            | "all"
            | "both"
            | "no"
    )
}

fn stratum_for_origin_code(code: &str) -> &'static str {
    match code {
        "oe" | "on" | "gm" => "germanic",
        "fr" | "la" => "romance",
        "gr" => "greek",
        _ => "other",
    }
}

const STRATA_ORDER: [(&str, &str); 4] = [
    ("germanic", "Germanic"),
    ("romance", "Latin / French"),
    ("greek", "Greek"),
    ("other", "Other"),
];

fn pos_label(pos: &str) -> &str {
    match pos {
        "n" => "noun",
        "v" => "verb",
        "a" => "adj",
        "r" => "adv",
        other => other,
    }
}

fn slot_label(slot: &str) -> &'static str {
    match slot {
        "past" => "past tense",
        "part" => "past participle",
        "pres3" => "3rd person",
        "gerund" => "present participle",
        "plural" => "plural",
        "comp" => "comparative",
        "sup" => "superlative",
        _ => "",
    }
}

#[inline]
fn is_ascii_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
}

fn regular_inflect(lemma: &str, pos: &str, slot: &str) -> String {
    if lemma.is_empty() || slot == "base" {
        return lemma.to_string();
    }
    let mut rev = lemma.chars().rev();
    let Some(last) = rev.next() else {
        return lemma.to_string();
    };
    let prev = rev.next();
    let cons_y_stem = if last == 'y' && prev.map_or(false, |c| !is_ascii_vowel(c)) {
        lemma.strip_suffix('y')
    } else {
        None
    };

    if pos == "v" {
        if slot == "past" || slot == "part" {
            if last == 'e' {
                return format!("{lemma}d");
            }
            if let Some(stem) = cons_y_stem {
                return format!("{stem}ied");
            }
            return format!("{lemma}ed");
        }
        if slot == "pres3" {
            if lemma.ends_with("sh")
                || lemma.ends_with("ch")
                || matches!(last, 's' | 'x' | 'z' | 'o')
            {
                return format!("{lemma}es");
            }
            if let Some(stem) = cons_y_stem {
                return format!("{stem}ies");
            }
            return format!("{lemma}s");
        }
        if slot == "gerund" {
            if let Some(stem) = lemma.strip_suffix("ie") {
                return format!("{stem}ying");
            }
            if last == 'e' && !matches!(prev, Some('e' | 'y' | 'o')) {
                if let Some(stem) = lemma.strip_suffix('e') {
                    return format!("{stem}ing");
                }
            }
            return format!("{lemma}ing");
        }
    } else if pos == "n" && slot == "plural" {
        if lemma.ends_with("sh") || lemma.ends_with("ch") || matches!(last, 's' | 'x' | 'z') {
            return format!("{lemma}es");
        }
        if let Some(stem) = cons_y_stem {
            return format!("{stem}ies");
        }
        return format!("{lemma}s");
    } else if pos == "a" {
        if slot == "comp" {
            if last == 'e' {
                return format!("{lemma}r");
            }
            if let Some(stem) = cons_y_stem {
                return format!("{stem}ier");
            }
            return format!("{lemma}er");
        }
        if slot == "sup" {
            if last == 'e' {
                return format!("{lemma}st");
            }
            if let Some(stem) = cons_y_stem {
                return format!("{stem}iest");
            }
            return format!("{lemma}est");
        }
    }
    lemma.to_string()
}

impl ThesaurusData {
    pub fn parse(text: &str) -> Self {
        let mut roots = HashMap::with_capacity(32_768);
        let mut verbs = HashMap::with_capacity(8_192);
        let mut nouns = HashMap::with_capacity(8_192);
        let mut adjs = HashMap::with_capacity(4_096);
        let mut surface_to_slots: HashMap<String, Vec<SurfaceSlot>> = HashMap::with_capacity(65_536);
        let mut senses: Vec<SenseRecord> = Vec::with_capacity(32_768);
        let mut by_word: HashMap<String, Vec<usize>> = HashMap::with_capacity(32_768);

        let mut add_surface = |surface: &str, lemma: &str, pos: &str, slot: &str| {
            if surface.is_empty() {
                return;
            }
            let list = surface_to_slots.entry(surface.to_string()).or_default();
            if list
                .iter()
                .any(|e| e.lemma == lemma && e.pos == pos && e.slot == slot)
            {
                return;
            }
            list.push(SurfaceSlot {
                lemma: lemma.to_string(),
                pos: pos.to_string(),
                slot: slot.to_string(),
            });
        };

        let mut section = "";
        for raw in text.lines() {
            let line = raw.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "[roots]" {
                section = "roots";
                continue;
            }
            if line == "[infl]" {
                section = "infl";
                continue;
            }
            if line == "[senses]" {
                section = "senses";
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            match section {
                "roots" => {
                    if parts.len() < 3 || parts[0].is_empty() {
                        continue;
                    }
                    let code = parts[1];
                    let deep = if parts[2].is_empty() { code } else { parts[2] };
                    let ancestry = parts.get(3).copied().unwrap_or("");
                    roots.insert(
                        parts[0].to_string(),
                        RootEntry {
                            code: code.to_string(),
                            deep: deep.to_string(),
                            ancestry: ancestry.to_string(),
                        },
                    );
                }
                "infl" => {
                    if parts.len() < 3 || parts[1].is_empty() {
                        continue;
                    }
                    let kind = parts[0];
                    let lem = parts[1];
                    if kind == "v" {
                        let past = parts.get(2).copied().unwrap_or("");
                        let part = parts.get(3).copied().unwrap_or("");
                        let pres3 = parts.get(4).copied().unwrap_or("");
                        let gerund = parts.get(5).copied().unwrap_or("");
                        verbs.insert(
                            lem.to_string(),
                            VerbInfl {
                                past: past.to_string(),
                                part: part.to_string(),
                                pres3: pres3.to_string(),
                                gerund: gerund.to_string(),
                            },
                        );
                        add_surface(lem, lem, "v", "base");
                        add_surface(past, lem, "v", "past");
                        add_surface(part, lem, "v", "part");
                        add_surface(pres3, lem, "v", "pres3");
                        add_surface(gerund, lem, "v", "gerund");
                    } else if kind == "n" {
                        let pl = parts[2];
                        if !pl.is_empty() {
                            nouns.insert(lem.to_string(), pl.to_string());
                            add_surface(lem, lem, "n", "base");
                            add_surface(pl, lem, "n", "plural");
                        }
                    } else if kind == "a" {
                        let comp = parts.get(2).copied().unwrap_or("");
                        let sup = parts.get(3).copied().unwrap_or("");
                        adjs.insert(
                            lem.to_string(),
                            AdjInfl {
                                comp: comp.to_string(),
                                sup: sup.to_string(),
                            },
                        );
                        add_surface(lem, lem, "a", "base");
                        add_surface(comp, lem, "a", "comp");
                        add_surface(sup, lem, "a", "sup");
                    }
                }
                "senses" => {
                    let stype = parts[0];
                    if stype == "S" && parts.len() >= 4 {
                        let mems: Vec<String> = parts[3]
                            .split(',')
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                        if mems.len() < 2 {
                            continue;
                        }
                        let sense_idx = senses.len();
                        for m in &mems {
                            by_word.entry(m.clone()).or_default().push(sense_idx);
                        }
                        senses.push(SenseRecord {
                            pos: parts[1].to_string(),
                            gloss: parts[2].to_string(),
                            members: mems,
                        });
                    } else if stype == "D" && parts.len() >= 5 {
                        let head = parts[1];
                        let alts: Vec<String> = parts[4]
                            .split(',')
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                        if head.is_empty() || alts.is_empty() {
                            continue;
                        }
                        let sense_idx = senses.len();
                        senses.push(SenseRecord {
                            pos: parts[2].to_string(),
                            gloss: parts[3].to_string(),
                            members: alts,
                        });
                        by_word.entry(head.to_string()).or_default().push(sense_idx);
                    }
                }
                _ => {}
            }
        }

        Self {
            roots,
            verbs,
            nouns,
            adjs,
            surface_to_slots,
            senses,
            by_word,
        }
    }

    pub fn inflect_lemma(&self, lemma: &str, pos: &str, slot: &str) -> String {
        if lemma.is_empty() || slot == "base" {
            return lemma.to_string();
        }
        if pos == "v" {
            if let Some(v) = self.verbs.get(lemma) {
                match slot {
                    "past" if !v.past.is_empty() => return v.past.clone(),
                    "part" if !v.part.is_empty() => return v.part.clone(),
                    "pres3" if !v.pres3.is_empty() => return v.pres3.clone(),
                    "gerund" if !v.gerund.is_empty() => return v.gerund.clone(),
                    _ => {}
                }
            }
        } else if pos == "n" && slot == "plural" {
            if let Some(pl) = self.nouns.get(lemma) {
                return pl.clone();
            }
        } else if pos == "a" {
            if let Some(a) = self.adjs.get(lemma) {
                if slot == "comp" && !a.comp.is_empty() {
                    return a.comp.clone();
                }
                if slot == "sup" && !a.sup.is_empty() {
                    return a.sup.clone();
                }
                return lemma.to_string();
            }
        }
        regular_inflect(lemma, pos, slot)
    }

    fn resolve_surface_candidates(&self, lower: &str, prev_word_lower: &str) -> Vec<SurfaceSlot> {
        let prefer_part = !prev_word_lower.is_empty() && is_aux_participle(prev_word_lower);
        let raw = self.surface_to_slots.get(lower).cloned().unwrap_or_default();
        let mut by_lemma_pos: Vec<(String, SurfaceSlot)> = Vec::new();
        for item in raw {
            let key = format!("{}|{}", item.lemma, item.pos);
            if let Some((_, existing)) = by_lemma_pos.iter_mut().find(|(k, _)| *k == key) {
                if item.pos == "v"
                    && ((existing.slot == "past" && item.slot == "part")
                        || (existing.slot == "part" && item.slot == "past"))
                {
                    existing.slot = if prefer_part {
                        "part".to_string()
                    } else {
                        "past".to_string()
                    };
                }
            } else {
                by_lemma_pos.push((key, item));
            }
        }
        let mut out: Vec<SurfaceSlot> = by_lemma_pos.into_iter().map(|(_, v)| v).collect();

        if self.by_word.contains_key(lower) {
            let has_base = out.iter().any(|c| c.lemma == lower && c.slot == "base");
            if !has_base {
                let has_part =
                    prefer_part && out.iter().any(|c| c.pos == "v" && c.slot == "part");
                let base_cand = SurfaceSlot {
                    lemma: lower.to_string(),
                    pos: "*".to_string(),
                    slot: "base".to_string(),
                };
                if has_part {
                    out.push(base_cand);
                } else {
                    out.insert(0, base_cand);
                }
            }
        }

        if out.is_empty() {
            let mut fallbacks: Vec<(String, &str, &str)> = Vec::new();
            let v_slot = if prefer_part { "part" } else { "past" };
            let char_len = lower.chars().count();
            if char_len > 4 {
                if let Some(stem) = lower.strip_suffix("ied") {
                    fallbacks.push((format!("{stem}y"), "v", v_slot));
                }
                if let Some(stem) = lower.strip_suffix("ed") {
                    fallbacks.push((stem.to_string(), "v", v_slot));
                    if let Some(stem_e) = lower.strip_suffix('d') {
                        fallbacks.push((stem_e.to_string(), "v", v_slot));
                    }
                }
            }
            if char_len > 5 {
                if let Some(stem) = lower.strip_suffix("ing") {
                    fallbacks.push((stem.to_string(), "v", "gerund"));
                    fallbacks.push((format!("{stem}e"), "v", "gerund"));
                }
            }
            if char_len > 4 {
                if let Some(stem) = lower.strip_suffix("ies") {
                    fallbacks.push((format!("{stem}y"), "n", "plural"));
                    fallbacks.push((format!("{stem}y"), "v", "pres3"));
                }
                if let Some(stem) = lower.strip_suffix("es") {
                    fallbacks.push((stem.to_string(), "n", "plural"));
                    fallbacks.push((stem.to_string(), "v", "pres3"));
                }
            }
            if char_len > 3 && !lower.ends_with("ss") {
                if let Some(stem) = lower.strip_suffix('s') {
                    fallbacks.push((stem.to_string(), "n", "plural"));
                    fallbacks.push((stem.to_string(), "v", "pres3"));
                }
            }
            for (stem, pos, slot) in fallbacks {
                if self.by_word.contains_key(&stem) || self.roots.contains_key(&stem) {
                    out.push(SurfaceSlot {
                        lemma: stem,
                        pos: pos.to_string(),
                        slot: slot.to_string(),
                    });
                    break;
                }
            }
        }

        if out.is_empty() {
            out.push(SurfaceSlot {
                lemma: lower.to_string(),
                pos: "*".to_string(),
                slot: "base".to_string(),
            });
        }
        out
    }

    pub fn word_ancestry(
        &self,
        spec: &McPheeSpec,
        origins: Option<&OriginsData>,
        word: &str,
    ) -> Option<WordAncestry> {
        let lower = spelling_key(word);
        if lower.is_empty() {
            return None;
        }
        let mut root_entry = self.roots.get(&lower);
        if root_entry.is_none() {
            if let Some(slots) = self.surface_to_slots.get(&lower) {
                for sl in slots {
                    if let Some(r) = self.roots.get(&sl.lemma) {
                        root_entry = Some(r);
                        break;
                    }
                }
            }
        }
        let base_info = origins.and_then(|o| o.word_origin(spec, word));
        let code = root_entry
            .filter(|r| !r.code.is_empty())
            .map(|r| r.code.as_str())
            .or_else(|| base_info.map(|b| b.code.as_str()))
            .unwrap_or("");
        let meta = if code.is_empty() {
            None
        } else {
            spec.origin_meta.get(code)
        };
        if meta.is_none() && root_entry.is_none() {
            return None;
        }
        let deep_code = root_entry
            .filter(|r| !r.deep.is_empty())
            .map(|r| r.deep.as_str())
            .unwrap_or(code);
        let deep_meta = if deep_code.is_empty() {
            None
        } else {
            spec.origin_meta.get(deep_code)
        };
        Some(WordAncestry {
            code: code.to_string(),
            label: meta.map(|m| m.label.clone()).unwrap_or_else(|| code.to_string()),
            group: meta.map(|m| m.group.clone()).unwrap_or_else(|| "ot".to_string()),
            germanic: meta.map_or(false, |m| m.germanic),
            deep_code: deep_code.to_string(),
            deep_label: deep_meta
                .map(|m| m.label.clone())
                .unwrap_or_else(|| deep_code.to_string()),
            ancestry: root_entry.map(|r| r.ancestry.clone()).unwrap_or_default(),
        })
    }

    pub fn lookup_synonyms<F>(
        &self,
        spec: &McPheeSpec,
        origins: Option<&OriginsData>,
        word: &str,
        prev_word: &str,
        rank_of: F,
    ) -> Option<SynonymLookupResult>
    where
        F: Fn(&str) -> Option<u32>,
    {
        let lower = spelling_key(word);
        if lower.is_empty() {
            return None;
        }
        let prev_lower = prev_word.to_ascii_lowercase();
        let candidates = self.resolve_surface_candidates(&lower, &prev_lower);

        let prefer_part = !prev_lower.is_empty() && is_aux_participle(&prev_lower);
        let prefer_noun = !prev_lower.is_empty() && is_noun_determiner(&prev_lower);

        let mut primary = &candidates[0];
        let mut best_primary_score: i32 = -1;
        for c in &candidates {
            let match_count = self
                .by_word
                .get(&c.lemma)
                .map(|list| {
                    list.iter()
                        .filter(|&&si| c.pos == "*" || self.senses[si].pos == c.pos)
                        .count() as i32
                })
                .unwrap_or(0);
            if match_count == 0 {
                continue;
            }
            let mut score = match_count * 10;
            if prefer_part && c.pos == "v" && c.slot == "part" {
                score += 100;
            }
            if prefer_noun && c.pos == "n" {
                score += 50;
            }
            if !prefer_part && c.lemma == lower && c.slot == "base" {
                score += 15;
            }
            if score > best_primary_score {
                best_primary_score = score;
                primary = c;
            }
        }

        struct RawSense {
            pos: String,
            gloss: String,
            slot: String,
            members: Vec<String>,
        }
        let mut raw_senses: Vec<RawSense> = Vec::new();
        for cand in &candidates {
            let Some(list) = self.by_word.get(&cand.lemma) else {
                continue;
            };
            for &si in list {
                let s_rec = &self.senses[si];
                if cand.pos != "*" && s_rec.pos != cand.pos {
                    continue;
                }
                let alts: Vec<String> = s_rec
                    .members
                    .iter()
                    .filter(|m| m.as_str() != cand.lemma && m.as_str() != lower)
                    .cloned()
                    .collect();
                if alts.is_empty() {
                    continue;
                }
                raw_senses.push(RawSense {
                    pos: s_rec.pos.clone(),
                    gloss: s_rec.gloss.clone(),
                    slot: cand.slot.clone(),
                    members: alts,
                });
            }
        }

        struct MergedSense {
            pos: String,
            gloss: String,
            slot: String,
            members: Vec<String>,
            member_set: HashSet<String>,
        }
        let mut merged: Vec<MergedSense> = Vec::new();
        for cur in raw_senses {
            let cur_set: HashSet<String> = cur.members.iter().cloned().collect();
            let target_idx = merged.iter().position(|ex| {
                if ex.pos != cur.pos || ex.slot != cur.slot {
                    return false;
                }
                let overlap = cur_set.iter().filter(|w| ex.member_set.contains(*w)).count();
                let min_size = cur_set.len().min(ex.member_set.len());
                min_size > 0
                    && ((overlap as f64 / min_size as f64) >= 0.45 || cur.gloss == ex.gloss)
            });
            if let Some(ti) = target_idx {
                let target = &mut merged[ti];
                for w in cur.members {
                    if target.member_set.insert(w.clone()) {
                        target.members.push(w);
                    }
                }
                if (target.gloss.is_empty()
                    || target.gloss == "plain-English Germanic alternative")
                    && !cur.gloss.is_empty()
                {
                    target.gloss = cur.gloss;
                }
            } else {
                merged.push(MergedSense {
                    pos: cur.pos,
                    gloss: cur.gloss,
                    slot: cur.slot,
                    members: cur.members,
                    member_set: cur_set,
                });
            }
        }

        let rank_score = |w: &str| -> u32 { rank_of(w).unwrap_or(999_999) };

        let mut out_senses = Vec::new();
        for ms in merged {
            let mut buckets: HashMap<&str, Vec<SynonymItem>> = HashMap::new();
            for &(id, _) in &STRATA_ORDER {
                buckets.insert(id, Vec::new());
            }
            let mut seen_surface: HashSet<String> = HashSet::new();
            seen_surface.insert(lower.clone());

            let mut sorted_mems = ms.members;
            sorted_mems.sort_by(|a, b| rank_score(a).cmp(&rank_score(b)).then_with(|| a.cmp(b)));

            for lem in sorted_mems {
                let inflected = self.inflect_lemma(&lem, &ms.pos, &ms.slot);
                if inflected.is_empty() || !seen_surface.insert(inflected.clone()) {
                    continue;
                }
                let styled = match_word_case(word, &inflected);
                let anc = self.word_ancestry(spec, origins, &lem);
                let code = anc
                    .as_ref()
                    .map(|a| a.code.clone())
                    .unwrap_or_else(|| "ot".to_string());
                let stratum = stratum_for_origin_code(&code);
                buckets.get_mut(stratum).unwrap().push(SynonymItem {
                    text: styled,
                    lemma: lem,
                    code: code.clone(),
                    label: anc
                        .as_ref()
                        .map(|a| a.label.clone())
                        .unwrap_or_else(|| "Other".to_string()),
                    deep_code: anc.as_ref().map(|a| a.deep_code.clone()).unwrap_or(code),
                    ancestry: anc.map(|a| a.ancestry).unwrap_or_default(),
                });
            }

            let mut groups = Vec::new();
            for &(id, label) in &STRATA_ORDER {
                let items = buckets.remove(id).unwrap_or_default();
                if !items.is_empty() {
                    groups.push(SynonymGroup {
                        id: id.to_string(),
                        label: label.to_string(),
                        items,
                    });
                }
            }
            if !groups.is_empty() {
                out_senses.push(SynonymSense {
                    pos_label: pos_label(&ms.pos).to_string(),
                    pos: ms.pos,
                    gloss: ms.gloss,
                    slot: ms.slot,
                    groups,
                });
            }
        }

        out_senses.sort_by(|a, b| {
            let div = b.groups.len().cmp(&a.groups.len());
            if div != std::cmp::Ordering::Equal {
                return div;
            }
            let cnt_a: usize = a.groups.iter().map(|g| g.items.len()).sum();
            let cnt_b: usize = b.groups.iter().map(|g| g.items.len()).sum();
            cnt_b.cmp(&cnt_a)
        });

        let origin = self
            .word_ancestry(spec, origins, &primary.lemma)
            .or_else(|| self.word_ancestry(spec, origins, word));

        Some(SynonymLookupResult {
            word: word.to_string(),
            lemma: primary.lemma.clone(),
            slot: primary.slot.clone(),
            slot_label: slot_label(&primary.slot).to_string(),
            origin,
            senses: out_senses,
        })
    }

    /// Re-classifies LLM-suggested contextual synonyms through McPhee's verified origin tables.
    pub fn normalize_contextual_synonyms(
        &self,
        spec: &McPheeSpec,
        origins: Option<&OriginsData>,
        target_word: &str,
        raw_payload: &serde_json::Value,
    ) -> Vec<SynonymGroup> {
        let mut raw_words: Vec<String> = Vec::new();
        let mut collect_arr = |arr: &[serde_json::Value]| {
            for v in arr {
                if let Some(s) = v.as_str() {
                    raw_words.push(s.to_string());
                } else if let Some(s) = v.get("text").and_then(|t| t.as_str()) {
                    raw_words.push(s.to_string());
                }
            }
        };
        if let Some(arr) = raw_payload.as_array() {
            collect_arr(arr);
        } else if let Some(obj) = raw_payload.as_object() {
            for k in ["germanic", "romance", "latin", "french", "greek", "other", "synonyms"] {
                if let Some(arr) = obj.get(k).and_then(|v| v.as_array()) {
                    collect_arr(arr);
                }
            }
        }

        let lower_target = spelling_key(target_word);
        let mut buckets: HashMap<&str, Vec<SynonymItem>> = HashMap::new();
        for &(id, _) in &STRATA_ORDER {
            buckets.insert(id, Vec::new());
        }
        let mut seen: HashSet<String> = HashSet::new();
        seen.insert(lower_target);

        for item in raw_words {
            let cleaned = item.trim();
            if cleaned.is_empty() || !is_simple_synonym_phrase(cleaned) {
                continue;
            }
            let key = cleaned.to_ascii_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            let first_word = key.split([' ', '-']).next().unwrap_or(&key);
            let anc = self.word_ancestry(spec, origins, first_word);
            let code = anc
                .as_ref()
                .map(|a| a.code.clone())
                .unwrap_or_else(|| "ot".to_string());
            let stratum = stratum_for_origin_code(&code);
            buckets.get_mut(stratum).unwrap().push(SynonymItem {
                text: match_word_case(target_word, cleaned),
                lemma: first_word.to_string(),
                code: code.clone(),
                label: anc
                    .as_ref()
                    .map(|a| a.label.clone())
                    .unwrap_or_else(|| "Unknown".to_string()),
                deep_code: anc.as_ref().map(|a| a.deep_code.clone()).unwrap_or(code),
                ancestry: anc.map(|a| a.ancestry).unwrap_or_default(),
            });
        }

        let mut groups = Vec::new();
        for &(id, label) in &STRATA_ORDER {
            let items = buckets.remove(id).unwrap_or_default();
            if !items.is_empty() {
                groups.push(SynonymGroup {
                    id: id.to_string(),
                    label: label.to_string(),
                    items,
                });
            }
        }
        groups
    }
}

fn is_simple_synonym_phrase(s: &str) -> bool {
    let mut parts = s.split(|c| c == ' ' || c == '-');
    let Some(first) = parts.next() else {
        return false;
    };
    if first.is_empty() || !first.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    match parts.next() {
        None => true,
        Some(second) => {
            !second.is_empty()
                && second.bytes().all(|b| b.is_ascii_alphabetic())
                && parts.next().is_none()
        }
    }
}

pub fn parse_json_block_from_llm_text(raw_text: &str) -> Option<serde_json::Value> {
    let trimmed = raw_text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut candidate = trimmed;
    if let Some(fence_start) = trimmed.find("```") {
        let after_fence = &trimmed[fence_start + 3..];
        let body_start = after_fence
            .find('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let body = &after_fence[body_start..];
        if let Some(fence_end) = body.find("```") {
            candidate = body[..fence_end].trim();
        }
    }
    if let (Some(fb), Some(lb)) = (candidate.find('{'), candidate.rfind('}')) {
        if lb > fb {
            candidate = &candidate[fb..=lb];
        }
    }
    serde_json::from_str(candidate).ok()
}
