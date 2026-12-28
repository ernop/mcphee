use crate::utf16::SpanMapper;
use harper_brill::UPOS;
use harper_core::linting::{LintGroup, LintKind, Suggestion};
use harper_core::parsers::PlainEnglish;
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe, Location};
use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarperIssueDto {
    /// UTF-16 start offset in the input String.
    pub start: usize,
    /// UTF-16 end offset (exclusive) in the input String.
    pub end: usize,
    pub rule: String,
    pub kind: String,
    pub message: String,
    pub suggestions: Vec<String>,
}

pub const HARPER_AUTO_RULES: &[&str] = &[
    "ItsPredicateContraction",
    "ItsContraction",
    "ModalOf",
    "AnA",
    "LetsConfusion",
    "TheMy",
    "CommaFixes",
    "PronounVerbAgreement",
    "SimplePastToPastParticiple",
    "Holidays",
    "ThereToTheir",
    "TheirToThere",
    "TheirToTheyre",
    "TheyreToTheir",
];

pub fn is_harper_auto_rule(rule: &str) -> bool {
    HARPER_AUTO_RULES.contains(&rule)
}

struct Checker {
    profile: &'static str,
    linter: Option<LintGroup>,
    /// Stores only `(fnv1a_64_hash, byte_len, code_place)` — never retains raw user draft text in memory.
    failed: Option<(u64, usize, String)>,
}

fn text_fingerprint(text: &str) -> (u64, usize) {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    (h, text.len())
}

impl Checker {
    const fn new(profile: &'static str) -> Self {
        Self {
            profile,
            linter: None,
            failed: None,
        }
    }
}

static DICT: OnceLock<Arc<FstDictionary>> = OnceLock::new();
static CHECKER_STANDARD: Mutex<Checker> = Mutex::new(Checker::new("standard"));
static CHECKER_CASUAL: Mutex<Checker> = Mutex::new(Checker::new("casual"));
static CHECKER_STRICT: Mutex<Checker> = Mutex::new(Checker::new("strict"));
static CHECKER_SCORING: Mutex<Checker> = Mutex::new(Checker::new("standard"));

fn shared_dict() -> Arc<FstDictionary> {
    DICT.get_or_init(FstDictionary::curated).clone()
}

pub fn warm_up() {
    let _ = shared_dict();
}

pub fn version() -> &'static str {
    "harper-core-3.2"
}

fn char_to_utf16_offsets(text: &str) -> Vec<usize> {
    let mut map = Vec::with_capacity(text.chars().count() + 1);
    let mut u16_pos = 0usize;
    for ch in text.chars() {
        map.push(u16_pos);
        u16_pos += ch.len_utf16();
    }
    map.push(u16_pos);
    map
}

fn apply_suggestion_text(orig: &[char], suggestion: &Suggestion) -> Option<String> {
    match suggestion {
        Suggestion::ReplaceWith(chars) => Some(chars.iter().collect()),
        Suggestion::Remove => Some(String::new()),
        Suggestion::InsertAfter(chars) => {
            let mut s: String = orig.iter().collect();
            s.extend(chars.iter());
            Some(s)
        }
    }
}

