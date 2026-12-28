//! Exhaustive unit tests ported from the retired Kotlin internal test suites:
//! `TouchChancesTest`, `PressReadingTest`, `NearestWordsTest`, `WordOddsTest`,
//! `BeginningOddsTest`, `LiveReadingTest`, `ListedWordsTest`, and `LetterOrderTest`.

use mcphee_typing::geometry::{KeyGeometry, KeyGeometrySpec, SwipePoint, ROW_ASPECT};
use mcphee_typing::lexicon::{
    default_contractions, letter_index, letter_order_of, parse_word_list, share_at,
    ContractionLongForm, ListedWords, SwipeBigramTable, WordsByLetters, SUBJECTS,
};
use mcphee_typing::meant_word::{
    BeginningOdds, BestList, FoundNearest, GeneralWordInput, GeneralWords, LiveReading,
    MeantWordRule, Mixture, NearestWords, PressReading, Spread, TapPress, TouchChances,
    WhileTyping, WordOdds, PRESS_IMPOSSIBLE, PRESS_SLIP,
};
use mcphee_typing::personal_model::{
    context_of, FieldCaps, PersonalTypingModel, PersonalTypingModelBuilder, TextSource,
    SENTENCE_START,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

struct SimpleRng(u64);

impl SimpleRng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
    fn next_range(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.next_usize(hi - lo)
    }
    fn next_bool(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }
    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.next_usize(i + 1);
            slice.swap(i, j);
        }
    }
}

fn default_spread() -> Spread {
    Spread {
        x: 0.0265,
        y: 0.1533,
    }
}

fn default_stray() -> f32 {
    0.005
}

fn astra_geometry() -> Arc<KeyGeometry> {
    // Representative compact merged-key layout mirroring C16 Astra (merged qwer, yuh, okp, aczx, dfb, ijgv, ml).
    let rows: [(&str, f32, f32); 3] = [
        ("qwer t yuh okp", 0.0, 0.0),
        ("aczx s dfb ijgv", 0.0, ROW_ASPECT),
        ("n ml", 1.5, ROW_ASPECT * 2.0),
    ];
    let mut key_x = vec![0.0f32; 26];
    let mut key_y = vec![0.0f32; 26];
    let mut merged = vec![String::new(); 26];
    let mut tap_letters = vec!['a'; 26];
    for (row_spec, start_x, y) in rows {
        for (c, grp) in row_spec.split_whitespace().enumerate() {
            let x = start_x + c as f32 + 0.5;
            let tap_ch = match grp {
                "qwer" => 'e',
                "yuh" => 'h',
                "okp" => 'o',
                "aczx" => 'a',
                "dfb" => 'd',
                "ijgv" => 'i',
                "ml" => 'l',
                _ => grp.chars().next().unwrap(),
            };
            for ch in grp.chars() {
                let i = (ch as u8 - b'a') as usize;
                key_x[i] = x;
                key_y[i] = y;
                if grp.len() > 1 {
                    merged[i] = grp.to_string();
                }
                tap_letters[i] = tap_ch;
            }
        }
    }
    let mut space_below = vec![None; 52];
    for ch in b"nml" {
        let i = (*ch - b'a') as usize;
        space_below[2 * i] = Some(1.0);
        space_below[2 * i + 1] = Some(4.0);
    }
    Arc::new(
        KeyGeometry::from_spec(KeyGeometrySpec {
            key_x,
            key_y,
            merged_groups: merged,
            max_letter_row_y: ROW_ASPECT * 2.0,
            row_width: 6.0,
            space_below_x: space_below,
            tap_letters,
            key_width: 1.0,
            space_neighbors: None,
            letters_area: None,
            rooms: None,
            space_polygons_in_spreads: None,
            geometry_id: None,
        })
        .unwrap(),
    )
}

fn touches_on(board: &Arc<KeyGeometry>, stray: f32) -> Arc<TouchChances> {
    let kx = board.key_x;
    let ky = board.key_y;
    Arc::new(TouchChances::new(
        Arc::clone(board),
        kx,
        ky,
        default_spread(),
        stray,
    ))
}

fn mixture(
    own_pair: f32,
    own_word: f32,
    general_pair: f32,
    general_word: f32,
    known_word: f32,
    web_word: f32,
    spelling: f32,
) -> Mixture {
    Mixture {
        own_pair,
        own_word,
        general_pair,
        general_word,
        known_word,
        web_word,
        spelling,
    }
}

fn build_personal_from_texts(texts: &[&str]) -> Arc<PersonalTypingModel> {
    let mut b = PersonalTypingModelBuilder::new();
    for (i, text) in texts.iter().enumerate() {
        let sid = (i + 1) as i64;
        b.add_write(sid, Some(text));
        b.add_session_text(
            Some(text),
            Some(sid),
            TextSource::DraftCommit,
            None,
            FieldCaps::Sentences,
            None,
        );
    }
    Arc::new(b.build(&|_: &str| true))
}

// =========================================================================
// TouchChancesTest
// =========================================================================

#[test]
fn touch_chances_every_press_lands_somewhere() {
    let classic = Arc::new(KeyGeometry::qwerty_classic());
    let astra = astra_geometry();
    for board in [classic, astra] {
        let touches = touches_on(&board, default_stray());
        let half = ROW_ASPECT / 2.0;
        let height = board.max_letter_row_y + ROW_ASPECT;
        let steps = 80;
        let mut sum_g = 0.0f64;
        let mut buf = [0.0f32; 26];
        for i in 0..steps {
            for j in 0..steps {
                let x = board.row_width * (i as f32 + 0.5) / steps as f32;
                let y = -half + height * (j as f32 + 0.5) / steps as f32;
                touches.of_point(SwipePoint { x, y }, &mut buf, 0);
                sum_g += (buf[(b'g' - b'a') as usize] as f64).exp();
            }
        }
        let mean_g = sum_g / (steps * steps) as f64;
        let integral = mean_g * board.row_width as f64 * height as f64;
        assert!((integral - 1.0).abs() < 0.015, "integral={integral}");
    }
}

#[test]
fn touch_chances_spread_around_aim_point() {
    let classic = Arc::new(KeyGeometry::qwerty_classic());
    let astra = astra_geometry();
    let spread = default_spread();
    for board in [classic, astra] {
        for moved in [0.0f32, 0.2] {
            let mut kx = board.key_x;
            let mut ky = board.key_y;
            for i in 0..26 {
                kx[i] += moved;
                ky[i] -= moved;
            }
            let touches = TouchChances::new(Arc::clone(&board), kx, ky, spread, default_stray());
            let g = (b'g' - b'a') as usize;
            let chance = |sr: f32, sd: f32| {
                let mut buf = [0.0f32; 26];
                touches.of_point(
                    SwipePoint {
                        x: board.key_x(g) + moved + sr * spread.x * board.row_width,
                        y: board.key_y(g) - moved + sd * spread.y * ROW_ASPECT,
                    },
                    &mut buf,
                    0,
                );
                buf[g]
            };
            let c0 = chance(0.0, 0.0);
            assert!((chance(1.0, 0.0) - c0 + 0.5).abs() < 0.01);
            assert!((chance(0.0, -1.0) - c0 + 0.5).abs() < 0.01);
            assert!((chance(-2.0, 0.0) - c0 + 2.0).abs() < 0.03);
        }
    }
}

#[test]
fn touch_chances_stray_press_uniform_and_monotone() {
    let classic = Arc::new(KeyGeometry::qwerty_classic());
    let touches = touches_on(&classic, default_stray());
    let anywhere =
        (default_stray() / (classic.row_width * (classic.max_letter_row_y + ROW_ASPECT))).ln();
    let mut buf = [0.0f32; 26];
    touches.of_point(SwipePoint { x: 9.5, y: 0.0 }, &mut buf, 0);
    assert!((buf[0] - anywhere).abs() < 1e-3);
    touches.of_point(SwipePoint { x: 5.0, y: 2.5 }, &mut buf, 0);
    assert!((buf[(b'q' - b'a') as usize] - anywhere).abs() < 1e-3);

    let mut prev = f32::INFINITY;
    for step in 0..=300 {
        touches.of_point(
            SwipePoint {
                x: classic.key_x(0) + step as f32 / 100.0,
                y: classic.key_y(0),
            },
            &mut buf,
            0,
        );
        let cur = buf[0];
        if step > 0 {
            assert!(cur <= prev && prev - cur < 0.2, "prev={prev} cur={cur}");
        }
        prev = cur;
    }
}

