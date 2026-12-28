use mcphee_core::{AnalyzeOpts, McPheeEngine, PersonalStyleBundle};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn load_full_engine() -> McPheeEngine {
    let root = repo_root();
    let mut engine = McPheeEngine::new();
    engine
        .load_primary_dict_bytes(
            &fs::read(root.join("vendor/typo/en_US.aff")).unwrap(),
            &fs::read(root.join("vendor/typo/en_US.dic")).unwrap(),
        )
        .unwrap();
    engine
        .load_dict_2026_bytes(
            &fs::read(root.join("vendor/typo/en_US_2026.aff")).unwrap(),
            &fs::read(root.join("vendor/typo/en_US_2026.dic")).unwrap(),
        )
        .unwrap();
    engine.load_freq_text(&fs::read_to_string(root.join("vendor/wordfreq/en-30k.txt")).unwrap());
    engine.load_bigrams_text(
        &fs::read_to_string(root.join("vendor/wordfreq/en-bigrams.txt")).unwrap(),
    );
    engine.load_names_text(
        &fs::read_to_string(root.join("vendor/names/common-names-en.txt")).unwrap(),
    );
    engine.load_origins_text(
        &fs::read_to_string(root.join("vendor/etymology/en-origins.txt")).unwrap(),
    );
    engine.load_thesaurus_text(
        &fs::read_to_string(root.join("vendor/etymology/en-thesaurus.txt")).unwrap(),
    );
    engine
}