fn build_linter(profile: &str) -> LintGroup {
    let mut group = LintGroup::new_curated(shared_dict(), Dialect::American);
    let always_off = [
        "SpellCheck",
        "Spelling",
        "Spaces",
        "NoFrenchSpaces",
        "SplitWords",
        "MergeWords",
        "SentenceCapitalization",
        "CapitalizePersonalPronouns",
        "Dashes",
        "EnDash",
        "EmDash",
        "NumericRangeEnDash",
        "UseEllipsisCharacter",
        "EllipsisLength",
        "LongSentences",
        "OxfordComma",
        "NoOxfordComma",
        "UnclosedQuotes",
        "BoringWords",
        "AvoidCurses",
        "OrthographicConsistency",
        "Readability",
        "UseTitleCase",
        "UseCommaInsteadOfSemicolon",
        "ExpandMemoryShorthands",
        "WrongNegative",
        "FindOut",
        "MassNouns",
        "Overall",
        "RedundantThat",
        "ThatWhich",
    ];
    for name in always_off {
        group.config.set_rule_enabled(name, false);
    }
    if profile != "strict" {
        let non_formal_off = [
            "AvoidAndAlso",
            "CompoundNouns",
            "DiscourseMarkers",
            "QuantifierNeedsOf",
            "Gonna",
            "Gotta",
            "Wanna",
            "ExpandThough",
            "ExpandWith",
            "ExpandPeople",
            "ExpandFavourite",
            "ExpandTimeShorthands",
            "ByTheWay",
            "AsSoonAsPossible",
            "OkToOkay",
            "Informal",
            "Slang",
        ];
        for name in non_formal_off {
            group.config.set_rule_enabled(name, false);
        }
    }
    group
}

fn checker_for_profile(profile: &str) -> &'static Mutex<Checker> {
    match profile {
        "casual" => &CHECKER_CASUAL,
        "strict" => &CHECKER_STRICT,
        _ => &CHECKER_STANDARD,
    }
}

/// Runs `work`. On panic, returns only the source file and line (never the panic message,
/// which may quote user text).
pub fn catch_panic<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    thread_local! {
        static CATCHING: Cell<bool> = const { Cell::new(false) };
        static PLACE: Cell<Option<String>> = const { Cell::new(None) };
    }
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let earlier = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if CATCHING.get() {
                PLACE.set(info.location().map(code_place));
            } else {
                earlier(info);
            }
        }));
    });
    let outer = CATCHING.replace(true);
    let result = panic::catch_unwind(AssertUnwindSafe(work));
    CATCHING.set(outer);
    result.map_err(|_| PLACE.take().unwrap_or_else(|| "unknown place".to_string()))
}

fn code_place(location: &Location) -> String {
    let file = location.file();
    let in_crate = file
        .split_once("/registry/src/")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map_or(file, |(_, rest)| rest);
    format!("{in_crate}:{}", location.line())
}

fn check<T>(
    checker: &Mutex<Checker>,
    text: &str,
    work: impl FnOnce(&mut LintGroup) -> T,
) -> Result<T, String> {
    let (fp_hash, fp_len) = text_fingerprint(text);
    let mut checker = checker.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, _, place)) = checker
        .failed
        .as_ref()
        .filter(|(h, l, _)| *h == fp_hash && *l == fp_len)
    {
        return Err(place.clone());
    }
    let result = catch_panic(|| {
        let mut linter = checker
            .linter
            .take()
            .unwrap_or_else(|| build_linter(checker.profile));
        let result = work(&mut linter);
        checker.linter = Some(linter);
        result
    });
    if let Err(place) = &result {
        checker.failed = Some((fp_hash, fp_len, place.clone()));
    }
    result
}

pub fn list_rule_names() -> Vec<String> {
    let group = LintGroup::new_curated(shared_dict(), Dialect::American);
    let mut names: Vec<String> = group.all_descriptions().keys().map(|s| s.to_string()).collect();
    names.sort();
    names
}