#[test]
fn touch_chances_press_without_place_equals_mean_over_key() {
    let classic = Arc::new(KeyGeometry::qwerty_classic());
    let touches = touches_on(&classic, default_stray());
    let half = ROW_ASPECT / 2.0;
    let steps = 80;
    for typed in [b'g', b'a', b'm'] {
        let idx = (typed - b'a') as usize;
        let x0 = classic.key_x(idx);
        let y0 = classic.key_y(idx);
        let mut sums = [0.0f64; 26];
        let mut buf = [0.0f32; 26];
        for i in 0..steps {
            for j in 0..steps {
                let x = (x0 - 0.5) + (i as f32 + 0.5) / steps as f32;
                let y = (y0 - half) + ROW_ASPECT * (j as f32 + 0.5) / steps as f32;
                touches.of_point(SwipePoint { x, y }, &mut buf, 0);
                for l in 0..26 {
                    sums[l] += (buf[l] as f64).exp();
                }
            }
        }
        let mut known = [0.0f32; 26];
        touches.of_key(typed, &mut known, 0);
        for l in 0..26 {
            let mean = sums[l] / (steps * steps) as f64;
            assert!(
                (mean.ln() - known[l] as f64).abs() < 0.015,
                "typed={} letter={}: mean_ln={} known={}",
                typed as char,
                (b'a' + l as u8) as char,
                mean.ln(),
                known[l]
            );
        }
    }
}

#[test]
fn touch_chances_merged_letters_equal_and_space_low_band() {
    let astra = astra_geometry();
    let ta = touches_on(&astra, default_stray());
    let mut kbuf = [0.0f32; 26];
    ta.of_key(b'h', &mut kbuf, 0);
    let mut pbuf = [0.0f32; 26];
    ta.of_point(
        SwipePoint {
            x: astra.key_x((b'h' - b'a') as usize) + 0.3,
            y: astra.key_y((b'h' - b'a') as usize),
        },
        &mut pbuf,
        0,
    );
    for ch in [kbuf, pbuf] {
        assert_eq!(ch[(b'h' - b'a') as usize], ch[(b'y' - b'a') as usize]);
        assert_eq!(ch[(b'h' - b'a') as usize], ch[(b'u' - b'a') as usize]);
        assert!(ch[(b'h' - b'a') as usize] > ch[(b't' - b'a') as usize] + 1.0);
    }

    let classic = Arc::new(KeyGeometry::qwerty_classic());
    let tc = touches_on(&classic, default_stray());
    for letter in [b'b', b'g', b't'] {
        let y = classic.key_y((letter - b'a') as usize);
        assert_eq!(letter == b'b', tc.may_mean_space(letter, None));
        assert_eq!(
            letter == b'b',
            tc.may_mean_space(
                letter,
                Some(SwipePoint {
                    x: classic.key_x((letter - b'a') as usize),
                    y
                })
            )
        );
    }
    assert!(tc.may_mean_space(
        b'b',
        Some(SwipePoint {
            x: classic.key_x(1),
            y: 3.0
        })
    ));
    assert!(tc.may_mean_space(
        b'g',
        Some(SwipePoint {
            x: classic.key_x(6),
            y: 1.7
        })
    ));
    assert!(!tc.may_mean_space(
        b'g',
        Some(SwipePoint {
            x: classic.key_x(6),
            y: 1.5
        })
    ));

    for (z, expected) in [
        (0.0f32, 0.5),
        (1.0, 0.8413447),
        (2.0, 0.9772499),
        (-1.0, 0.1586553),
        (-3.0, 0.0013499),
        (40.0, 1.0),
        (-40.0, 0.0),
    ] {
        assert!(
            (TouchChances::below(z) - expected).abs() < 2e-7,
            "z={z}: got {}",
            TouchChances::below(z)
        );
    }
}

// =========================================================================
// PressReadingTest
// =========================================================================

fn middle_of(board: &KeyGeometry, ch: char) -> SwipePoint {
    let i = (ch as u8 - b'a') as usize;
    SwipePoint {
        x: board.key_x(i),
        y: board.key_y(i),
    }
}

fn make_press(ch: char, at: Option<SwipePoint>, chosen: bool, whole: bool) -> TapPress {
    TapPress {
        ch,
        point: at,
        is_space: false,
        key: Some(ch),
        was_read: false,
        chosen,
        whole,
        again: false,
        is_only_letter: false,
        typed: Some(chosen || at.is_some()),
    }
}

#[test]
fn press_reading_slips_and_touches() {
    let board = Arc::new(KeyGeometry::qwerty_classic());
    let touches = touches_on(&board, default_stray());
    let make_reading = |typed: &str| {
        let presses: Vec<TapPress> = typed
            .chars()
            .map(|c| make_press(c, Some(middle_of(&board, c)), false, false))
            .collect();
        PressReading::new(typed, &presses, &touches)
    };
    let cases = [
        ("world", "world", [0, 0, 0, 0]),
        ("wprld", "world", [0, 0, 0, 0]),
        ("wrold", "world", [1, 0, 0, 0]),
        ("woorld", "world", [0, 1, 0, 0]),
        ("wrld", "world", [0, 0, 1, 0]),
        ("wrodl", "world", [2, 0, 0, 0]),
        ("dont", "don't", [0, 0, 0, 0]),
        ("ofthe", "of the", [0, 0, 0, 0]),
        ("ofbthe", "of the", [0, 0, 0, 1]),
        ("ofgthe", "of the", [0, 1, 0, 0]),
        ("ofbtge", "of the", [0, 0, 0, 1]),
    ];
    for (typed, word, slips) in cases {
        let mut r = make_reading(typed);
        assert!(r.align(word), "{typed} as {word}");
        assert_eq!(
            [r.swapped, r.extra, r.missed, r.on_space],
            slips,
            "{typed} as {word}"
        );
    }
    let mut gbuf = [0.0f32; 26];
    touches.of_point(middle_of(&board, 'g'), &mut gbuf, 0);
    let letter = gbuf[(b'g' - b'a') as usize];
    for (typed, word, letters) in [
        ("world", "world", 5),
        ("woorld", "world", 5),
        ("wrld", "world", 4),
        ("wrold", "world", 5),
        ("ofbthe", "of the", 5),
    ] {
        let mut r = make_reading(typed);
        assert!(r.align(word));
        assert!((r.touch - letters as f32 * letter).abs() < 0.01);
    }
}