#[test]
fn parity_fixtures_pass_in_rust_core() {
    let root = repo_root();
    let raw = fs::read_to_string(root.join("spec/parity-fixtures.json")).unwrap();
    let fixtures: Value = serde_json::from_str(&raw).unwrap();
    let engine = load_full_engine();

    // 1. localFixCases
    for tc in fixtures["localFixCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let expected = tc["expected"].as_str().unwrap();
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            ..AnalyzeOpts::default()
        };
        let res = engine.local_fix_web(text, &opts).unwrap();
        assert_eq!(res.text, expected, "localFix [{id}]");

        #[cfg(feature = "android-api")]
        {
            let android_plan = engine.plan_local_fix_android(text, profile).unwrap();
            assert_eq!(android_plan.text, expected, "android localFix [{id}]");
        }
    }

    // 2. dictionaryAndClassificationCases
    for tc in fixtures["dictionaryAndClassificationCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let use_core = tc["useCoreExclusions"].as_bool().unwrap_or(false);
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            exclude_mode: if use_core { Some("core".into()) } else { None },
            ..AnalyzeOpts::default()
        };
        let issues = engine.analyze_web(text, &opts).unwrap();
        if let Some(forbidden_list) = tc["mustNotContainKinds"].as_array() {
            for f in forbidden_list {
                let kind = f.as_str().unwrap();
                assert!(
                    !issues.iter().any(|i| i.kind == kind),
                    "dict [{id}] must not contain kind={kind}, got {issues:?}"
                );
            }
        }
        if let Some(expected_list) = tc["expectedIssueValues"].as_array() {
            for want in expected_list {
                let wk = want["kind"].as_str().unwrap();
                let wv = want["value"].as_str().unwrap();
                let wexp = want["expected"].as_str();
                assert!(
                    issues.iter().any(|i| {
                        i.kind == wk
                            && i.value == wv
                            && wexp.map_or(true, |e| i.expected.as_deref() == Some(e))
                    }),
                    "dict [{id}] expects {wk}:{wv} -> {wexp:?}, got {issues:?}"
                );
            }
        }
    }

    // 3. sentenceBoundaryAndCapsCases
    for tc in fixtures["sentenceBoundaryAndCapsCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            ..AnalyzeOpts::default()
        };
        let issues = engine.analyze_web(text, &opts).unwrap();
        if let Some(forbidden_list) = tc["mustNotContainKinds"].as_array() {
            for f in forbidden_list {
                let kind = f.as_str().unwrap();
                assert!(
                    !issues.iter().any(|i| i.kind == kind),
                    "sentence [{id}] must not contain kind={kind}, got {issues:?}"
                );
            }
        }
        if let Some(expected_list) = tc["expectedIssueValues"].as_array() {
            for want in expected_list {
                let wk = want["kind"].as_str().unwrap();
                let wv = want["value"].as_str().unwrap();
                assert!(
                    issues.iter().any(|i| i.kind == wk && i.value == wv),
                    "sentence [{id}] expects {wk}:{wv}, got {issues:?}"
                );
            }
        }
        if let Some(ds_cnt) = tc["expectedDoubleSpaceCount"].as_u64() {
            let got = issues.iter().filter(|i| i.kind == "doublespace").count() as u64;
            assert_eq!(got, ds_cnt, "sentence [{id}] doublespace count");
        }
    }

    // 4. morphologyAndRepetitionCases
    for tc in fixtures["morphologyAndRepetitionCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            ..AnalyzeOpts::default()
        };
        let issues = engine.analyze_web(text, &opts).unwrap();
        if let Some(forbidden_list) = tc["mustNotContainKinds"].as_array() {
            for f in forbidden_list {
                let kind = f.as_str().unwrap();
                assert!(
                    !issues.iter().any(|i| i.kind == kind),
                    "morph [{id}] must not contain kind={kind}"
                );
            }
        }
        if let Some(expected_list) = tc["expectedIssueValues"].as_array() {
            for want in expected_list {
                let wk = want["kind"].as_str().unwrap();
                let wv = want["value"].as_str().unwrap();
                assert!(
                    issues.iter().any(|i| i.kind == wk && i.value == wv),
                    "morph [{id}] expects {wk}:{wv}"
                );
            }
        }
    }

    // 5. wordOriginCases
    for tc in fixtures["wordOriginCases"].as_array().unwrap() {
        let word = tc["word"].as_str().unwrap();
        let code = tc["expectedCode"].as_str().unwrap();
        let germanic = tc["expectedGermanic"].as_bool().unwrap();
        let info = engine.word_origin(word).expect(word);
        assert_eq!(info.code, code, "origin [{word}]");
        assert_eq!(info.germanic, germanic, "origin germanic [{word}]");
    }

    // 6. personalTypoCases
    let mut engine = engine;
    for tc in fixtures["personalTypoCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let expected = tc["expected"].as_str().unwrap();
        let map = tc["personalTypos"].as_object().unwrap();
        for (k, v) in map {
            engine
                .personal_typos
                .insert(k.to_lowercase(), v.as_str().unwrap().to_string());
        }
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            ..AnalyzeOpts::default()
        };
        let res = engine.local_fix_web(text, &opts).unwrap();
        for k in map.keys() {
            engine.personal_typos.remove(&k.to_lowercase());
        }
        assert_eq!(res.text, expected, "personalTypo [{id}]");
    }

    // 7. thesaurusCases
    for tc in fixtures["thesaurusCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let word = tc["word"].as_str().unwrap();
        let prev = tc["prevWord"].as_str().unwrap_or("");
        let res = engine.lookup_synonyms(word, prev).unwrap().expect(id);
        assert_eq!(res.lemma, tc["expectedLemma"].as_str().unwrap(), "thes [{id}] lemma");
        assert_eq!(res.slot, tc["expectedSlot"].as_str().unwrap(), "thes [{id}] slot");
        let orig = res.origin.as_ref().expect("origin");
        assert_eq!(
            orig.code,
            tc["expectedOriginCode"].as_str().unwrap(),
            "thes [{id}] origin code"
        );
        if let Some(dc) = tc["expectedDeepCode"].as_str() {
            assert_eq!(orig.deep_code, dc, "thes [{id}] deepCode");
        }
        for (stratum, wanted_arr) in tc["expectInStratum"].as_object().unwrap() {
            let mut got: HashSet<String> = HashSet::new();
            for s in &res.senses {
                for g in &s.groups {
                    if g.id == *stratum {
                        for it in &g.items {
                            got.insert(it.text.clone());
                        }
                    }
                }
            }
            for w in wanted_arr.as_array().unwrap() {
                let ws = w.as_str().unwrap();
                assert!(
                    got.contains(ws),
                    "thes [{id}] stratum={stratum} missing '{ws}', got {got:?}"
                );
            }
        }
    }
}

