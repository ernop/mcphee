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
    engine.load_primary_dict_bytes(
        &fs::read(root.join("vendor/typo/en_US.aff")).unwrap(),
        &fs::read(root.join("vendor/typo/en_US.dic")).unwrap(),
    );
    engine.load_dict_2026_bytes(
        &fs::read(root.join("vendor/typo/en_US_2026.aff")).unwrap(),
        &fs::read(root.join("vendor/typo/en_US_2026.dic")).unwrap(),
    );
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
    let mut engine = load_full_engine();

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

        let android_plan = engine.plan_local_fix_android(text, profile).unwrap();
        assert_eq!(android_plan.text, expected, "android localFix [{id}]");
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

#[test]
fn recent_android_improvements_work_in_unified_core() {
    let mut engine = load_full_engine();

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
    let mut engine = load_full_engine();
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