#[test]
fn press_reading_every_reading_is_optimal_3000_trials() {
    let board = Arc::new(KeyGeometry::qwerty_classic());
    let touches = touches_on(&board, default_stray());
    let mut rng = SimpleRng::new(7);
    let letters = b"asdfgqwertzxcvb";

    fn best_rec(
        i: usize,
        j: usize,
        typed: &[u8],
        word: &[u8],
        presses: &[TapPress],
        fit: &[f32],
        touches: &TouchChances,
        memo: &mut [Option<f32>],
        cols: usize,
    ) -> f32 {
        if i == typed.len() && j == word.len() {
            return 0.0;
        }
        let idx = i * cols + j;
        if let Some(v) = memo[idx] {
            return v;
        }
        let mut top = PRESS_IMPOSSIBLE;
        let is_space = j < word.len() && word[j] == b' ';
        if i < typed.len() && j < word.len() {
            if !is_space {
                let v = fit[i * 26 + (word[j] - b'a') as usize]
                    + best_rec(i + 1, j + 1, typed, word, presses, fit, touches, memo, cols);
                if v > top {
                    top = v;
                }
            }
            if is_space
                && !presses[i].chosen
                && touches.may_mean_space(typed[i], presses[i].point)
            {
                let v = best_rec(i + 1, j + 1, typed, word, presses, fit, touches, memo, cols)
                    - PRESS_SLIP;
                if v > top {
                    top = v;
                }
            }
            if i + 1 < typed.len() && j + 1 < word.len() && !is_space && word[j + 1] != b' ' {
                let v = fit[i * 26 + (word[j + 1] - b'a') as usize]
                    + fit[(i + 1) * 26 + (word[j] - b'a') as usize]
                    + best_rec(i + 2, j + 2, typed, word, presses, fit, touches, memo, cols)
                    - PRESS_SLIP;
                if v > top {
                    top = v;
                }
            }
        }
        if i < typed.len() && !presses[i].chosen {
            let v =
                best_rec(i + 1, j, typed, word, presses, fit, touches, memo, cols) - PRESS_SLIP;
            if v > top {
                top = v;
            }
        }
        if j < word.len() {
            let pen = if is_space { 0.0 } else { PRESS_SLIP };
            let v = best_rec(i, j + 1, typed, word, presses, fit, touches, memo, cols) - pen;
            if v > top {
                top = v;
            }
        }
        memo[idx] = Some(top);
        top
    }

    for _ in 0..3_000 {
        let tlen = rng.next_range(1, 6);
        let typed: String = (0..tlen)
            .map(|_| letters[rng.next_usize(letters.len())] as char)
            .collect();
        let wlen = rng.next_range(1, 7);
        let mut word: Vec<u8> = (0..wlen)
            .map(|_| letters[rng.next_usize(letters.len())])
            .collect();
        if wlen > 3 && rng.next_bool() {
            word[2] = b' ';
        }
        let word_str = String::from_utf8(word.clone()).unwrap();
        let presses: Vec<TapPress> = typed
            .chars()
            .map(|c| {
                let at = middle_of(&board, c);
                match rng.next_usize(12) {
                    0 => make_press(c, None, false, false),
                    1 => make_press(c, Some(at), true, false),
                    _ => make_press(
                        c,
                        Some(SwipePoint {
                            x: at.x + rng.next_f32() - 0.5,
                            y: at.y + rng.next_f32() - 0.5,
                        }),
                        false,
                        false,
                    ),
                }
            })
            .collect();
        let mut reading = PressReading::new(&typed, &presses, &touches);
        let cols = word.len() + 1;
        let mut memo = vec![None; (typed.len() + 1) * cols];
        let expected = best_rec(
            0,
            0,
            typed.as_bytes(),
            &word,
            &presses,
            &reading.fit,
            &touches,
            &mut memo,
            cols,
        );
        let possible = expected > PRESS_IMPOSSIBLE / 2.0;
        assert_eq!(possible, reading.align(&word_str), "{typed} as {word_str}");
        if possible {
            let slips = reading.swapped + reading.extra + reading.missed + reading.on_space;
            let got = reading.touch - PRESS_SLIP * slips as f32;
            assert!(
                (expected - got).abs() < 0.01,
                "{typed} as {word_str}: expected={expected} got={got}"
            );
        }
    }
}

#[test]
fn press_reading_certain_letters_and_apostrophes() {
    let board = Arc::new(KeyGeometry::qwerty_classic());
    let touches = touches_on(&board, default_stray());
    let reads = |presses: &[TapPress], word: &str| {
        let typed: String = presses.iter().map(|p| p.ch).collect();
        PressReading::new(&typed, presses, &touches).align(word)
    };
    let tapped: Vec<TapPress> = "hear"
        .chars()
        .map(|c| make_press(c, Some(middle_of(&board, c)), false, false))
        .collect();
    assert!(reads(&tapped, "year"));
    for certain in [
        make_press('h', Some(middle_of(&board, 'h')), true, false),
        make_press('h', None, false, true),
    ] {
        let mut presses = vec![certain];
        presses.extend_from_slice(&tapped[1..]);
        assert!(!reads(&presses, "year"));
        assert!(!reads(&presses, "ear"));
        assert!(reads(&presses, "hear"));
        assert!(reads(&presses, "heat"));
    }
    let low: Vec<TapPress> = "ofbthe"
        .chars()
        .enumerate()
        .map(|(i, c)| make_press(c, Some(middle_of(&board, c)), i == 2, false))
        .collect();
    assert!(!reads(&low, "of the"));

    let apos_presses: Vec<TapPress> = "don't"
        .chars()
        .map(|c| {
            if c == '\'' {
                make_press(c, None, false, false)
            } else {
                make_press(c, Some(middle_of(&board, c)), false, false)
            }
        })
        .collect();
    let mut r = PressReading::new("don't", &apos_presses, &touches);
    assert_eq!(r.size, 4);
    assert!(r.align("don't"));
    assert_eq!([r.swapped, r.extra, r.missed, r.on_space], [0, 0, 0, 0]);
    assert!(!r.align("d0nt"));
}

// =========================================================================
// NearestWordsTest
// =========================================================================