#[test]
fn style_conformance_tests_pass_in_rust_core() {
    let root = repo_root();
    let raw = fs::read_to_string(root.join("spec/style-conformance-tests.json")).unwrap();
    let fixtures: Value = serde_json::from_str(&raw).unwrap();
    let mut engine = load_full_engine();

    // 1. validationCases
    for tc in fixtures["validationCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let expect_valid = tc["expectValid"].as_bool().unwrap();
        let bundle: PersonalStyleBundle = serde_json::from_value(tc["bundle"].clone()).unwrap();
        let res = McPheeEngine::validate_style(&bundle);
        assert_eq!(res.valid, expect_valid, "validation [{id}] valid");
        if !expect_valid {
            if let Some(code) = tc["expectedErrorCode"].as_str() {
                assert!(
                    res.errors.iter().any(|e| e.code == code),
                    "validation [{id}] expects code={code}, got {:?}",
                    res.errors
                );
            }
        }
    }

    // 2. protectedFormCases
    for tc in fixtures["protectedFormCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let bundle: PersonalStyleBundle = serde_json::from_value(tc["bundle"].clone()).unwrap();
        engine.set_personal_style(bundle).unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let use_core = tc["useCoreExclusions"].as_bool().unwrap_or(false);
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            exclude_mode: if use_core { Some("core".into()) } else { None },
            ..AnalyzeOpts::default()
        };
        let spans = engine.find_protected_spans(text, &opts);
        let got_spans: Vec<Value> = spans
            .iter()
            .map(|s| serde_json::json!({ "start": s.start, "end": s.end, "text": s.text }))
            .collect();
        assert_eq!(
            Value::Array(got_spans),
            tc["expectedProtectedSpans"],
            "protected spans [{id}]"
        );
        let issues = engine.analyze_web(text, &opts).unwrap();
        if let Some(forb) = tc["mustNotContainKinds"].as_array() {
            for f in forb {
                let fk = f.as_str().unwrap();
                assert!(
                    !issues
                        .iter()
                        .any(|i| i.kind == fk || i.classification.as_deref() == Some(fk)),
                    "protected [{id}] must not contain {fk}, got {issues:?}"
                );
            }
        }
    }

    // 3. preferredFormCases
    for tc in fixtures["preferredFormCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let bundle: PersonalStyleBundle = serde_json::from_value(tc["bundle"].clone()).unwrap();
        engine.set_personal_style(bundle).unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            ..AnalyzeOpts::default()
        };
        let issues: Vec<Value> = engine
            .analyze_web(text, &opts)
            .unwrap()
            .into_iter()
            .filter(|i| i.kind == "style_preference")
            .map(|i| {
                serde_json::json!({
                    "kind": i.kind,
                    "value": i.value,
                    "expected": i.expected.unwrap_or_default(),
                    "automatic": i.automatic.unwrap_or(false)
                })
            })
            .collect();
        assert_eq!(
            Value::Array(issues),
            tc["expectedIssues"],
            "preferred issues [{id}]"
        );
        if let Some(exp_fix) = tc["expectedLocalFix"].as_str() {
            let fixed = engine.local_fix_web(text, &opts).unwrap();
            assert_eq!(fixed.text, exp_fix, "preferred localFix [{id}]");
        }
    }

    // 4. consistencyCases
    for tc in fixtures["consistencyCases"].as_array().unwrap() {
        let id = tc["id"].as_str().unwrap();
        let bundle: PersonalStyleBundle = serde_json::from_value(tc["bundle"].clone()).unwrap();
        engine.set_personal_style(bundle).unwrap();
        let text = tc["text"].as_str().unwrap();
        let profile = tc["profile"].as_str().unwrap_or("standard");
        let opts = AnalyzeOpts {
            profile: Some(profile.to_string()),
            ..AnalyzeOpts::default()
        };
        let issues: Vec<Value> = engine
            .analyze_web(text, &opts)
            .unwrap()
            .into_iter()
            .filter(|i| i.kind == "style_consistency")
            .map(|i| {
                serde_json::json!({
                    "kind": i.kind,
                    "value": i.value,
                    "expected": i.expected.unwrap_or_default(),
                    "automatic": i.automatic.unwrap_or(false)
                })
            })
            .collect();
        assert_eq!(
            Value::Array(issues),
            tc["expectedIssues"],
            "consistency issues [{id}]"
        );
    }
}

