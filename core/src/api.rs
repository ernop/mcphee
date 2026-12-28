use crate::checker::{AnalyzeOpts, CheckerOverride, McPheeEngine, SnippetEntry};
use crate::caps::CapsChange;
use crate::style::{
    find_quoted_spans_bytes, preserve_style_case, validate_personal_style, PersonalFormIndex,
    PersonalStyleBundle, ProtectedFormSpan,
};
use crate::text::{norm_word, plural_key, repeat_key, spelling_key};
use crate::utf16::SpanMapper;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize)]
struct ApiResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchReq {
    pub cmd: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ConfigureArgs {
    default_profile: Option<String>,
    default_rule_overrides: Option<HashMap<String, bool>>,
    default_checker_overrides: Option<HashMap<String, CheckerOverride>>,
    echo_window_words: Option<usize>,
    echo_common_rank: Option<u32>,
    obscure_rank: Option<u32>,
    autofix_map: Option<HashMap<String, String>>,
    personal_typos: Option<HashMap<String, String>>,
    custom_words: Option<Vec<String>>,
    custom_forms: Option<Vec<String>>,
    contact_forms: Option<Vec<String>>,
    extra_words: Option<Vec<String>>,
    culture_words: Option<Vec<String>>,
    ignored_words: Option<Vec<String>>,
    not_rare_words: Option<Vec<String>>,
    repeat_exempt_words: Option<Vec<String>>,
    ignored_repeats: Option<Vec<String>>,
    ignored_origin_suggestions: Option<Vec<String>>,
    snippets: Option<Vec<SnippetEntry>>,
    personal_style: Option<PersonalStyleBundle>,
}

/// Loads a named binary/text asset into an engine instance (used by WASM and JNI bridges).
///
/// Supported kinds:
/// - `"primary_aff"` / `"primary_dic"` (cached until both are present, or pass `"primary_pair"` via JSON? Even simpler: store pending aff bytes on a loader or pass `aff_bytes` + `dic_bytes` via `load_dict_pair`).
/// - `"freq"`, `"bigrams"`, `"names"`, `"origins"`, `"thesaurus"`
pub fn load_text_asset(engine: &mut McPheeEngine, kind: &str, data: &[u8]) -> Result<Value, String> {
    let text = std::str::from_utf8(data).map_err(|e| format!("Invalid UTF-8 for asset '{kind}': {e}"))?;
    match kind {
        "freq" => {
            let tbl = crate::bigrams::FreqTable::parse(text);
            let count = tbl.ranks.len();
            if count == 0 {
                return Err("Frequency asset parsed 0 words".to_string());
            }
            engine.freq = Some(std::sync::Arc::new(tbl));
            Ok(json!({ "loaded": "freq", "count": count }))
        }
        "bigrams" => {
            let tbl = crate::bigrams::BigramTable::parse(text);
            let count = tbl.len();
            if count == 0 {
                return Err("Bigrams asset parsed 0 pairs".to_string());
            }
            engine.bigrams = Some(std::sync::Arc::new(tbl));
            Ok(json!({ "loaded": "bigrams", "count": count }))
        }
        "names" => {
            engine.load_names_text(text);
            Ok(json!({ "loaded": "names", "count": engine.common_names_exact.len() }))
        }
        "origins" => {
            let data_parsed = crate::origins::OriginsData::parse(text, &engine.spec);
            let count = data_parsed.word_to_origin.len();
            if count == 0 {
                return Err("Origins asset parsed 0 words".to_string());
            }
            engine.origins = Some(data_parsed);
            Ok(json!({ "loaded": "origins", "count": count }))
        }
        "thesaurus" => {
            let data_parsed = crate::thesaurus::ThesaurusData::parse(text);
            let roots = data_parsed.roots.len();
            let verbs = data_parsed.verbs.len();
            if roots == 0 && verbs == 0 {
                return Err("Thesaurus asset parsed 0 entries".to_string());
            }
            engine.thesaurus = Some(data_parsed);
            Ok(json!({ "loaded": "thesaurus", "roots": roots, "verbs": verbs }))
        }
        _ => Err(format!("Unknown asset kind: '{kind}'")),
    }
}

pub fn parse_request(req_json: &str) -> Result<DispatchReq, String> {
    serde_json::from_str(req_json).map_err(|e| format!("Invalid request JSON: {e}"))
}

#[inline]
pub fn is_mutating_cmd(cmd: &str) -> bool {
    cmd == "configure"
}

fn serialize_api_result(res: Result<Value, String>) -> String {
    let resp = match res {
        Ok(val) => ApiResponse {
            ok: true,
            result: Some(val),
            error: None,
        },
        Err(err) => ApiResponse {
            ok: false,
            result: None,
            error: Some(err),
        },
    };
    serde_json::to_string(&resp)
        .unwrap_or_else(|e| format!(r#"{{"ok":false,"error":"Serialization failed: {e}"}}"#))
}

pub fn dispatch_read_req(engine: &McPheeEngine, req: DispatchReq) -> String {
    serialize_api_result(dispatch_read_inner(engine, &req.cmd, req.args))
}

pub fn dispatch_write_req(engine: &mut McPheeEngine, req: DispatchReq) -> String {
    serialize_api_result(if req.cmd == "configure" {
        dispatch_configure(engine, req.args)
    } else {
        dispatch_read_inner(engine, &req.cmd, req.args)
    })
}

pub fn dispatch_json(engine: &mut McPheeEngine, req_json: &str) -> String {
    match parse_request(req_json) {
        Err(err) => serialize_api_result(Err(err)),
        Ok(req) => dispatch_write_req(engine, req),
    }
}

/// Dispatches stateless personal-style / utility commands without requiring an engine instance.
pub fn dispatch_stateless_json(req_json: &str) -> String {
    let parsed: Result<DispatchReq, _> = serde_json::from_str(req_json);
    let resp = match parsed {
        Err(e) => ApiResponse {
            ok: false,
            result: None,
            error: Some(format!("Invalid request JSON: {e}")),
        },
        Ok(req) => match dispatch_stateless_inner(&req.cmd, req.args) {
            Ok(Some(val)) => ApiResponse {
                ok: true,
                result: Some(val),
                error: None,
            },
            Ok(None) => ApiResponse {
                ok: false,
                result: None,
                error: Some(format!("Command '{}' requires an engine handle", req.cmd)),
            },
            Err(err) => ApiResponse {
                ok: false,
                result: None,
                error: Some(err),
            },
        },
    };
    serde_json::to_string(&resp)
        .unwrap_or_else(|e| format!(r#"{{"ok":false,"error":"Serialization failed: {e}"}}"#))
}

fn dispatch_stateless_inner(cmd: &str, args: Value) -> Result<Option<Value>, String> {
    match cmd {
        "validatePersonalStyle" => {
            let bundle_val = args.get("bundle").cloned().unwrap_or(Value::Null);
            if !bundle_val.is_object() {
                return Ok(Some(json!({
                    "valid": false,
                    "errors": [{ "code": "INVALID_BUNDLE", "message": "Personal style bundle must be an object." }]
                })));
            }
            let bundle: PersonalStyleBundle = serde_json::from_value(bundle_val)
                .map_err(|e| format!("Invalid style bundle: {e}"))?;
            let res = validate_personal_style(&bundle);
            serde_json::to_value(res).map(Some).map_err(|e| e.to_string())
        }
        "findProtectedSpansForBundle" => {
            let bundle_val = args.get("bundle").cloned().unwrap_or(Value::Null);
            let bundle: PersonalStyleBundle = serde_json::from_value(bundle_val)
                .map_err(|e| format!("Invalid style bundle: {e}"))?;
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let excl_u16: Vec<[usize; 2]> = args
                .get("excluded")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()))
                .transpose()?
                .unwrap_or_default();
            let mapper = SpanMapper::new(text);
            let excl_bytes: Vec<(usize, usize)> = excl_u16
                .into_iter()
                .map(|[s, e]| (mapper.u16_to_byte(s), mapper.u16_to_byte(e)))
                .collect();
            let idx = PersonalFormIndex::from_bundle(&bundle, &HashSet::new());
            let spans: Vec<ProtectedFormSpan> = idx
                .find_protected_spans_bytes(text, &excl_bytes)
                .into_iter()
                .map(|sp| ProtectedFormSpan {
                    start: mapper.byte_to_u16(sp.start),
                    end: mapper.byte_to_u16(sp.end),
                    text: sp.text,
                    form: sp.form,
                })
                .collect();
            serde_json::to_value(spans).map(Some).map_err(|e| e.to_string())
        }
        "findStyleIssuesForBundle" => {
            let bundle_val = args.get("bundle").cloned().unwrap_or(Value::Null);
            let bundle: PersonalStyleBundle = serde_json::from_value(bundle_val)
                .map_err(|e| format!("Invalid style bundle: {e}"))?;
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let profile = args
                .get("profile")
                .and_then(Value::as_str)
                .unwrap_or("standard");
            let excl_u16: Vec<[usize; 2]> = args
                .get("excluded")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()))
                .transpose()?
                .unwrap_or_default();
            let mapper = SpanMapper::new(text);
            let excl_bytes: Vec<(usize, usize)> = excl_u16
                .into_iter()
                .map(|[s, e]| (mapper.u16_to_byte(s), mapper.u16_to_byte(e)))
                .collect();
            let idx = PersonalFormIndex::from_bundle(&bundle, &HashSet::new());
            let mut issues = idx.find_style_issues_bytes(text, profile, &excl_bytes);
            for iss in &mut issues {
                iss.start = mapper.byte_to_u16(iss.start);
                iss.end = mapper.byte_to_u16(iss.end);
            }
            serde_json::to_value(issues).map(Some).map_err(|e| e.to_string())
        }
        "findQuotedSpans" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let mapper = SpanMapper::new(text);
            let spans: Vec<[usize; 2]> = find_quoted_spans_bytes(text)
                .into_iter()
                .map(|(s, e)| [mapper.byte_to_u16(s), mapper.byte_to_u16(e)])
                .collect();
            serde_json::to_value(spans).map(Some).map_err(|e| e.to_string())
        }
        "preserveStyleCase" => {
            let observed = args.get("observed").and_then(Value::as_str).unwrap_or("");
            let replacement = args.get("replacement").and_then(Value::as_str).unwrap_or("");
            Ok(Some(Value::String(preserve_style_case(observed, replacement))))
        }
        "spaceClean" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let res = crate::space_cleaner::clean_spaces(text);
            serde_json::to_value(res).map(Some).map_err(|e| e.to_string())
        }
        "coreExclusionSpans" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let mapper = SpanMapper::new(text);
            let spans: Vec<[usize; 2]> = crate::spec::McPheeSpec::default_spec()
                .core_exclusion_byte_ranges(text)
                .into_iter()
                .map(|(s, e)| [mapper.byte_to_u16(s), mapper.byte_to_u16(e)])
                .collect();
            serde_json::to_value(spans).map(Some).map_err(|e| e.to_string())
        }
        "specStopwords" => {
            let spec = crate::spec::McPheeSpec::default_spec();
            let mut words: Vec<&str> = spec.stopwords.iter().map(String::as_str).collect();
            words.sort_unstable();
            serde_json::to_value(words).map(Some).map_err(|e| e.to_string())
        }
        "specVersion" => {
            let spec = crate::spec::McPheeSpec::default_spec();
            Ok(Some(Value::String(spec.version.clone())))
        }
        "specVocab" => {
            let spec = crate::spec::McPheeSpec::default_spec();
            let mut web_typos: Vec<&str> = spec
                .common_typos
                .keys()
                .map(String::as_str)
                .chain(spec.vocab_extra_typos.iter().map(String::as_str))
                .chain(spec.vocab_excluded.iter().map(String::as_str))
                .collect();
            web_typos.sort_unstable();
            web_typos.dedup();
            let contractions: Vec<Value> = spec
                .contractions
                .iter()
                .map(|c| {
                    json!({
                        "display": c.display,
                        "lower": c.display.to_ascii_lowercase(),
                        "letters": c.letters,
                        "rank": c.rank,
                    })
                })
                .collect();
            Ok(Some(json!({
                "version": spec.version,
                "displayByLower": spec.vocab_display_by_lower,
                "shortAcronymsByLower": spec.vocab_short_acronyms,
                "webTypoTokens": web_typos,
                "contractions": contractions,
            })))
        }
        _ => Ok(None),
    }
}