fn add_pos_its_predicate_lints(doc: &Document, u16_map: &[usize], out: &mut Vec<HarperIssueDto>) {
    let source = doc.get_source();
    let tokens = doc.get_tokens();
    let word_indices: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter_map(|(idx, t)| if t.kind.is_word() { Some(idx) } else { None })
        .collect();

    for wi in 0..word_indices.len() {
        let tidx = word_indices[wi];
        let tok = &tokens[tidx];
        let raw = tok.get_str(source);
        if raw != "its" && raw != "Its" {
            continue;
        }
        let s_u16 = u16_map[tok.span.start.min(source.len())];
        let e_u16 = u16_map[tok.span.end.min(source.len())];
        if out.iter().any(|existing| existing.start == s_u16 && existing.end == e_u16) {
            continue;
        }

        let prev_boundary = if wi == 0 {
            true
        } else {
            let prev_tidx = word_indices[wi - 1];
            tokens[prev_tidx + 1..tidx]
                .iter()
                .any(|t| t.kind.is_punctuation() || t.kind.is_newline())
        };

        let mut prev_is_verb = false;
        if !prev_boundary {
            let prev_tok = &tokens[word_indices[wi - 1]];
            let prev_low = prev_tok.get_str(source).to_ascii_lowercase();
            let prev_pos = prev_tok.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);
            prev_is_verb = matches!(prev_pos, Some(UPOS::VERB));
            let prev_is_clause_conj = matches!(
                prev_low.as_str(),
                "like"
                    | "because"
                    | "since"
                    | "though"
                    | "although"
                    | "while"
                    | "if"
                    | "unless"
                    | "until"
                    | "that"
                    | "what"
                    | "when"
                    | "where"
                    | "so"
                    | "but"
                    | "and"
                    | "or"
            );
            let prev_is_poss_cue = !prev_is_clause_conj
                && (matches!(prev_pos, Some(UPOS::ADP | UPOS::DET))
                    || matches!(
                        prev_low.as_str(),
                        "of" | "for"
                            | "from"
                            | "with"
                            | "without"
                            | "in"
                            | "into"
                            | "on"
                            | "by"
                            | "at"
                            | "to"
                            | "about"
                            | "through"
                            | "under"
                            | "over"
                            | "within"
                            | "against"
                            | "despite"
                            | "via"
                            | "the"
                            | "a"
                            | "an"
                            | "this"
                            | "these"
                            | "those"
                    ));
            if prev_is_poss_cue {
                continue;
            }
        }

        if wi + 1 >= word_indices.len() {
            continue;
        }
        let mut clause_words: Vec<usize> = Vec::with_capacity(4);
        for k in (wi + 1)..word_indices.len().min(wi + 5) {
            let prev_ti = word_indices[k - 1];
            let cur_ti = word_indices[k];
            if tokens[prev_ti + 1..cur_ti]
                .iter()
                .any(|t| t.kind.is_punctuation() || t.kind.is_newline())
            {
                break;
            }
            clause_words.push(cur_ti);
        }
        if clause_words.is_empty() {
            continue;
        }

        let first = &tokens[clause_words[0]];
        let first_low = first.get_str(source).to_ascii_lowercase();
        let first_pos = first.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);

        if first_low == "own" || first_low == "only" {
            continue;
        }

        let direct_non_possessive = matches!(
            first_low.as_str(),
            "all" | "about" | "around" | "like" | "ok" | "okay" | "alright"
        );

        let mut idx = 0usize;
        let mut saw_adv = false;
        while !direct_non_possessive && idx < clause_words.len() && idx < 2 {
            let t = &tokens[clause_words[idx]];
            let low = t.get_str(source).to_ascii_lowercase();
            let pos = t.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);
            if matches!(
                low.as_str(),
                "not"
                    | "never"
                    | "already"
                    | "always"
                    | "still"
                    | "just"
                    | "actually"
                    | "basically"
                    | "probably"
                    | "definitely"
                    | "literally"
                    | "almost"
                    | "really"
                    | "quite"
                    | "kinda"
                    | "sorta"
                    | "less"
                    | "more"
                    | "pretty"
                    | "so"
                    | "too"
                    | "very"
                    | "much"
                    | "way"
                    | "super"
            ) || matches!(pos, Some(UPOS::ADV | UPOS::PART))
            {
                saw_adv = true;
                idx += 1;
            } else {
                break;
            }
        }

        let matches_predicate = if direct_non_possessive {
            true
        } else if idx < clause_words.len() {
            let head = &tokens[clause_words[idx]];
            let head_low = head.get_str(source).to_ascii_lowercase();
            let head_pos = head.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);
            let head_is_det_or_pron = saw_adv
                && (matches!(head_pos, Some(UPOS::DET | UPOS::PRON))
                    || matches!(
                        head_low.as_str(),
                        "a" | "an"
                            | "the"
                            | "my"
                            | "your"
                            | "our"
                            | "their"
                            | "this"
                            | "that"
                            | "these"
                            | "those"
                            | "no"
                    ));
            if head_is_det_or_pron {
                true
            } else {
                let ambiguous_noun_head = head.kind.is_noun() && !saw_adv && prev_is_verb;
                let head_is_adj_or_pred = !ambiguous_noun_head
                    && (matches!(head_pos, Some(UPOS::ADJ | UPOS::VERB | UPOS::AUX))
                        || (head.kind.is_adjective() && !head.kind.is_noun()));
                if !head_is_adj_or_pred {
                    false
                } else {
                    match clause_words.get(idx + 1) {
                        None => true,
                        Some(&next_ti) => {
                            let nt = &tokens[next_ti];
                            let npos = nt.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);
                            let next_is_noun = matches!(npos, Some(UPOS::NOUN | UPOS::PROPN))
                                || (nt.kind.is_noun()
                                    && !nt.kind.is_conjunction()
                                    && !nt.kind.is_preposition()
                                    && !nt.kind.is_verb());
                            !next_is_noun
                        }
                    }
                }
            }
        } else {
            saw_adv && matches!(first_pos, Some(UPOS::ADV))
        };

        if matches_predicate {
            let rep = if raw.starts_with('I') { "It's" } else { "it's" };
            out.push(HarperIssueDto {
                start: s_u16,
                end: e_u16,
                rule: "ItsPredicateContraction".to_string(),
                kind: "WordChoice".to_string(),
                message: "Did you mean the contraction `it's` (it is / it has)?".to_string(),
                suggestions: vec![rep.to_string()],
            });
        }
    }
}