#[cfg(feature = "android-api")]
#[test]
fn recent_android_improvements_work_in_unified_core() {
    let engine = load_full_engine();

    // 1. iPhone stays iPhone at sentence start in strict mode
    let iphone_plan = engine.plan_local_fix_android("iPhone rang.", "strict").unwrap();
    assert_eq!(iphone_plan.text, "iPhone rang.");
    let iphone_web = engine
        .local_fix_web(
            "iPhone rang.",
            &AnalyzeOpts {
                profile: Some("strict".into()),
                ..AnalyzeOpts::default()
            },
        )
        .unwrap();
    assert_eq!(iphone_web.text, "iPhone rang.");

    // 2. Contextual lone `s` -> `a` only where `a` fits
    let s_good = engine
        .plan_local_fix_android("I've got s pickleball event tomorrow.", "standard")
        .unwrap();
    assert_eq!(s_good.text, "I've got a pickleball event tomorrow.");
    let s_keep = engine
        .plan_local_fix_android("Press the s key or wait 10 s.", "standard")
        .unwrap();
    assert_eq!(s_keep.text, "Press the s key or wait 10 s.");

    // 3. Contextual `id` -> `I'd`
    let id_fix = engine
        .plan_local_fix_android("that id love to see", "standard")
        .unwrap();
    assert_eq!(id_fix.text, "that I'd love to see");
    let id_keep = engine
        .plan_local_fix_android("check your user id now", "standard")
        .unwrap();
    assert_eq!(id_keep.text, "check your user id now");

    // 4. Placeholder char (U+FFFC image object) behind finished sentence does not trigger missing end mark
    let img_analysis = engine
        .analyze_android("Hello world.\u{FFFC}", "strict", None, true, false)
        .unwrap();
    assert!(
        !img_analysis.issues.iter().any(|i| i.kind == "punctuation"),
        "placeholder after period should not flag punctuation: {:?}",
        img_analysis.issues
    );

    // 5. Lowercase dictionary words ("walnut", "led") are NOT overwritten by cased vocabulary ("Walnut", "LED")
    let walnut = engine
        .analyze_android("She led him under the walnut tree.", "standard", None, true, false)
        .unwrap();
    assert!(
        !walnut.issues.iter().any(|i| i.kind == "culture"),
        "walnut/led must not flag culture: {:?}",
        walnut.issues
    );

    // 6. Pure split beats v/b/n-drop split ("infront" -> "in front", not "I front"),
    //    while bottom-row v/b/n-for-Space splits still fire when no pure split exists.
    assert_eq!(
        engine.pick_correction("infront", None).unwrap().as_deref(),
        Some("in front")
    );
    let vbn = engine
        .analyze_android("Onlybslight delay inbthe hall.", "standard", None, true, false)
        .unwrap();
    let only_issue = vbn.issues.iter().find(|i| i.value == "Onlybslight").unwrap();
    assert_eq!(
        only_issue.best_fix.as_ref().map(|f| f.to.as_str()),
        Some("Only slight")
    );
    let inb_plan = engine.plan_local_fix_android("meet inbthe hall", "standard").unwrap();
    assert_eq!(inb_plan.text, "meet in the hall");
    let comp = engine
        .analyze_android("Testing a oiecebof software ", "standard", Some(28), true, false)
        .unwrap();
    let oiece = comp.issues.iter().find(|i| i.value == "oiecebof").unwrap();
    assert_eq!(
        oiece.best_fix.as_ref().map(|f| f.to.as_str()),
        Some("piece of")
    );
}