fn opt_analyze_opts(args: &Value) -> Result<AnalyzeOpts, String> {
    match args.get("opts") {
        None | Some(Value::Null) => Ok(AnalyzeOpts::default()),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| format!("Invalid opts: {e}")),
    }
}

/// Atomic configuration update: validates the ENTIRE payload before mutating ANY engine state.
fn dispatch_configure(engine: &mut McPheeEngine, args: Value) -> Result<Value, String> {
    let cfg: ConfigureArgs = serde_json::from_value(args)
        .map_err(|e| format!("Invalid configure args: {e}"))?;

    // Phase 1: Validate all inputs completely before touching engine state.
    if let Some(ref p) = cfg.default_profile {
        if !engine.spec.profiles.contains_key(p) {
            return Err(format!("McPhee: unknown profile '{p}'"));
        }
    }
    if let Some(ref ps) = cfg.personal_style {
        let check = validate_personal_style(ps);
        if !check.valid {
            let msg = check
                .errors
                .iter()
                .map(|e| format!("{}: {}", e.code, e.message))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("PERSONAL_STYLE_INVALID: {msg}"));
        }
    }

    // Phase 2: All validations passed; commit updates atomically.
    if let Some(p) = cfg.default_profile {
        engine.default_profile = p;
    }
    if let Some(r) = cfg.default_rule_overrides {
        engine.default_rule_overrides = r;
    }
    if let Some(c) = cfg.default_checker_overrides {
        engine.default_checker_overrides = c;
    }
    if let Some(v) = cfg.echo_window_words {
        engine.echo_window_words = v;
    }
    if let Some(v) = cfg.echo_common_rank {
        engine.echo_common_rank = v;
    }
    if let Some(v) = cfg.obscure_rank {
        engine.obscure_rank = v;
    }
    if let Some(m) = cfg.autofix_map {
        let mut merged = engine.spec.common_typos.clone();
        for (k, v) in m {
            merged.insert(spelling_key(&k), v);
        }
        engine.autofix_map = merged;
    }
    if let Some(pt) = cfg.personal_typos {
        engine.personal_typos.clear();
        for (k, v) in pt {
            let lk = spelling_key(&k);
            let rv = v.trim().to_string();
            if !lk.is_empty() && !rv.is_empty() && lk != spelling_key(&rv) {
                engine.personal_typos.insert(lk, rv);
            }
        }
    }
    let mut need_rebuild_style = false;
    if let Some(cw) = cfg.custom_words {
        engine.custom_words = cw
            .into_iter()
            .map(|w| spelling_key(&w))
            .filter(|w| !w.is_empty())
            .collect();
        need_rebuild_style = true;
    }
    if let Some(ew) = cfg.extra_words {
        engine.extra_words = ew
            .into_iter()
            .map(|w| spelling_key(&w))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(cul) = cfg.culture_words {
        engine.culture_words = cul
            .into_iter()
            .map(|w| spelling_key(&w))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(ig) = cfg.ignored_words {
        engine.ignored_words = ig
            .into_iter()
            .map(|w| spelling_key(&w))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(nr) = cfg.not_rare_words {
        engine.not_rare_words = nr
            .into_iter()
            .map(|w| plural_key(&norm_word(&w)))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(re) = cfg.repeat_exempt_words {
        engine.repeat_exempt_words = re
            .into_iter()
            .map(|w| plural_key(&norm_word(&w)))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(ir) = cfg.ignored_repeats {
        engine.ignored_repeats = ir
            .into_iter()
            .map(|w| repeat_key(&w))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(io) = cfg.ignored_origin_suggestions {
        engine.ignored_origin_suggestions = io
            .into_iter()
            .map(|w| spelling_key(&w))
            .filter(|w| !w.is_empty())
            .collect();
    }
    if let Some(sn) = cfg.snippets {
        engine.snippets = sn;
    }
    if let Some(ref cf) = cfg.custom_forms {
        if engine.custom_words.is_empty() && !cf.is_empty() {
            for w in cf {
                let k = spelling_key(w);
                if !k.is_empty() {
                    engine.custom_words.insert(k);
                }
            }
            need_rebuild_style = true;
        }
        engine.set_custom_forms(cf);
    }
    if let Some(ref ctf) = cfg.contact_forms {
        if engine.custom_words.is_empty() && !ctf.is_empty() {
            for w in ctf {
                let k = spelling_key(w);
                if !k.is_empty() {
                    engine.custom_words.insert(k);
                }
            }
            need_rebuild_style = true;
        }
        engine.set_contact_forms(ctf);
    }
    if let Some(ps) = cfg.personal_style {
        engine.personal_style = ps;
        engine.rebuild_personal_form_index();
        need_rebuild_style = false;
    }
    if need_rebuild_style {
        engine.rebuild_personal_form_index();
    }
    Ok(json!({ "configured": true }))
}

fn dispatch_read_inner(engine: &McPheeEngine, cmd: &str, args: Value) -> Result<Value, String> {
    match cmd {
        "stats" => {
            #[cfg(feature = "harper")]
            let harper_ver: Option<&str> = Some(crate::harper::version());
            #[cfg(not(feature = "harper"))]
            let harper_ver: Option<&str> = None;
            Ok(json!({
                "version": engine.spec.version,
                "baseDictionaryPolicy": engine.spec.base_dictionary_policy,
                "specDigest": engine.spec.spec_digest,
                "harperVersion": harper_ver,
                "primaryWords": engine.primary_dict.as_ref().map_or(0, |d| d.exact_count()),
                "dict2026Words": engine.dict_2026.as_ref().map_or(0, |d| d.exact_count()),
                "freqCount": engine.freq.as_ref().map_or(0, |f| f.ranks.len()),
                "bigramCount": engine.bigrams.as_ref().map_or(0, |b| b.len()),
                "originCount": engine.origins.as_ref().map_or(0, |o| o.word_to_origin.len()),
                "thesaurusRoots": engine.thesaurus.as_ref().map_or(0, |t| t.roots.len()),
                "thesaurusVerbs": engine.thesaurus.as_ref().map_or(0, |t| t.verbs.len()),
            }))
        }
        "availableCheckers" => {
            let list = engine.available_checkers();
            serde_json::to_value(list).map_err(|e| e.to_string())
        }
        "resolveCheckers" => {
            let opts = opt_analyze_opts(&args)?;
            let list = engine.resolve_checkers(&opts)?;
            serde_json::to_value(list).map_err(|e| e.to_string())
        }
        "resolveRules" => {
            let opts = opt_analyze_opts(&args)?;
            let checkers = engine.resolve_checkers(&opts)?;
            let r = McPheeEngine::rules_from_checkers(&checkers);
            Ok(json!({
                "misspelled": r.misspelled,
                "unknown": r.unknown,
                "doublespace": r.doublespace,
                "sentenceCapitalization": r.sentence_capitalization,
                "terminalPunctuation": r.terminal_punctuation,
                "echo": r.echo,
                "obscureRepeat": r.obscure_repeat,
                "culture": r.culture,
                "caps": r.caps,
                "origin": r.origin,
            }))
        }
        "sectionRank" => {
            let opts = opt_analyze_opts(&args)?;
            let r = engine.section_rank(&opts)?;
            serde_json::to_value(r).map_err(|e| e.to_string())
        }
        "dictHas" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            Ok(Value::Bool(engine.dict_has(word, opts.as_ref())?))
        }
        "classify" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            Ok(Value::String(engine.classify(word, opts.as_ref())?.to_string()))
        }
        "tokenOk" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            Ok(Value::Bool(engine.token_ok(word, opts.as_ref())?))
        }
        "rankOf" => {
            let norm = args.get("norm").and_then(Value::as_str).unwrap_or("");
            let loaded = engine.freq.is_some();
            let rank = engine.rank_of(norm);
            Ok(json!({ "loaded": loaded, "rank": rank }))
        }
        "lmCost" => {
            let prev = args.get("prev").and_then(Value::as_str);
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            Ok(json!(engine.lm_cost(prev, word)))
        }
        "suggest" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(3) as usize;
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            let list = engine.suggest(word, limit, opts.as_ref())?;
            serde_json::to_value(list).map_err(|e| e.to_string())
        }
        "pickCorrection" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            let res = engine.pick_correction(word, opts.as_ref())?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "pickRegionFix" => {
            let left = args.get("left").and_then(Value::as_str).unwrap_or("");
            let right = args.get("right").and_then(Value::as_str).unwrap_or("");
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            let res = engine.pick_region_fix(left, right, opts.as_ref())?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "decodePhraseWindow" => {
            let raw = args.get("rawPhrase").and_then(Value::as_str).unwrap_or("");
            let left_ctx = args.get("leftContext").and_then(Value::as_str);
            let right_ctx = args.get("rightContext").and_then(Value::as_str);
            let max_ce = args
                .get("maxCharEdits")
                .and_then(Value::as_u64)
                .unwrap_or(1) as usize;
            let bw = args.get("beamWidth").and_then(Value::as_u64).map(|v| v as usize);
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            let hyps = engine.decode_phrase_window(raw, left_ctx, right_ctx, max_ce, bw, opts.as_ref())?;
            serde_json::to_value(hyps).map_err(|e| e.to_string())
        }
        "analyze" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let issues = engine.analyze_web(text, &opts)?;
            serde_json::to_value(issues).map_err(|e| e.to_string())
        }
        "nearestMisspellingBehind" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let caret = args.get("caret").and_then(Value::as_u64).unwrap_or(0) as usize;
            let opts = opt_analyze_opts(&args)?;
            let res = engine.nearest_misspelling_behind(text, caret, &opts)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "localFix" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.local_fix_web(text, &opts)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        #[cfg(feature = "android-api")]
        "analyzeAndroid" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let profile = args.get("profile").and_then(Value::as_str).unwrap_or("standard");
            let caret = args.get("caret").and_then(Value::as_u64).map(|v| v as usize);
            let include_fixes = args.get("includeFixes").and_then(Value::as_bool).unwrap_or(true);
            let include_caps = args.get("includeCaps").and_then(Value::as_bool).unwrap_or(true);
            let res = engine.analyze_android(text, profile, caret, include_fixes, include_caps)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        #[cfg(feature = "android-api")]
        "analyzeForIme" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let profile = args.get("profile").and_then(Value::as_str).unwrap_or("standard");
            let caret = args.get("caret").and_then(Value::as_u64).map(|v| v as usize);
            let backward_caret = args
                .get("backwardCaret")
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .unwrap_or_else(|| SpanMapper::new(text).utf16_len());
            let include_caps = args.get("includeCaps").and_then(Value::as_bool).unwrap_or(false);
            let res = engine.analyze_for_ime(text, profile, caret, backward_caret, include_caps)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        #[cfg(feature = "android-api")]
        "nearestBackwardFixAndroid" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let profile = args.get("profile").and_then(Value::as_str).unwrap_or("standard");
            let caret = args.get("caret").and_then(Value::as_u64).unwrap_or(0) as usize;
            let analysis = engine.analyze_android(text, profile, None, true, false)?;
            let bf = McPheeEngine::backward_fix_from_android_issues(text, &analysis.issues, caret);
            serde_json::to_value(bf).map_err(|e| e.to_string())
        }
        #[cfg(feature = "android-api")]
        "planLocalFixAndroid" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let profile = args.get("profile").and_then(Value::as_str).unwrap_or("standard");
            let res = engine.plan_local_fix_android(text, profile)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "capsStartCase" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let opts = args.get("opts").filter(|v| !v.is_null()).map(|v| {
                serde_json::from_value::<AnalyzeOpts>(v.clone()).map_err(|e| e.to_string())
            }).transpose()?;
            Ok(Value::String(engine.caps_start_case(word, opts.as_ref())?.to_string()))
        }
        "capsObservations" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.caps_observations(text, &opts)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "capsReport" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.caps_report(text, &opts)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "capsChanges" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let style_id = args.get("styleId").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.caps_changes(text, style_id, &opts)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "applyCapsChanges" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let changes: Vec<CapsChange> = serde_json::from_value(
                args.get("changes").cloned().unwrap_or(Value::Array(Vec::new())),
            )
            .map_err(|e| format!("Invalid changes: {e}"))?;
            let res = McPheeEngine::apply_caps_changes(text, &changes)?;
            Ok(Value::String(res))
        }
        "convertCaps" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let style_id = args.get("styleId").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let (out_text, changes) = engine.convert_caps(text, style_id, &opts)?;
            Ok(json!({ "text": out_text, "changes": changes }))
        }
        "capsDepartures" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.caps_departures(text, &opts)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "concordance" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.concordance(text, word, &opts);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "repetitionReport" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let min_len = args.get("minLength").and_then(Value::as_u64).unwrap_or(3) as usize;
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(25) as usize;
            let opts = opt_analyze_opts(&args)?;
            let res = engine.repetition_report(text, min_len, limit, &opts);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "wordOrigin" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let res = engine.word_origin(word);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "angloSuggestions" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let res = engine.anglo_suggestions(word);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "originReport" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.origin_report(text, &opts);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "originMarks" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let existing: Option<Vec<[usize; 2]>> = args
                .get("existingIssueSpans")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()))
                .transpose()?;
            let res = engine.origin_marks(text, &opts, existing.as_deref())?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "wordAncestry" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let res = engine.word_ancestry(word);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "lookupSynonyms" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            let prev_word = args.get("prevWord").and_then(Value::as_str).unwrap_or("");
            let res = engine.lookup_synonyms(word, prev_word)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "normalizeContextualSynonyms" => {
            let word = args.get("word").and_then(Value::as_str).unwrap_or("");
            if let Some(raw_text) = args.get("rawText").and_then(Value::as_str) {
                let res = engine.normalize_contextual_synonyms_raw(word, raw_text)?;
                serde_json::to_value(res).map_err(|e| e.to_string())
            } else {
                let payload = args.get("payload").cloned().unwrap_or(Value::Null);
                let res = engine.normalize_contextual_synonyms_value(word, &payload)?;
                serde_json::to_value(res).map_err(|e| e.to_string())
            }
        }
        "validatePersonalStyle"
        | "findProtectedSpansForBundle"
        | "findStyleIssuesForBundle"
        | "findQuotedSpans"
        | "preserveStyleCase" => {
            dispatch_stateless_inner(cmd, args)?.ok_or_else(|| format!("Unhandled stateless command '{cmd}'"))
        }
        "findProtectedSpans" => {
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            let opts = opt_analyze_opts(&args)?;
            let res = engine.find_protected_spans(text, &opts);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "matchSnippets" => {
            let prefix = args.get("prefix").and_then(Value::as_str).unwrap_or("");
            let allow_private = args
                .get("allowPrivate")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let res = engine.match_snippets(prefix, allow_private);
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        _ => Err(format!("Unknown McPhee command: '{cmd}'")),
    }
}