#[test]
fn nearest_words_matches_exhaustive_search() {
    let classic = Arc::new(KeyGeometry::qwerty_classic());
    let astra = astra_geometry();
    let mut rng = SimpleRng::new(11);

    let make_words = |rng: &mut SimpleRng, count: usize, letters: &[u8], apos: bool| -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for _ in 0..count {
            let len = rng.next_range(1, 7);
            let mut w: String = (0..len)
                .map(|_| letters[rng.next_usize(letters.len())] as char)
                .collect();
            if apos && len > 2 && rng.next_usize(5) == 0 {
                let last = w.pop().unwrap();
                w.push('\'');
                w.push(last);
            }
            if seen.insert(w.clone()) {
                out.push(w);
            }
        }
        out
    };

    let fit_step = |r: &PressReading, i: usize, ch: u8| -> f64 {
        (r.fit[i * 26 + (ch - b'a') as usize] as f64 * 1024.0).round() / 1024.0
    };

    let check_best = |found: &BestList,
                      most: usize,
                      words: &[String],
                      way: &str,
                      fit_fn: &dyn Fn(&[u8], usize) -> Option<f64>| {
        let mut expected: Vec<(usize, f64)> = words
            .iter()
            .enumerate()
            .filter_map(|(place, w)| {
                let clean: Vec<u8> = w.bytes().filter(|&b| b != b'\'').collect();
                fit_fn(&clean, place).map(|f| (place, f))
            })
            .collect();
        expected.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        expected.truncate(most);
        let got_words: Vec<&str> = (0..found.size)
            .map(|i| words[found.places[i]].as_str())
            .collect();
        let exp_words: Vec<&str> = expected.iter().map(|(p, _)| words[*p].as_str()).collect();
        assert_eq!(exp_words, got_words, "{way}");
        for (i, &(_, f)) in expected.iter().enumerate() {
            assert!((f - found.fit_at(i) as f64).abs() < 1e-4, "{way}");
        }
    };

    for board in [&classic, &astra] {
        let touches = touches_on(board, default_stray());
        for round in 0..60 {
            let letters: &[u8] = match round % 3 {
                0 => b"asdewq",
                1 => b"abcdefghijklmnopqrstuvwxyz",
                _ => b"io",
            };
            let listed = make_words(&mut rng, 400, letters, true);
            let listed_set: HashSet<&String> = listed.iter().collect();
            let own: Vec<String> = make_words(&mut rng, 60, letters, false)
                .into_iter()
                .filter(|w| !listed_set.contains(w))
                .collect();
            let tlen = rng.next_range(1, 7);
            let typed: String = (0..tlen)
                .map(|_| letters[rng.next_usize(letters.len())] as char)
                .collect();
            let placed = rng.next_usize(4) > 0;
            let presses: Vec<TapPress> = typed
                .chars()
                .map(|c| {
                    let at = SwipePoint {
                        x: board.key_x((c as u8 - b'a') as usize) + rng.next_f32() - 0.5,
                        y: board.key_y((c as u8 - b'a') as usize) + rng.next_f32() - 0.5,
                    };
                    make_press(c, if placed { Some(at) } else { None }, false, false)
                })
                .collect();
            let reading = PressReading::new(&typed, &presses, &touches);
            let mut found = FoundNearest::new(30, 8, 15, 12);
            let mut nw = NearestWords::new(&reading);
            let lo = letter_order_of(&listed);
            let oo = letter_order_of(&own);
            let w_listed = WordsByLetters::new(&listed, &lo);
            let w_own = WordsByLetters::new(&own, &oo);
            if round % 2 == 0 {
                nw.search(&w_listed, &mut found, 0);
                nw.search(&w_own, &mut found, listed.len());
            } else {
                nw.search(&w_own, &mut found, listed.len());
                nw.search(&w_listed, &mut found, 0);
            }
            let mut words = listed.clone();
            words.extend(own.iter().cloned());
            let n = typed.len();

            check_best(&found.same_number, 30, &words, "same", &|w, _| {
                if w.len() == n {
                    Some((0..n).map(|i| fit_step(&reading, i, w[i])).sum())
                } else {
                    None
                }
            });
            check_best(&found.swapped, 8, &words, "swapped", &|w, _| {
                if w.len() != n {
                    return None;
                }
                (0..n.saturating_sub(1))
                    .filter(|&at| w[at] != w[at + 1])
                    .map(|at| {
                        (0..n)
                            .map(|i| {
                                let p = if i == at {
                                    at + 1
                                } else if i == at + 1 {
                                    at
                                } else {
                                    i
                                };
                                fit_step(&reading, p, w[i])
                            })
                            .sum::<f64>()
                    })
                    .reduce(f64::max)
            });
            check_best(&found.one_press_too_many, 15, &words, "extra", &|w, _| {
                if n < 3 || w.len() != n - 1 {
                    return None;
                }
                (0..n)
                    .map(|dropped| {
                        (0..w.len())
                            .map(|i| fit_step(&reading, if i < dropped { i } else { i + 1 }, w[i]))
                            .sum::<f64>()
                    })
                    .reduce(f64::max)
            });
            check_best(&found.one_letter_missed, 12, &words, "missed", &|w, _| {
                if n < 2 || w.len() != n + 1 {
                    return None;
                }
                (0..=n)
                    .map(|missed| {
                        let mut sum = 0.0;
                        let mut pi = 0;
                        for (wi, &ch) in w.iter().enumerate() {
                            if wi == missed {
                                continue;
                            }
                            sum += fit_step(&reading, pi, ch);
                            pi += 1;
                        }
                        sum
                    })
                    .reduce(f64::max)
            });
        }
    }

    // searchPart test
    let touches = touches_on(&classic, default_stray());
    for round in 0..60 {
        let letters: &[u8] = if round % 2 == 0 {
            b"asdewq"
        } else {
            b"abcdefghijklmnopqrstuvwxyz"
        };
        let words = make_words(&mut rng, 400, letters, true);
        let tlen = rng.next_range(2, 9);
        let typed: String = (0..tlen)
            .map(|_| b"asdewq"[rng.next_usize(6)] as char)
            .collect();
        let presses: Vec<TapPress> = typed
            .chars()
            .map(|c| {
                let at = SwipePoint {
                    x: classic.key_x((c as u8 - b'a') as usize) + rng.next_f32() - 0.5,
                    y: classic.key_y((c as u8 - b'a') as usize) + rng.next_f32() - 0.5,
                };
                make_press(c, Some(at), false, false)
            })
            .collect();
        let reading = PressReading::new(&typed, &presses, &touches);
        let frequency: Vec<f32> = (0..words.len()).map(|i| -((i / 40) as f32) / 8.0).collect();
        let from = rng.next_usize(typed.len());
        let count = rng.next_range(1, typed.len() - from + 1);
        let mut found = BestList::new(5);
        let order = letter_order_of(&words);
        let wbl = WordsByLetters::new(&words, &order);
        let mut nw = NearestWords::new(&reading);
        nw.search_part(&wbl, from, count, &mut found, |p| frequency[p]);
        check_best(&found, 5, &words, "part", &|w, place| {
            if w.len() != count {
                None
            } else {
                Some(
                    (0..count)
                        .map(|i| fit_step(&reading, from + i, w[i]))
                        .sum::<f64>()
                        + frequency[place] as f64,
                )
            }
        });
    }

    // WordsByLetters & BestList tie-breaking
    let sample: Vec<String> = ["ten", "tea", "a", "its", "team", "it's", "ate", "zoo", "'"]
        .into_iter()
        .map(String::from)
        .collect();
    let order = letter_order_of(&sample);
    let wbl = WordsByLetters::new(&sample, &order);
    let three = wbl.of(3);
    let got_three: Vec<&str> = three.places.iter().map(|&p| sample[p].as_str()).collect();
    assert_eq!(got_three, vec!["ate", "its", "it's", "tea", "ten", "zoo"]);
    assert_eq!(three.shared, vec![0, 0, 3, 0, 2, 0]);
    assert_eq!(three.first, Some(0));
    assert_eq!(wbl.of(1).first, Some(2));
    for none in [0, 2, 5, 40] {
        assert_eq!(wbl.of(none).first, None);
    }

    let mut offered = vec![(0, 5.0f32), (1, 7.0), (2, 7.0), (3, 6.0), (4, 9.0), (5, 7.0)];
    for _ in 0..20 {
        rng.shuffle(&mut offered);
        let mut best = BestList::new(2);
        for &(place, fit) in &offered {
            best.offer(place, fit);
        }
        assert_eq!(best.places, vec![4, 1]);
        assert_eq!(best.size, 2);
        assert_eq!(best.bar, 7.0);
    }
    let mut few = BestList::new(3);
    few.offer(0, 1.0);
    assert_eq!(few.bar, f32::NEG_INFINITY);
    few.offer(1, f32::NEG_INFINITY);
    assert_eq!(few.size, 1);
}

// =========================================================================
// WordOddsTest
// =========================================================================