/// Returns grammar issues with UTF-16 offsets, or the panic location on failure.
pub fn lint_text(text: &str, profile: &str) -> Result<Vec<HarperIssueDto>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    check(checker_for_profile(profile), text, |linter| {
        document_issues(linter, text)
    })
}

/// Convenience helper returning issues with UTF-8 byte offsets for `McPheeEngine`.
pub fn lint_text_bytes(
    text: &str,
    profile: &str,
    mapper: &SpanMapper,
) -> Result<Vec<(usize, usize, HarperIssueDto)>, String> {
    let issues = lint_text(text, profile)?;
    Ok(issues
        .into_iter()
        .filter_map(|h| {
            let bs = mapper.u16_to_byte(h.start);
            let be = mapper.u16_to_byte(h.end);
            if bs < be && be <= text.len() {
                Some((bs, be, h))
            } else {
                None
            }
        })
        .collect())
}

fn document_issues(linter: &mut LintGroup, text: &str) -> Vec<HarperIssueDto> {
    let parser = PlainEnglish;
    let doc = Document::new(text, &parser, shared_dict().as_ref());
    let u16_map = char_to_utf16_offsets(text);
    let source = doc.get_source();
    let mut out = Vec::new();

    let organized = linter.organized_lints(&doc);
    for (rule_name, lints) in organized {
        for lint in lints {
            if lint.lint_kind == LintKind::Spelling {
                continue;
            }
            let s_char = lint.span.start.min(source.len());
            let e_char = lint.span.end.min(source.len());
            if s_char >= e_char {
                continue;
            }
            let orig = &source[s_char..e_char];
            let orig_str: String = orig.iter().collect();
            if rule_name == "PronounVerbAgreement" && orig_str.eq_ignore_ascii_case("guys") {
                continue;
            }
            if rule_name == "AnA" && orig_str == "A" {
                let tail: String = source[e_char..source.len().min(e_char + 6)].iter().collect();
                let next_w = tail.trim_start().split_whitespace().next().unwrap_or("");
                if matches!(next_w, "is" | "are" | "was" | "were" | "or" | "and" | "=") {
                    continue;
                }
            }
            if source.get(e_char) == Some(&':')
                || (s_char > 0 && source.get(s_char - 1) == Some(&':'))
            {
                continue;
            }
            let mut suggs = Vec::with_capacity(lint.suggestions.len());
            for sug in &lint.suggestions {
                if let Some(rep) = apply_suggestion_text(orig, sug) {
                    if !suggs.contains(&rep) {
                        suggs.push(rep);
                    }
                }
            }
            if suggs.is_empty() {
                continue;
            }
            out.push(HarperIssueDto {
                start: u16_map[s_char],
                end: u16_map[e_char],
                rule: rule_name.clone(),
                kind: format!("{:?}", lint.lint_kind),
                message: lint.message,
                suggestions: suggs,
            });
        }
    }

    add_pos_its_predicate_lints(&doc, &u16_map, &mut out);
    out.sort_by_key(|i| (i.start, i.end));
    out
}