#[cfg(feature = "harper")]
#[test]
fn harper_grammar_integration_works_in_unified_core() {
    let engine = load_full_engine();
    let res = engine
        .analyze_android("This is a apple and its less dense.", "standard", None, true, false)
        .unwrap();
    let grammar_fixes: Vec<String> = res
        .issues
        .iter()
        .filter(|i| i.kind == "grammar")
        .filter_map(|i| i.best_fix.as_ref().map(|f| f.to.clone()))
        .collect();
    assert!(
        grammar_fixes.iter().any(|t| t == "an"),
        "expected 'an' grammar fix, got {grammar_fixes:?}"
    );
    assert!(
        grammar_fixes.iter().any(|t| t == "it's"),
        "expected 'it's' predicate fix, got {grammar_fixes:?}"
    );
}

#[test]
fn unicode_stemmer_and_checked_caps_spans_never_panic() {
    let engine = load_full_engine();

    // Repeated trailing UTF-8 bytes ('丸' = E4 B8 B8, '\u{1000}' = E1 80 80) must never panic
    let _ = engine.rank_of("丸ing");
    let rep = engine.repetition_report("丸ing 丸ing", 3, 25, &AnalyzeOpts::default());
    assert_eq!(rep.total_words, 2);
    let _ = engine.analyze_web("ab1\u{1000}s 丸ing", &AnalyzeOpts::default()).unwrap();

    #[cfg(feature = "android-api")]
    {
        let _ = engine
            .analyze_for_ime("ab1\u{1000}s", "standard", None, 5, false)
            .unwrap();
    }

    // Reversed, out-of-range, and mid-surrogate caps edits must return Err, never panic or corrupt
    use mcphee_core::caps::CapsChange;
    assert!(McPheeEngine::apply_caps_changes(
        "hello",
        &[CapsChange {
            kind: "start".into(),
            start: 4,
            end: 2,
            from: "".into(),
            to: "X".into(),
        }]
    )
    .is_err());
    assert!(McPheeEngine::apply_caps_changes(
        "hello",
        &[CapsChange {
            kind: "start".into(),
            start: 10,
            end: 10,
            from: "".into(),
            to: "X".into(),
        }]
    )
    .is_err());
    // "👋" is UTF-16 indices 0..2; index 1 is mid-surrogate
    assert!(McPheeEngine::apply_caps_changes(
        "👋 hi",
        &[CapsChange {
            kind: "start".into(),
            start: 0,
            end: 1,
            from: "".into(),
            to: "X".into(),
        }]
    )
    .is_err());

    // Long (>64-char) word at sentence start is not truncated
    let long_word = format!("{}word", "a".repeat(76));
    let obs = engine
        .caps_observations(&long_word, &AnalyzeOpts::default())
        .unwrap();
    assert_eq!(obs.starts.len(), 1);
    assert_eq!(obs.starts[0].value.len(), 80);
}