#[test]
fn word_odds_all_seven_estimates_and_combinators() {
    let raw_words = ["the", "fox", "red", "didn't", "vixen"];
    let mut word_inputs: Vec<GeneralWordInput> = raw_words
        .iter()
        .enumerate()
        .map(|(rank, &text)| GeneralWordInput {
            text: text.to_string(),
            rank: rank as i32,
            list_id: if text.contains('\'') { -1 } else { rank as i32 },
            may_be_written: text != "vixen",
        })
        .collect();
    word_inputs.reverse();
    let known_typed: Vec<String> = (0..199).map(|i| format!("known{i}")).collect();
    let web: HashSet<String> = ["zorp", "wibnet", "foxx", "quagga"]
        .into_iter()
        .map(String::from)
        .collect();
    let general = Arc::new(GeneralWords::new(word_inputs, Vec::new(), known_typed, web));
    let listed_words = Arc::new(ListedWords::new(
        raw_words.iter().map(|s| s.to_string()).collect(),
        SwipeBigramTable::parse("0 2:3 1:6\n"),
    ));
    let personal = build_personal_from_texts(&["Red fox. Red vixen", "the old red fox"]);
    let listed_set: HashSet<&str> = ["the", "fox", "red", "didn't", "vixen", "quagga"]
        .into_iter()
        .collect();
    let is_listed = |w: &str| listed_set.contains(w);
    let impossible = -69.0f32;

    // 1. Own pairs and words
    let pair = WordOdds::new(
        Arc::clone(&general),
        Arc::clone(&listed_words),
        mixture(1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
    );
    assert!((pair.after("red", &personal, false, &is_listed).log_of("fox") - (2.0f32 / 3.0).ln()).abs() < 1e-5);
    assert!((pair.after("red", &personal, false, &is_listed).log_of("vixen") - (1.0f32 / 3.0).ln()).abs() < 1e-5);
    assert!(
        (pair
            .after(SENTENCE_START, &personal, false, &is_listed)
            .log_of("red")
            - (2.0f32 / 3.0).ln())
        .abs()
            < 1e-5
    );
    assert_eq!(
        pair.after("fox", &personal, false, &is_listed).log_of("red"),
        impossible
    );

    let own_w = WordOdds::new(
        Arc::clone(&general),
        Arc::clone(&listed_words),
        mixture(0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0),
    );
    assert!((own_w.after("fox", &personal, false, &is_listed).log_of("red") - (3.0f32 / 8.0).ln()).abs() < 1e-5);
    assert_eq!(
        own_w.after("fox", &personal, false, &is_listed).log_of("didn't"),
        impossible
    );

    // 2. General words and pairs
    let gp = WordOdds::new(
        Arc::clone(&general),
        Arc::clone(&listed_words),
        mixture(0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0),
    );
    assert!((gp.after("the", &personal, false, &is_listed).log_of("fox") - 0.125f32.ln()).abs() < 1e-5);
    assert_eq!(gp.after("fox", &personal, false, &is_listed).log_of("the"), impossible);
    assert_eq!(gp.after("didn't", &personal, false, &is_listed).log_of("fox"), impossible);

    let gw = WordOdds::new(
        Arc::clone(&general),
        Arc::clone(&listed_words),
        mixture(0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0),
    );
    let mut gwa = gw.after("", &personal, false, &is_listed);
    let shares: Vec<f64> = raw_words.iter().map(|w| (gwa.log_of(w) as f64).exp()).collect();
    assert!((shares.iter().sum::<f64>() - 1.0).abs() < 1e-5);
    assert!(((shares[0] / shares[4]) - ((4.0 + 2.7) / 2.7)).abs() < 1e-4);
    assert_eq!(gwa.log_of("quagga"), impossible);

    // 3. Known word
    let kw = WordOdds::new(
        Arc::clone(&general),
        Arc::clone(&listed_words),
        mixture(0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0),
    );
    let mut kwa = kw.after("the", &personal, false, &is_listed);
    assert!((kwa.log_of("quagga") - (1.0f32 / 200.0).ln()).abs() < 1e-5);
    assert_eq!(kwa.log_of("qzxgga"), impossible);
    assert_eq!(kwa.log_of("vixen"), impossible);

    // 4. Web list counts only for typed word
    let ww = WordOdds::new(
        Arc::clone(&general),
        Arc::clone(&listed_words),
        mixture(0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0),
    );
    let mut wwa = ww.after("the", &personal, false, &is_listed);
    assert!((wwa.log_of_typed("wibnet") - 0.25f32.ln()).abs() < 1e-5);
    assert_eq!(wwa.log_of_typed("wibnat"), impossible);
    for w in ["wibnet", "zorp", "foxx", "wibnet zorp"] {
        assert_eq!(wwa.log_of(w), impossible);
    }

    // 5. Character trigram spelling
    let g_ab = Arc::new(GeneralWords::new(
        vec![GeneralWordInput {
            text: "ab".into(),
            rank: 0,
            list_id: 0,
            may_be_written: true,
        }],
        Vec::new(),
        Vec::new(),
        HashSet::new(),
    ));
    let seen = (4.1f32 / 7.0).ln();
    assert!((g_ab.spelling("ab", g_ab.place_of("ab")) - 3.0 * seen).abs() < 1e-4);
    assert!(
        (g_ab.spelling("ac", None) - (seen + (0.1f32 / 7.0).ln() + (0.1f32 / 3.0).ln())).abs()
            < 1e-4
    );
    assert_eq!(g_ab.spelling(&"z".repeat(40), None), -60.0);
    assert!((g_ab.next_letter_log("", 0) - seen).abs() < 1e-4);
    assert!((g_ab.next_letter_log("a", 1) - seen).abs() < 1e-4);
    assert!((g_ab.next_letter_log("a", 2) - (0.1f32 / 7.0).ln()).abs() < 1e-4);
    assert_eq!(g_ab.next_letter_log("ab", 0), g_ab.next_letter_log("xyzab", 0));

    // 6. Typed apostrophe divides the word
    let ap_words = ["the", "it's", "didn't", "fox", "we'll", "i'm"];
    let g_ap = Arc::new(GeneralWords::new(
        ap_words
            .iter()
            .enumerate()
            .map(|(rank, &text)| GeneralWordInput {
                text: text.into(),
                rank: rank as i32,
                list_id: rank as i32,
                may_be_written: true,
            })
            .collect(),
        Vec::new(),
        vec!["quagga".into()],
        HashSet::from(["zorp".into()]),
    ));
    let ap_odds = WordOdds::new(
        Arc::clone(&g_ap),
        Arc::new(ListedWords::new(
            raw_words.iter().map(|s| s.to_string()).collect(),
            SwipeBigramTable::parse("0 3:6\n"),
        )),
        mixture(0.0, 0.2, 0.2, 0.4, 0.1, 0.04, 0.06),
    );
    let share = |w: &str| g_ap.share(g_ap.place_of(w));
    let marked = share("it's") + share("didn't") + share("we'll") + share("i'm");
    assert!((ap_odds.endings["s"] - share("it's") / marked).abs() < 1e-6);
    assert!((ap_odds.endings["ll"] - share("we'll") / marked).abs() < 1e-6);
    assert_eq!(ap_odds.endings.len(), 5);

    let is_quagga = |w: &str| w == "quagga";
    let mut divided = ap_odds.after("the", &personal, true, &is_quagga);
    let mut whole = ap_odds.after("the", &personal, false, &is_quagga);
    for (front, ending) in [
        ("fox", "s"),
        ("red", "ll"),
        ("quagga", "s"),
        ("zorp", "s"),
        ("qzx", "s"),
        ("it", "s"),
        ("fox", "zz"),
    ] {
        let w = format!("{front}'{ending}");
        let end_p = ap_odds.endings.get(ending).copied().unwrap_or(0.0);
        let tail = end_p + 0.06 * g_ap.spelling_from(&w, front.len() + 1).exp();
        let exp_lo = (whole.log_of(&w).exp() + whole.log_of(front).exp() * tail).ln();
        assert!((divided.log_of(&w) - exp_lo).abs() < 1e-3, "{w}");
        let exp_lt = (whole.log_of_typed(&w).exp() + whole.log_of_typed(front).exp() * tail).ln();
        assert!((divided.log_of_typed(&w) - exp_lt).abs() < 1e-3, "{w} typed");
    }

    // 7. Plain spelling in user's texts splits between plain and contraction
    let c_words: Vec<String> = ["the", "its", "red", "it's"]
        .into_iter()
        .map(String::from)
        .collect();
    let lw_c = Arc::new(ListedWords::new(c_words.clone(), SwipeBigramTable::parse("2 1:8 3:4\n")));
    let g_c = Arc::new(GeneralWords::new(
        c_words
            .iter()
            .enumerate()
            .map(|(r, t)| GeneralWordInput {
                text: t.clone(),
                rank: r as i32,
                list_id: r as i32,
                may_be_written: true,
            })
            .collect(),
        Vec::new(),
        Vec::new(),
        HashSet::new(),
    ));
    let p_c = build_personal_from_texts(&["red its the", "red its the", "red its the", "the it's"]);
    let wo_c = WordOdds::new(g_c, lw_c, mixture(0.4, 0.2, 0.2, 0.2, 0.0, 0.0, 0.0));
    let all_z: f32 = (0..=3).map(|i| 1.0 / (i as f32 + 2.7)).sum();
    let places = [1.0 / (1.0 + 2.7) / all_z, 1.0 / (3.0 + 2.7) / all_z];
    let parts = |pairs: [f32; 2]| {
        let a = 0.2 * pairs[0] + 0.2 * places[0];
        let b = 0.2 * pairs[1] + 0.2 * places[1];
        a / (a + b)
    };
    let after_red = parts([1.0 / 16.0, 1.0 / 4.0]);
    let no_list = |_: &str| false;
    let est_its = wo_c.after("red", &p_c, false, &no_list).estimates("its");
    let est_it_s = wo_c.after("red", &p_c, false, &no_list).estimates("it's");
    assert!((est_its[0] - after_red).abs() < 1e-5);
    assert!((est_it_s[0] - (1.0 - after_red)).abs() < 1e-5);
    assert!((est_its[1] - (3.0 / 11.0) * after_red).abs() < 1e-5);
    assert!((est_it_s[1] - (1.0 / 11.0 + (3.0 / 11.0) * (1.0 - after_red))).abs() < 1e-5);

    // 8. Clause beginnings & contextOf
    for (text, prev) in [
        ("", ""),
        ("The red ", "red"),
        ("the red (", "red"),
        ("Stop. ", ""),
        ("Stop? ", ""),
        ("one\n", ""),
        ("list: ", ""),
        ("don\u{2019}t ", "don't"),
        ("in 2 ", "in"),
        ("the RED ", "red"),
        ("the 'red' ", "red"),
        ("the red, ", ","),
        ("the red,", ","),
        ("the red - ", ","),
        ("the red \u{2014} ", ","),
        ("the red-", "red"),
        ("a red-hot ", "hot"),
    ] {
        assert_eq!(context_of(text), prev, "after <{text}>");
    }
}

// =========================================================================
// BeginningOddsTest
// =========================================================================

#[test]
fn beginning_odds_matches_word_odds_sum_and_apostrophe_division() {
    let ranked: Vec<String> = ["the", "their", "then", "don't", "done", "he", "fox", "foxes"]
        .into_iter()
        .map(String::from)
        .collect();
    let known: Vec<String> = ["thespian", "foxglove", "o'clock", "dont"]
        .into_iter()
        .map(String::from)
        .collect();
    let mut ranked_in: Vec<GeneralWordInput> = ranked
        .iter()
        .enumerate()
        .map(|(r, t)| GeneralWordInput {
            text: t.clone(),
            rank: r as i32,
            list_id: r as i32,
            may_be_written: true,
        })
        .collect();
    ranked_in.reverse();
    let general = Arc::new(GeneralWords::new(
        ranked_in,
        known[..2].to_vec(),
        known[2..].to_vec(),
        HashSet::from(["thx".into()]),
    ));
    let listed_words = Arc::new(ListedWords::new(
        ranked.clone(),
        SwipeBigramTable::parse("0 6:4 7:6 3:9 4:8\n6 0:3\n"),
    ));
    let personal = build_personal_from_texts(&[
        "the glimmerbox is the fox. The foxglove, then",
        "we don't use gpt-6 or the fox-2, but it's its box",
    ]);
    let saved: Vec<String> = ["glimmerwick", "zorblat"]
        .into_iter()
        .map(String::from)
        .collect();
    let shares = mixture(0.1, 0.25, 0.2, 0.3, 0.07, 0.03, 0.05);
    let odds = BeginningOdds::new(Arc::clone(&general), Arc::clone(&listed_words), shares);
    let word_odds = WordOdds::new(Arc::clone(&general), Arc::clone(&listed_words), shares);
    let own = odds.own_words(Arc::clone(&personal), &personal.words, &saved);

    let mut all_words: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for w in ranked
        .iter()
        .chain(known.iter())
        .chain(saved.iter())
        .chain(personal.words.iter())
    {
        if w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'') && seen.insert(w.clone()) {
            all_words.push(w.clone());
        }
    }
    let is_known_or_saved = |w: &str| known.iter().any(|x| x == w) || saved.iter().any(|x| x == w);

    for prev in ["the", "fox", "", "zorp"] {
        let after = odds.after(prev, &own);
        let mut space = word_odds.after(prev, &personal, false, &is_known_or_saved);
        let mut each: HashMap<String, f64> = HashMap::new();
        for w in &all_words {
            let est = space.estimates(w);
            let s = shares.own_pair as f64 * est[0] as f64
                + shares.own_word as f64 * est[1] as f64
                + shares.general_pair as f64 * est[2] as f64
                + shares.general_word as f64 * est[3] as f64
                + shares.known_word as f64 * est[4] as f64;
            each.insert(w.clone(), s);
        }
        for letters in [
            "t", "th", "the", "then", "thes", "thx", "d", "dont", "do", "f", "fox", "foxe", "g",
            "gl", "glimmer", "glimmerbox", "gpt", "o", "oc", "z", "zz",
        ] {
            let mut node = after.start();
            for b in letters.bytes() {
                node = after.with_letter(&node, (b - b'a') as usize);
            }
            assert_eq!(node.letters(), letters);
            let sum_begins: f64 = each
                .iter()
                .filter(|(w, _)| w.replace('\'', "").starts_with(letters))
                .map(|(_, &v)| v)
                .sum();
            let sum_whole: f64 = each
                .iter()
                .filter(|(w, _)| w.replace('\'', "") == letters)
                .map(|(_, &v)| v)
                .sum();
            let spelled: f32 = (0..letters.len())
                .map(|i| general.next_letter_log(&letters[..i], (letters.as_bytes()[i] - b'a') as usize))
                .sum();
            let exp_begins = sum_begins + shares.spelling as f64 * (spelled as f64).exp();
            assert!((exp_begins - node.begins()).abs() < 1e-6, "{letters} after {prev}");
            assert!((sum_whole - node.whole()).abs() < 1e-6, "{letters} whole after {prev}");
        }
    }

    // Apostrophe division matches WordOdds at Space
    let ap_ranked: Vec<String> = ["the", "it's", "don't", "fox", "foxes", "we'll", "done"]
        .into_iter()
        .map(String::from)
        .collect();
    let g_ap = Arc::new(GeneralWords::new(
        ap_ranked
            .iter()
            .enumerate()
            .map(|(r, t)| GeneralWordInput {
                text: t.clone(),
                rank: r as i32,
                list_id: r as i32,
                may_be_written: true,
            })
            .collect(),
        known[..1].to_vec(),
        vec!["o'clock".into()],
        HashSet::new(),
    ));
    let lw_ap = Arc::new(ListedWords::new(ap_ranked, SwipeBigramTable::parse("0 3:4 2:6\n")));
    let b_ap = BeginningOdds::new(Arc::clone(&g_ap), Arc::clone(&lw_ap), shares);
    let w_ap = WordOdds::new(Arc::clone(&g_ap), Arc::clone(&lw_ap), shares);
    let own_ap = b_ap.own_words(Arc::clone(&personal), &personal.words, &saved);
    let is_listed_ap = |w: &str| w == "o'clock" || w == known[0] || saved.iter().any(|x| x == w);
    for prev in ["the", "fox", ""] {
        let after = b_ap.after(prev, &own_ap);
        let mut at_space = w_ap.after(prev, &personal, true, &is_listed_ap);
        for w in [
            "fox", "fox's", "fox'll", "foxe's", "zorblat's", "it's", "don't", "o'clock", "qzx's",
            "fox'q", "it's's",
        ] {
            let mut node = after.start();
            for b in w.bytes() {
                node = after.with_letter(&node, letter_index(b));
            }
            let ratio = after.alone(&node) / (at_space.log_of(w) as f64).exp();
            assert!((ratio - 1.0).abs() < 1e-3, "{w} after {prev}: ratio={ratio}");
        }
    }
}