fn trim_words_tail(s: &str, max_words: usize) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() <= max_words {
        words.join(" ")
    } else {
        words[words.len() - max_words..].join(" ")
    }
}

fn trim_words_head(s: &str, max_words: usize) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() <= max_words {
        words.join(" ")
    } else {
        words[..max_words].join(" ")
    }
}

pub fn score_candidates(
    prefix_clause: &str,
    suffix_clause: &str,
    candidates: &[String],
) -> Result<Vec<f32>, String> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let asked = format!("{prefix_clause:?} {candidates:?} {suffix_clause:?}");
    check(&CHECKER_SCORING, &asked, |linter| {
        candidate_scores(linter, prefix_clause, suffix_clause, candidates)
    })
}

fn candidate_scores(
    linter: &mut LintGroup,
    prefix_clause: &str,
    suffix_clause: &str,
    candidates: &[String],
) -> Vec<f32> {
    let prefix = trim_words_tail(prefix_clause, 10);
    let suffix = trim_words_head(suffix_clause, 4);
    let parser = PlainEnglish;
    let dict = shared_dict();

    let mut scores = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let trimmed = cand.trim();
        if trimmed.is_empty() {
            scores.push(0.0);
            continue;
        }
        let mut clause = String::with_capacity(prefix.len() + trimmed.len() + suffix.len() + 4);
        if !prefix.is_empty() {
            clause.push_str(&prefix);
            clause.push(' ');
        }
        let cand_char_start = clause.chars().count();
        clause.push_str(trimmed);
        let cand_char_end = clause.chars().count();
        if !suffix.is_empty() {
            clause.push(' ');
            clause.push_str(&suffix);
        }
        if !clause.ends_with(['.', '!', '?']) {
            clause.push('.');
        }

        let doc = Document::new(&clause, &parser, dict.as_ref());
        let source = doc.get_source();
        let tokens = doc.get_tokens();
        let word_indices: Vec<usize> = tokens
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| if t.kind.is_word() { Some(idx) } else { None })
            .collect();

        let cand_word_pos = word_indices.iter().position(|&ti| {
            let sp = tokens[ti].span;
            sp.start < cand_char_end && sp.end > cand_char_start
        });

        let mut score: f32 = 0.0;

        let win_start = cand_char_start.saturating_sub(12);
        let win_end = (cand_char_end + 12).min(source.len());
        let organized = linter.organized_lints(&doc);
        let mut grammar_hits = 0usize;
        for (rule_name, lints) in organized {
            for lint in lints {
                if lint.lint_kind == LintKind::Spelling {
                    continue;
                }
                if rule_name == "PronounVerbAgreement"
                    && tokens.iter().any(|t| {
                        t.span == lint.span && t.get_str(source).eq_ignore_ascii_case("guys")
                    })
                {
                    continue;
                }
                let s = lint.span.start.min(source.len());
                let e = lint.span.end.min(source.len());
                if s < win_end && e > win_start {
                    grammar_hits += 1;
                }
            }
        }
        score += (grammar_hits as f32) * 3.2;

        if let Some(wi) = cand_word_pos {
            let cand_tok = &tokens[word_indices[wi]];
            let cand_meta = cand_tok.kind.as_word().and_then(|m| m.as_ref());
            let cand_pos = cand_meta.and_then(|m| m.pos_tag);
            let has_lex_flags = cand_tok.kind.is_noun()
                || cand_tok.kind.is_verb()
                || cand_tok.kind.is_adjective()
                || cand_tok.kind.is_adverb()
                || cand_tok.kind.is_pronoun()
                || cand_tok.kind.is_preposition()
                || cand_tok.kind.is_conjunction()
                || cand_tok.kind.is_determiner();
            let cand_is_noun = if has_lex_flags {
                cand_tok.kind.is_noun()
            } else {
                matches!(cand_pos, Some(UPOS::NOUN | UPOS::PROPN))
            };
            let cand_is_adj = if has_lex_flags {
                cand_tok.kind.is_adjective()
            } else {
                matches!(cand_pos, Some(UPOS::ADJ))
            };
            let cand_is_verb = if has_lex_flags {
                cand_tok.kind.is_verb()
            } else {
                matches!(cand_pos, Some(UPOS::VERB | UPOS::AUX))
            };
            let cand_is_adv = if has_lex_flags {
                cand_tok.kind.is_adverb()
            } else {
                matches!(cand_pos, Some(UPOS::ADV))
            };

            let next_tok_opt = word_indices.get(wi + 1).map(|&ti| &tokens[ti]);
            let next_is_noun = next_tok_opt
                .map(|t| {
                    let p = t.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);
                    matches!(p, Some(UPOS::NOUN | UPOS::PROPN))
                        || (t.kind.is_noun() && !t.kind.is_verb())
                })
                .unwrap_or(false);

            if wi > 0 {
                let prev_ti = word_indices[wi - 1];
                let has_punct_between = tokens[prev_ti + 1..word_indices[wi]]
                    .iter()
                    .any(|t| t.kind.is_punctuation() || t.kind.is_newline());
                if !has_punct_between {
                    let prev_tok = &tokens[prev_ti];
                    let prev_low = prev_tok.get_str(source).to_ascii_lowercase();
                    let prev_pos = prev_tok.kind.as_word().and_then(|m| m.as_ref()?.pos_tag);

                    let prev_is_det = matches!(
                        prev_low.as_str(),
                        "a" | "an"
                            | "the"
                            | "this"
                            | "that"
                            | "these"
                            | "those"
                            | "my"
                            | "your"
                            | "our"
                            | "their"
                            | "his"
                            | "her"
                            | "every"
                            | "each"
                            | "some"
                            | "any"
                            | "no"
                            | "another"
                    ) || matches!(prev_pos, Some(UPOS::DET));

                    if prev_is_det {
                        if next_is_noun {
                            if cand_is_adj && !cand_is_verb {
                                score -= 1.4;
                            } else if cand_is_adj {
                                score -= 0.7;
                            } else if !cand_is_noun && !cand_is_adv {
                                score += 1.8;
                            } else if cand_is_verb && !cand_is_adj {
                                score += 0.9;
                            }
                        } else if cand_is_noun || cand_is_adj {
                            score -= 0.7;
                        } else if cand_is_verb && !cand_is_noun {
                            score += 2.2;
                        }
                    }

                    let prev_expects_verb = matches!(
                        prev_low.as_str(),
                        "can"
                            | "will"
                            | "would"
                            | "could"
                            | "should"
                            | "must"
                            | "might"
                            | "may"
                            | "did"
                            | "do"
                            | "does"
                            | "don't"
                            | "doesn't"
                            | "didn't"
                            | "won't"
                            | "can't"
                            | "cannot"
                            | "couldn't"
                            | "wouldn't"
                            | "shouldn't"
                            | "let's"
                    );
                    if prev_expects_verb {
                        if cand_is_verb {
                            score -= 1.2;
                        } else if !cand_is_adv {
                            score += 2.2;
                        }
                    } else if prev_low == "to" {
                        if cand_is_verb && !cand_is_noun {
                            score -= 1.0;
                        } else if cand_is_verb {
                            score -= 0.4;
                        } else if !cand_is_noun && !cand_is_adj {
                            score += 1.0;
                        }
                    }

                    let prev_is_subj_pron =
                        matches!(prev_low.as_str(), "i" | "we" | "they" | "you" | "he" | "she");
                    if prev_is_subj_pron {
                        if cand_is_verb || cand_is_adv {
                            score -= 0.8;
                        } else if cand_is_noun && !cand_is_verb {
                            score += 1.8;
                        }
                    }
                }
            } else if next_is_noun {
                if cand_is_adj && !cand_is_verb {
                    score -= 1.2;
                } else if cand_is_verb && !cand_is_adj {
                    score += 0.6;
                }
            }
        }

        scores.push(score);
    }

    scores
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar_tie_breaker_prefers_grammatical_candidates() {
        let s1 = score_candidates("this", "", &["hear".into(), "year".into()]).unwrap();
        assert!(s1[1] < s1[0], "expected 'this year' to beat 'this hear', got {:?}", s1);

        let s2 = score_candidates("I can", "", &["year".into(), "hear".into()]).unwrap();
        assert!(s2[1] < s2[0], "expected 'I can hear' to beat 'I can year', got {:?}", s2);

        let s3 = score_candidates("a", "road", &["ride".into(), "wide".into()]).unwrap();
        assert!(s3[1] < s3[0], "expected 'a wide road' to beat 'a ride road', got {:?}", s3);

        let s4 = score_candidates("take a", "", &["apple".into(), "banana".into()]).unwrap();
        assert!(s4[1] < s4[0], "expected 'take a banana' to beat 'take a apple', got {:?}", s4);
    }

    #[test]
    fn scoring_never_waits_for_a_document_lint() {
        let held = checker_for_profile("standard").lock().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tx.send(score_candidates("this", "", &["hear".into(), "year".into()])).unwrap();
        });
        let scored = rx
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("scoring waited for the standard linter's lock");
        assert_eq!(scored.unwrap().len(), 2);
        drop(held);
    }

    #[test]
    fn a_text_the_check_panics_on_fails_alone() {
        let checker = Mutex::new(Checker::new("standard"));
        let apple = |linter: &mut LintGroup| {
            document_issues(linter, "This is a apple.")
                .into_iter()
                .map(|i| i.rule)
                .collect::<Vec<_>>()
        };
        assert_eq!(check(&checker, "This is a apple.", apple).unwrap(), ["AnA"]);

        let typed = "typed words";
        let failed = check(&checker, typed, |linter| -> Vec<String> {
            linter.config.set_rule_enabled("AnA", false);
            panic!("stopped halfway in `{typed}`");
        });
        let place = failed.unwrap_err();
        assert!(place.contains("harper.rs:"), "{place}");
        assert!(!place.contains("typed"), "{place}");

        assert_eq!(check(&checker, "This is a apple.", apple).unwrap(), ["AnA"]);
    }

    #[test]
    fn a_text_that_failed_is_not_tried_again() {
        let checker = Mutex::new(Checker::new("standard"));
        let runs = Cell::new(0);
        let fail = |_: &mut LintGroup| -> usize {
            runs.set(runs.get() + 1);
            panic!("again")
        };
        let place = check(&checker, "first", fail).unwrap_err();
        assert_eq!(check(&checker, "next", |_| 2), Ok(2));
        assert_eq!(check(&checker, "first", fail), Err(place));
        assert_eq!(runs.get(), 1);
        assert!(checker.lock().unwrap().linter.is_some());
    }

    #[test]
    fn a_place_in_a_crate_leaves_out_build_folders() {
        let doc = Document::new("text", &PlainEnglish, shared_dict().as_ref());
        let beyond_the_end = harper_core::Span::new(9, 12);
        let place = catch_panic(|| doc.get_span_content(&beyond_the_end).len()).unwrap_err();
        assert!(place.starts_with("harper-core-"), "{place}");
    }
}