#[test]
fn nosuggest_words_are_blocked_across_all_generators() {
    let root = repo_root();
    let engine = load_full_engine();
    let dic = fs::read_to_string(root.join("vendor/typo/en_US_2026.dic")).unwrap();
    let mut tested = 0usize;
    for line in dic.lines().skip(1) {
        let entry = line.split('\t').next().unwrap_or("").trim();
        let Some((stem, flags)) = entry.split_once('/') else {
            continue;
        };
        if !flags.contains('!') || stem.len() < 3 || !stem.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        tested += 1;
        let first = stem.as_bytes()[0];
        let alt = if first == b'z' { b'x' } else { b'z' } as char;
        let mutated = format!("{alt}{}", &stem[1..]);
        let suggs = engine.suggest(&mutated, 10, None).unwrap();
        assert!(
            !suggs.iter().any(|s| s.eq_ignore_ascii_case(stem)),
            "NOSUGGEST stem '{stem}' leaked into suggest('{mutated}'): {suggs:?}"
        );
        let picked = engine.pick_correction(&mutated, None).unwrap();
        assert!(
            picked.as_deref().map_or(true, |p| !p.eq_ignore_ascii_case(stem)),
            "NOSUGGEST stem '{stem}' leaked into pick_correction('{mutated}'): {picked:?}"
        );
    }
    assert!(tested >= 20, "expected >=20 NOSUGGEST stems in en_US_2026.dic, found {tested}");
}

#[test]
fn contextual_id_respects_sentence_boundaries_and_suggestion_order_is_total() {
    let engine = load_full_engine();

    // Contextual `id` must never cross punctuation or newline boundaries
    for unchanged in ["id. like", "id, like", "id: like", "id\nlike", "user id like"] {
        let res = engine.local_fix_web(unchanged, &AnalyzeOpts::default()).unwrap();
        assert_eq!(res.text, unchanged, "must not rewrite across boundary: {unchanged:?}");
    }
    let fixed = engine
        .local_fix_web("id like to go", &AnalyzeOpts::default())
        .unwrap();
    assert_eq!(fixed.text, "I'd like to go");

    // `tonet` exercises mixed single-word + split candidates; sorting must succeed deterministically
    let s1 = engine.suggest("tonet", 10, None).unwrap();
    let s2 = engine.suggest("tonet", 10, None).unwrap();
    assert_eq!(s1, s2);
    assert!(!s1.is_empty());
}

#[test]
fn viterbi_space_edit_cost_does_not_give_phantom_shift_credit() {
    let engine = load_full_engine();
    // "cata dog" -> "cat a dog" inserts a space before 'a' while KEEPING the space before 'dog'.
    // Its score must exceed LM("cat") + LM("a"|"cat") + LM("dog"|"a") + space_insert_bits (4.0) - eps.
    let hyps = engine
        .decode_phrase_window("cata dog", None, None, 0, None, None)
        .unwrap();
    let cat_a_dog = hyps
        .iter()
        .find(|h| h.text == "cat a dog")
        .expect("expected 'cat a dog' hypothesis");
    let pure_lm = engine.lm_cost(None, "cat")
        + engine.lm_cost(Some("cat"), "a")
        + engine.lm_cost(Some("a"), "dog");
    let space_cost = cat_a_dog.score - pure_lm;
    assert!(
        (space_cost - engine.spec.viterbi.space_insert_bits).abs() < 1e-6,
        "expected space_cost == {} (space_insert_bits), got {space_cost}",
        engine.spec.viterbi.space_insert_bits
    );

    // True shifted space "thec at" -> "the cat" MUST still pay space_shift_bits (4.3)
    let hyps_shift_r = engine
        .decode_phrase_window("thec at", None, None, 0, None, None)
        .unwrap();
    let the_cat_r = hyps_shift_r
        .iter()
        .find(|h| h.text == "the cat")
        .expect("expected 'the cat' from 'thec at'");
    let lm_the_cat = engine.lm_cost(None, "the") + engine.lm_cost(Some("the"), "cat");
    assert!(
        ((the_cat_r.score - lm_the_cat) - engine.spec.viterbi.space_shift_bits).abs() < 1e-6,
        "expected right-shift cost {}, got {}",
        engine.spec.viterbi.space_shift_bits,
        the_cat_r.score - lm_the_cat
    );

    // True left-shifted space "th ecat" -> "the cat" MUST still pay space_shift_bits (4.3)
    let hyps_shift_l = engine
        .decode_phrase_window("th ecat", None, None, 0, None, None)
        .unwrap();
    let the_cat_l = hyps_shift_l
        .iter()
        .find(|h| h.text == "the cat")
        .expect("expected 'the cat' from 'th ecat'");
    assert!(
        ((the_cat_l.score - lm_the_cat) - engine.spec.viterbi.space_shift_bits).abs() < 1e-6,
        "expected left-shift cost {}, got {}",
        engine.spec.viterbi.space_shift_bits,
        the_cat_l.score - lm_the_cat
    );
}