// =========================================================================
// LiveReadingTest
// =========================================================================

fn make_live(
    words: &[(&str, i32)],
    known: &[&str],
    pairs: &str,
    previous: &str,
    personal: Arc<PersonalTypingModel>,
    odds: Mixture,
    whole: f32,
    lead: f32,
    stray_presses: f32,
) -> LiveReading {
    let board = Arc::new(KeyGeometry::qwerty_classic());
    let g_in: Vec<GeneralWordInput> = words
        .iter()
        .map(|&(t, r)| GeneralWordInput {
            text: t.into(),
            rank: r,
            list_id: r,
            may_be_written: true,
        })
        .collect();
    let max_rank = words.iter().map(|&(_, r)| r).max().unwrap_or(-1);
    let mut texts = vec![String::new(); (max_rank + 1).max(0) as usize];
    for &(t, r) in words {
        texts[r as usize] = t.into();
    }
    let general = Arc::new(GeneralWords::new(
        g_in,
        known.iter().map(|s| s.to_string()).collect(),
        Vec::new(),
        HashSet::new(),
    ));
    let lw = Arc::new(ListedWords::new(texts, SwipeBigramTable::parse(pairs)));
    let bo = BeginningOdds::new(general, lw, odds);
    let own = bo.own_words(Arc::clone(&personal), &personal.words, &[]);
    let after = bo.after(previous, &own);
    LiveReading::new(
        after,
        touches_on(&board, stray_presses),
        WhileTyping {
            whole,
            lead,
            stray_presses,
        },
    )
}