#[test]
fn personal_style_unicode_atomic_configure_and_bundle_consistency() {
    let mut engine = load_full_engine();

    // 1. Empty `{}` bundle must fail validation with UNSUPPORTED_SCHEMA
    let empty_bundle: PersonalStyleBundle = serde_json::from_str("{}").unwrap();
    let val = McPheeEngine::validate_style(&empty_bundle);
    assert!(!val.valid);
    assert!(val.errors.iter().any(|e| e.code == "UNSUPPORTED_SCHEMA"));

    // 2. Atomic failed configure must not mutate prior engine fields
    let prev_profile = engine.default_profile.clone();
    let bad_req = serde_json::json!({
        "cmd": "configure",
        "args": {
            "defaultProfile": "strict",
            "customWords": ["shouldnotcommit"],
            "personalStyle": { "schemaVersion": 99 }
        }
    })
    .to_string();
    let resp: Value = serde_json::from_str(&mcphee_core::dispatch_json(&mut engine, &bad_req)).unwrap();
    assert_eq!(resp["ok"], Value::Bool(false));
    assert_eq!(engine.default_profile, prev_profile);
    assert!(!engine.custom_words.contains("shouldnotcommit"));

    // 3. Unicode boundaries & case matching + bundle customWords/personalTypos honored in classify/localFix
    let style_bundle: PersonalStyleBundle = serde_json::from_value(serde_json::json!({
        "schemaVersion": 1,
        "customWords": [
            { "id": "cw1", "form": "Éclair" },
            { "id": "cw2", "form": "xqzword" }
        ],
        "personalTypos": [
            { "id": "pt1", "wrong": "fobar", "right": "foobar" }
        ],
        "preferredForms": [
            { "id": "pf1", "from": "bar", "to": "tap", "profiles": ["standard"], "mode": "enforce" }
        ]
    }))
    .unwrap();
    engine.set_personal_style(style_bundle).unwrap();

    // Protected Unicode form matches case-insensitively
    let spans = engine.find_protected_spans("An Éclair and éclair.", &AnalyzeOpts::default());
    assert_eq!(spans.len(), 2, "both Éclair and éclair must be protected: {spans:?}");

    // Unicode word boundary: `bar` must NOT match inside `ébar` or `baré`
    let boundary_fix = engine
        .local_fix_web("ébar baré bar", &AnalyzeOpts::default())
        .unwrap();
    assert_eq!(boundary_fix.text, "ébar baré tap");

    // Bundle custom word is classified "ok", bundle personal typo is fixed
    assert_eq!(engine.classify("xqzword", None).unwrap(), "ok");
    let pt_fix = engine
        .local_fix_web("use fobar here", &AnalyzeOpts::default())
        .unwrap();
    assert_eq!(pt_fix.text, "use foobar here");
}

#[test]
fn web_and_android_correction_policy_and_dict_isolation_match() {
    let mut engine = load_full_engine();

    // 1. No dictionary selection leakage across calls
    let mut union_opts = AnalyzeOpts::default();
    union_opts.checkers.insert(
        "spell".into(),
        mcphee_core::CheckerOverride {
            enabled: Some(true),
            order: None,
            params: Default::default(),
        },
    );
    let _ = engine.analyze_web("amongst", &union_opts).unwrap();
    assert_eq!(
        engine.classify("amongst", None).unwrap(),
        engine.classify("amongst", Some(&AnalyzeOpts::default())).unwrap()
    );

    // 2. Corrupt/empty dictionary and unsupported SET encoding fail loudly
    assert!(mcphee_core::HunspellDict::parse_bytes("empty", b"SET UTF-8\n", b"0\n").is_err());
    assert!(mcphee_core::HunspellDict::parse_bytes("badenc", b"SET KOI8-R\n", b"1\nhello\n").is_err());
    assert!(mcphee_core::HunspellDict::parse_bytes("badutf8", b"SET UTF-8\n", b"1\n\xff\xfe\n").is_err());

    // 3. Deterministic Hunspell export order
    let d1 = engine.dict_2026.as_ref().unwrap();
    assert_eq!(d1.suggestable_words(2, 10), d1.suggestable_words(2, 10));
    assert_eq!(d1.capitalized_only_words(), d1.capitalized_only_words());

    // 4. Web and Android produce identical spans and text on customForms + URLs
    engine.set_custom_forms(&["WeIrD".into()]);
    let web_weird = engine
        .local_fix_web("wierd https://example.com/teh", &AnalyzeOpts::default())
        .unwrap();
    assert_eq!(web_weird.text, "WeIrD https://example.com/teh");

    #[cfg(feature = "android-api")]
    {
        let android_weird = engine
            .plan_local_fix_android("wierd https://example.com/teh", "standard")
            .unwrap();
        assert_eq!(android_weird.text, web_weird.text);
        assert_eq!(android_weird.edits.len(), web_weird.edits.len());
        assert_eq!(android_weird.edits[0].start, web_weird.edits[0].start);
        assert_eq!(android_weird.edits[0].end, web_weird.edits[0].end);
        assert_eq!(android_weird.edits[0].to, web_weird.edits[0].to);
    }

    // 5. Plural key parity for 4-letter -s words ("owls", "jugs", "yaks")
    assert_eq!(mcphee_core::text::plural_key("owls"), "owls");
    assert_eq!(mcphee_core::text::plural_key("jugs"), "jugs");
    assert_eq!(mcphee_core::text::plural_key("yaks"), "yaks");
    assert_eq!(mcphee_core::text::plural_key("apples"), "apple");

    // 6. Custom words and host extraWords are accepted as spelling but NOT silently
    // exempt from repetition unless explicitly approved via ignored_repeats / repeat_exempt_words.
    engine.custom_words.insert("quuxology".into());
    engine.extra_words.insert("blorfington".into());
    let sample = "We studied quuxology yesterday, met blorfington at noon, reviewed quuxology again, and called blorfington later.";
    let issues = engine.analyze_web(sample, &AnalyzeOpts::default()).unwrap();
    assert!(!issues.iter().any(|i| i.kind == "word"), "custom/extra words pass spelling");
    assert!(
        issues.iter().any(|i| (i.kind == "echo" || i.kind == "obscure") && i.value == "quuxology"),
        "repeated custom word must be flagged until explicitly approved"
    );
    assert!(
        issues.iter().any(|i| (i.kind == "echo" || i.kind == "obscure") && i.value == "blorfington"),
        "repeated extra word must be flagged until explicitly approved"
    );
    let rep = engine.repetition_report(sample, 3, 25, &AnalyzeOpts::default());
    assert!(rep.rows.iter().any(|r| r.value == "quuxology"));
    engine.ignored_repeats.insert("quuxology".into());
    engine.repeat_exempt_words.insert("blorfington".into());
    let approved = engine.analyze_web(sample, &AnalyzeOpts::default()).unwrap();
    assert!(!approved.iter().any(|i| i.kind == "echo" || i.kind == "obscure"));
    let rep_after = engine.repetition_report(sample, 3, 25, &AnalyzeOpts::default());
    assert!(!rep_after.rows.iter().any(|r| r.value == "blorfington"));
}