#[test]
fn live_reading_core_behaviors_and_stateful_fuzz() {
    let board = Arc::new(KeyGeometry::qwerty_classic());
    let default_mix = mixture(0.1, 0.3, 0.2, 0.3, 0.05, 0.0, 0.05);
    let empty_p = Arc::new(PersonalTypingModel::empty());

    let between = |a: char, b: char, way: f32| {
        let fa = middle_of(&board, a);
        let fb = middle_of(&board, b);
        let key = if way < 0.5 { a } else { b };
        make_press(
            key,
            Some(SwipePoint {
                x: fa.x + way * (fb.x - fa.x),
                y: fa.y + way * (fb.y - fa.y),
            }),
            false,
            false,
        )
    };
    let presses_of = |s: &str| -> Vec<TapPress> {
        s.chars()
            .map(|c| make_press(c, Some(middle_of(&board, c)), false, false))
            .collect()
    };
    let strings_of = |lr: &mut LiveReading, ps: &[TapPress]| -> Vec<String> {
        let mut shown = Vec::new();
        for i in 0..ps.len() {
            let prev = shown.last().map(String::as_str).unwrap_or("");
            let next = lr.read(&ps[..=i], prev, true).unwrap();
            shown.push(next);
        }
        shown
    };

    // Earlier letter changes when word becomes clear
    let mut word = vec![between('o', 'p', 0.55)];
    word.extend(presses_of("ver"));
    let mut lr = make_live(&[("pot", 0), ("over", 1)], &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
    assert_eq!(strings_of(&mut lr, &word), vec!["p", "ov", "ove", "over"]);

    // Lead threshold controls changing earlier letters
    let mut pat = vec![between('o', 'p', 0.5)];
    pat.extend(presses_of("at"));
    let mut lr_hi = make_live(&[("pit", 0), ("oat", 1), ("pat", 3)], &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
    let mut lr_lo = make_live(&[("pit", 0), ("oat", 1), ("pat", 3)], &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 0.3, 0.0005);
    assert_eq!(strings_of(&mut lr_hi, &pat), vec!["p", "pa", "pat"]);
    assert_eq!(strings_of(&mut lr_lo, &pat), vec!["p", "oa", "oat"]);

    // mayChange = false freezes earlier letters
    let mut lr_fix = make_live(&[("over", 0), ("pat", 1), ("put", 2)], &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
    assert_eq!(lr_fix.read(&word[..2], "p", false).unwrap(), "pv");
    assert_eq!(lr_fix.read(&[make_press('p', Some(middle_of(&board, 'p')), false, false), between('u', 'i', 0.55)], "p", false).unwrap(), "pu");
    assert_eq!(lr_fix.read(&word[..3], "pv", true).unwrap(), "ove");

    // Complete word bonus
    let mut cat = presses_of("ca");
    cat.push(between('r', 't', 0.45));
    let mut lr_w3 = make_live(&[], &["cat", "cards"], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
    let mut lr_w0 = make_live(&[], &["cat", "cards"], "", "", Arc::clone(&empty_p), default_mix, 0.0, 1.5, 0.0005);
    assert_eq!(strings_of(&mut lr_w3, &cat).last().unwrap(), "cat");
    assert_eq!(strings_of(&mut lr_w0, &cat).last().unwrap(), "car");

    // Stray presses cutoff
    let far_mix = mixture(0.0, 0.0, 0.0, 0.8, 0.00003, 0.0, 0.0);
    let mut lr_tight = make_live(&[("hat", 0)], &["hkt"], "", "", Arc::clone(&empty_p), far_mix, 3.0, 1.5, 0.0005);
    let mut lr_loose = make_live(&[("hat", 0)], &["hkt"], "", "", Arc::clone(&empty_p), far_mix, 3.0, 1.5, 0.02);
    assert_eq!(strings_of(&mut lr_tight, &presses_of("hkt")).last().unwrap(), "hkt");
    assert_eq!(strings_of(&mut lr_loose, &presses_of("hkt")).last().unwrap(), "hat");

    // Certain letters (chosen / whole / again)
    let on_a = Some(middle_of(&board, 'a'));
    let certain_cases = [
        TapPress { chosen: true, ..make_press('u', on_a, false, false) },
        TapPress { whole: true, ..make_press('u', on_a, false, false) },
        TapPress { again: true, ..make_press('u', on_a, false, false) },
    ];
    for c in certain_cases {
        let mut lr_c = make_live(&[("hat", 0)], &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
        let ps = vec![make_press('h', Some(middle_of(&board, 'h')), false, false), c, make_press('t', Some(middle_of(&board, 't')), false, false)];
        assert_eq!(strings_of(&mut lr_c, &ps), vec!["h", "hu", "hut"]);
    }

    // Apostrophe finishes word in front
    let mut ap_ps = cat.clone();
    ap_ps.push(make_press('\'', Some(middle_of(&board, 'e')), false, false));
    ap_ps.push(make_press('s', Some(middle_of(&board, 's')), false, false));
    let mut lr_ap = make_live(&[("it's", 0)], &["cat", "cards"], "", "", Arc::clone(&empty_p), default_mix, 0.0, 1.5, 0.0005);
    assert_eq!(strings_of(&mut lr_ap, &ap_ps), vec!["c", "ca", "car", "cat'", "cat's"]);

    // Previous word context counts
    let p_ctx = build_personal_from_texts(&["red dog. old fox"]);
    let ctx_words = [("the", 0), ("red", 1), ("old", 2), ("dog", 3), ("fox", 4)];
    for (prev, exp) in [("the", "f"), ("red", "d"), ("old", "f")] {
        let mut lr_ctx = make_live(&ctx_words, &[], "0 4:2\n", prev, Arc::clone(&p_ctx), default_mix, 3.0, 1.5, 0.0005);
        assert_eq!(strings_of(&mut lr_ctx, &[between('d', 'f', 0.5)]), vec![exp]);
    }

    // Whole-inserted words not confused with previous
    let mut lr_whole = make_live(&[("cats", 0), ("dogs", 1)], &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
    for w in ["cat", "dog", "cat"] {
        let mut ps: Vec<TapPress> = w.chars().map(|c| make_press(c, None, false, true)).collect();
        ps.push(make_press('s', Some(middle_of(&board, 's')), false, false));
        assert_eq!(lr_whole.read(&ps, w, true).unwrap(), format!("{w}s"));
    }

    // 300-round stateful incremental-vs-fresh fuzz test
    let fuzz_words = [("over", 0), ("oven", 1), ("pot", 2), ("poem", 3), ("opera", 4), ("liver", 5), ("lover", 6)];
    let mut local = make_live(&fuzz_words, &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
    let mut rng = SimpleRng::new(4);
    let mut deleted = 0usize;
    for _ in 0..300 {
        let mut typed: Vec<TapPress> = Vec::new();
        let mut shown: Vec<String> = Vec::new();
        for _ in 0..8 {
            if rng.next_usize(4) == 0 {
                let w = fuzz_words[rng.next_usize(fuzz_words.len())].0;
                let _ = strings_of(&mut local, &presses_of(w));
            }
            if !typed.is_empty() && rng.next_usize(3) == 0 {
                typed.pop();
                shown.pop();
                deleted += 1;
            } else {
                let w = fuzz_words[rng.next_usize(fuzz_words.len())].0;
                let meant = w.as_bytes()[typed.len() % w.len()] as char;
                let at = middle_of(&board, meant);
                typed.push(make_press(
                    meant,
                    Some(SwipePoint {
                        x: at.x + rng.next_f32() - 0.5,
                        y: at.y + rng.next_f32() - 0.5,
                    }),
                    false,
                    false,
                ));
                let before = shown.last().map(String::as_str).unwrap_or("");
                let got = local.read(&typed, before, true).unwrap();
                let mut fresh = make_live(&fuzz_words, &[], "", "", Arc::clone(&empty_p), default_mix, 3.0, 1.5, 0.0005);
                let exp = fresh.read(&typed, before, true).unwrap();
                assert_eq!(exp, got);
                shown.push(got);
            }
        }
    }
    assert!(deleted > 300, "deleted={deleted}");
}

// =========================================================================
// ListedWordsTest & LetterOrderTest
// =========================================================================

#[test]
fn listed_words_contractions_and_subjects() {
    let contractions = default_contractions();
    let by_lower: HashMap<&str, &Option<ContractionLongForm>> = contractions
        .list
        .iter()
        .map(|c| (c.lower.as_str(), &c.long_form))
        .collect();
    assert_eq!(
        by_lower["we're"].as_ref().unwrap(),
        &ContractionLongForm {
            first: "we".into(),
            second: vec!["are".into()]
        }
    );
    assert_eq!(
        by_lower["she'd"].as_ref().unwrap(),
        &ContractionLongForm {
            first: "she".into(),
            second: vec!["would".into(), "had".into()]
        }
    );
    let none_keys: HashSet<&str> = by_lower
        .iter()
        .filter(|(_, v)| v.is_none())
        .map(|(&k, _)| k)
        .collect();
    assert_eq!(none_keys, HashSet::from(["o'clock", "ma'am", "ain't"]));

    let words: Vec<String> = [
        "the", "we", "so", "are", "late", "she", "would", "had", "gone", "not", "can", "don't",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let idx_of = |w: &str| words.iter().position(|x| x == w).unwrap();
    let to_b36 = |mut n: usize| -> String {
        if n == 0 {
            return "0".into();
        }
        let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let mut s = Vec::new();
        while n > 0 {
            s.push(digits[n % 36]);
            n /= 36;
        }
        s.reverse();
        String::from_utf8(s).unwrap()
    };
    let make_listed = |pairs: &[(&str, &str, usize)]| -> ListedWords {
        let mut by_first: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for &(a, b, hb) in pairs {
            by_first.entry(idx_of(a)).or_default().push((idx_of(b), hb));
        }
        let mut text = String::new();
        for (first, nexts) in by_first {
            text.push_str(&to_b36(first));
            for (sec, hb) in nexts {
                text.push(' ');
                text.push_str(&to_b36(sec));
                text.push(':');
                text.push_str(&to_b36(hb));
            }
            text.push('\n');
        }
        ListedWords::new(words.clone(), SwipeBigramTable::parse(&text))
    };

    let lw = make_listed(&[("so", "we", 4), ("we", "are", 2), ("are", "late", 6)]);
    let we_re_rank = contractions.list.iter().find(|c| c.lower == "we're").unwrap().rank as usize;
    let part = share_at(we_re_rank - 1) / share_at(idx_of("we"));
    let hb = lw.pairs.lookup_half_bits(lw.id_of("so"), lw.id_of("we're"));
    assert!(hb > 0 && (hb - SwipeBigramTable::half_bits_of(0.25 * part)).abs() <= 1);
    assert_eq!(lw.pairs.lookup_half_bits(lw.id_of("the"), lw.id_of("we're")), -1);

    // What follows a contraction follows its second word
    let lw2 = make_listed(&[
        ("so", "we", 4),
        ("we", "are", 2),
        ("are", "late", 6),
        ("are", "not", 4),
        ("are", "so", 3),
    ]);
    assert_eq!(lw2.pairs.lookup_half_bits(lw2.id_of("we're"), lw2.id_of("late")), 6);
    assert_eq!(lw2.pairs.lookup_half_bits(lw2.id_of("we're"), lw2.id_of("not")), 4);
    assert_eq!(lw2.pairs.lookup_half_bits(lw2.id_of("we're"), lw2.id_of("so")), 3);
    let top: Vec<&str> = lw2
        .pairs
        .top_next_word_ids(lw2.id_of("we're"), 4)
        .into_iter()
        .map(|id| lw2.word_of(id))
        .collect();
    assert_eq!(top, vec!["so", "not", "late"]);

    // Clause continuation
    let lw3 = make_listed(&[
        ("so", "we", 4),
        ("are", "we", 3),
        ("she", "we", 5),
        ("not", "we", 6),
        ("we", "are", 2),
        ("are", "can", 4),
        ("can", "not", 3),
    ]);
    assert!(lw3.pairs.lookup_half_bits(lw3.id_of("so"), lw3.id_of("we're")) > 0);
    for before in ["are", "she", "we're", "don't", "can't"] {
        assert_eq!(lw3.pairs.lookup_half_bits(lw3.id_of(before), lw3.id_of("we're")), -1);
    }
    for w in ["we", "she", "are", "would", "had", "can", "we're", "don't", "let's"] {
        assert!(lw3.clause_goes_on_after(lw3.id_of(w)), "{w}");
    }
    for w in ["the", "so", "late", "not", "o'clock", "qzx"] {
        assert!(!lw3.clause_goes_on_after(lw3.id_of(w)), "{w}");
    }

    // Two possible second words ("she'd")
    let lw4 = make_listed(&[
        ("she", "would", 4),
        ("she", "had", 6),
        ("would", "not", 3),
        ("had", "not", 5),
        ("had", "gone", 2),
    ]);
    let would = 0.25 / (0.25 + 0.125);
    let hb_gone = lw4.pairs.lookup_half_bits(lw4.id_of("she'd"), lw4.id_of("gone"));
    assert!((hb_gone - SwipeBigramTable::half_bits_of((1.0 - would) * 0.5)).abs() <= 1);
    let hb_not = lw4.pairs.lookup_half_bits(lw4.id_of("she'd"), lw4.id_of("not"));
    let exp_not = would * SwipeBigramTable::share_of(3) as f64
        + (1.0 - would) * SwipeBigramTable::share_of(5) as f64;
    assert!((hb_not - SwipeBigramTable::half_bits_of(exp_not)).abs() <= 1);

    // Subjects after a word
    let lw5 = make_listed(&[("so", "we", 4), ("so", "late", 6), ("we", "are", 2), ("are", "she", 6)]);
    let we_i = SUBJECTS.iter().position(|&s| s == "we").unwrap();
    let she_i = SUBJECTS.iter().position(|&s| s == "she").unwrap();
    let they_i = SUBJECTS.iter().position(|&s| s == "they").unwrap();
    assert!((lw5.subjects[we_i] / lw5.subjects[she_i] - share_at(1) / share_at(5)).abs() < 1e-9);
    assert_eq!(lw5.subjects[they_i], 0.0);
    let so = lw5.subjects_after(lw5.id_of("so"));
    assert!((so.shares[we_i] - 0.25).abs() < 1e-6);
    assert!((so.shares[she_i] - lw5.subjects[she_i]).abs() < 1e-9);
    assert!((so.words - 8.0).abs() < 1e-3);
    assert_eq!(
        lw5.subjects_after(lw5.id_of("are")).shares,
        lw5.subjects_after(lw5.id_of("we're")).shares
    );
}

#[test]
fn letter_order_fuzz_matches_standard_sort() {
    let check = |words: &[String]| {
        let mut expected: Vec<usize> = (0..words.len())
            .filter(|&i| words[i].bytes().all(|b| b.is_ascii_lowercase() || b == b'\''))
            .collect();
        expected.sort_by(|&a, &b| {
            words[a]
                .replace('\'', "")
                .cmp(&words[b].replace('\'', ""))
                .then_with(|| a.cmp(&b))
        });
        assert_eq!(expected, letter_order_of(words));
    };
    check(&[]);
    let sample: Vec<String> = ["its", "gpt-6", "it's", "", "itself", "'", "its"]
        .into_iter()
        .map(String::from)
        .collect();
    check(&sample);
    let mut rng = SimpleRng::new(5);
    for round in 0..300 {
        let letters: &[u8] = if round % 2 == 0 {
            b"ab"
        } else {
            b"abcdefghijklmnopqrstuvwxyz"
        };
        let n = rng.next_usize(80);
        let words: Vec<String> = (0..n)
            .map(|_| {
                let len = rng.next_usize(20);
                let mut w: String = (0..len)
                    .map(|_| letters[rng.next_usize(letters.len())] as char)
                    .collect();
                match rng.next_usize(6) {
                    0 => w.push_str("'s"),
                    1 => w.push_str("-2"),
                    _ => {}
                }
                w
            })
            .collect();
        check(&words);
    }

    // Verify real en-30k word list parsing helper too
    let parsed = parse_word_list("The\n  foo \n\nworld\n");
    assert_eq!(parsed, vec!["the", "foo", "world"]);
}

#[test]
fn meant_word_rule_version_matches_git_hash_object() {
    assert_eq!(MeantWordRule::version_of("hello\n"), "ce013625030b");
}
