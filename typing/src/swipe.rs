use crate::geometry::{
    collapse_letters, normalize_shape, path_length, resample_polyline, KeyGeometry, SwipeCandidate,
    SwipePoint, SAMPLE_COUNT,
};
use crate::lexicon::{
    default_contractions, for_each_indexed_word, name_letters_key, parse_common_names,
    parse_word_list, user_list_key, with_first_capital, LexiconFilter, LexiconWordTier,
    ListedWords, SwipeBigramTable, UserOverlay, EXTENDED_HUNSPELL_RANK,
};
use crate::personal_model::PersonalTypingModel;
use mcphee_core::hunspell::MAX_INDEX_LEN;
use mcphee_core::style::PersonalFormIndex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

const STRIDE: usize = SAMPLE_COUNT * 2;
const BUCKET_COUNT: usize = 26 * 26;
const MIN_SWIPE_PATH_LEN: f32 = 0.45;
const ENDPOINT_RADIUS: f32 = 1.85;
const ENDPOINT_TOP_K: usize = 6;
const STAGE1_TOP_N: usize = 96;
const CUSTOM_WORD_RANK: i32 = 350;
const CONTACT_NAME_RANK: i32 = 1_500;
const ORDINARY_WORD_MARGIN: f32 = 1.6;
const TURN_COS_THRESHOLD: f32 = 0.72;
const INF_DIST: f32 = 1e9;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoringConfig {
    pub stage1_end_dist_weight: f32,
    pub stage2_end_dist_weight: f32,
    pub stage1_uni_weight: f32,
    pub stage2_uni_weight: f32,
    pub uni_rank_offset: f32,
    pub rare_tail_rank: i32,
    pub rare_tail_weight: f32,
    pub proper_noun_penalty: f32,
    pub bigram_scale: f32,
    pub personal_uni_weight: f32,
    pub personal_bi_weight: f32,
    pub context_bonus: f32,
}

impl Default for ScoringConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl ScoringConfig {
    pub const DEFAULT: Self = Self {
        stage1_end_dist_weight: 0.55,
        stage2_end_dist_weight: 0.55,
        stage1_uni_weight: 0.06,
        stage2_uni_weight: 0.075,
        uni_rank_offset: 2.0,
        rare_tail_rank: 18_000,
        rare_tail_weight: 0.14,
        proper_noun_penalty: 0.28,
        bigram_scale: 0.105,
        personal_uni_weight: 0.03,
        personal_bi_weight: 0.18,
        context_bonus: 0.15,
    };

    pub const V34_BASELINE: Self = Self {
        stage1_end_dist_weight: 0.55,
        stage2_end_dist_weight: 0.55,
        stage1_uni_weight: 0.06,
        stage2_uni_weight: 0.075,
        uni_rank_offset: 2.0,
        rare_tail_rank: i32::MAX,
        rare_tail_weight: 0.0,
        proper_noun_penalty: 0.0,
        bigram_scale: 0.085,
        personal_uni_weight: 0.0,
        personal_bi_weight: 0.0,
        context_bonus: 0.0,
    };
}

struct BaseTemplates {
    generation: u64,
    positions: Arc<KeyGeometry>,
    template_lens: Vec<f32>,
    templates_xy: Vec<f32>,
}

#[derive(Clone)]
struct CustomEntry {
    display: String,
    collapsed: String,
    rank: i32,
    word_id: i32,
    template_len: f32,
    template_xy: [f32; STRIDE],
    is_person_name: bool,
}

struct CustomOverlay {
    positions: Arc<KeyGeometry>,
    geometry_tag: u64,
    user_words: UserOverlay,
    entries: Vec<CustomEntry>,
    bucket_entries: Vec<Vec<usize>>,
}

struct MutableState {
    active_geometry: Arc<KeyGeometry>,
    active_geometry_tag: u64,
    built_base: Option<Arc<BaseTemplates>>,
    built_overlay: Option<Arc<CustomOverlay>>,
    base_generation: u64,
    user_words: UserOverlay,
    scoring_config: ScoringConfig,
    personal_model: Arc<PersonalTypingModel>,
    personal_form_index: Arc<PersonalFormIndex>,
}

struct DecoderSnapshot {
    geometry: Arc<KeyGeometry>,
    base: Arc<BaseTemplates>,
    custom: Arc<CustomOverlay>,
    scoring_config: ScoringConfig,
    personal_model: Arc<PersonalTypingModel>,
    personal_form_index: Arc<PersonalFormIndex>,
}

struct Stage1Hit {
    base_idx: isize,
    custom_idx: isize,
    s1_score: f32,
    loc: f32,
    end_dist: f32,
    lpen: f32,
}

struct ScoredSwipeCandidate {
    candidate: SwipeCandidate,
    defer_to_ordinary_word: bool,
}

pub struct SwipeDecoder {
    display_words: Vec<String>,
    collapsed_words: Vec<String>,
    ranks: Vec<i32>,
    word_ids: Vec<i32>,
    is_proper_noun: Vec<bool>,
    is_person_name: Vec<bool>,
    buckets: Vec<Vec<usize>>,
    listed_words: Arc<ListedWords>,
    standard_lower_words: HashSet<String>,
    state: Mutex<MutableState>,
}

impl SwipeDecoder {
    pub fn from_assets(
        en30k_text: &str,
        bigrams_text: &str,
        lexicon_filter: &LexiconFilter,
        common_names_text: &str,
    ) -> Self {
        let raw_words = parse_word_list(en30k_text);
        let bigrams = SwipeBigramTable::parse(bigrams_text);
        let common_names = if common_names_text.is_empty() {
            Vec::new()
        } else {
            parse_common_names(common_names_text)
        };
        let listed = Arc::new(ListedWords::new(raw_words, bigrams));
        Self::from_parsed(listed, lexicon_filter, &common_names)
    }

    pub fn from_parsed(
        listed_words: Arc<ListedWords>,
        lexicon_filter: &LexiconFilter,
        common_names: &[String],
    ) -> Self {
        let cap = 28_000usize;
        let mut display_words = Vec::with_capacity(cap);
        let mut collapsed_words = Vec::with_capacity(cap);
        let mut ranks = Vec::with_capacity(cap);
        let mut word_ids = Vec::with_capacity(cap);
        let mut is_proper_noun = Vec::with_capacity(cap);
        let mut is_person_name = Vec::with_capacity(cap);
        let mut buckets: Vec<Vec<usize>> = (0..BUCKET_COUNT).map(|_| Vec::new()).collect();
        let mut added_lower: HashSet<String> = HashSet::with_capacity(cap);

        let mut add_entry = |display: String,
                             letters: &str,
                             rank: i32,
                             word_id: i32,
                             proper_noun: bool,
                             person_name: bool| {
            let collapsed = collapse_letters(letters);
            if collapsed.len() < 2 {
                return;
            }
            let cb = collapsed.as_bytes();
            let entry_idx = display_words.len();
            display_words.push(display);
            collapsed_words.push(collapsed.clone());
            ranks.push(rank);
            word_ids.push(word_id);
            is_proper_noun.push(proper_noun);
            is_person_name.push(person_name);
            let bucket_key = (cb[0] - b'a') as usize * 26 + (cb[cb.len() - 1] - b'a') as usize;
            buckets[bucket_key].push(entry_idx);
        };

        for spec in &default_contractions().list {
            added_lower.insert(spec.lower.clone());
            add_entry(
                spec.display.clone(),
                &spec.letters,
                spec.rank,
                listed_words.id_of(&spec.lower),
                false,
                false,
            );
        }

        for_each_indexed_word(
            lexicon_filter,
            &listed_words,
            common_names,
            MAX_INDEX_LEN,
            false,
            |word| {
                if word.tier != LexiconWordTier::NoSuggest && added_lower.insert(word.lower.clone())
                {
                    add_entry(
                        word.display,
                        &word.lower,
                        word.rank,
                        word.word_id,
                        word.tier == LexiconWordTier::ProperNoun,
                        word.person,
                    );
                }
            },
        );

        let mut standard_lower_words = HashSet::with_capacity(display_words.len());
        for (i, w) in display_words.iter().enumerate() {
            if !is_person_name[i] {
                standard_lower_words.insert(w.to_ascii_lowercase());
            }
        }

        Self {
            display_words,
            collapsed_words,
            ranks,
            word_ids,
            is_proper_noun,
            is_person_name,
            buckets,
            listed_words,
            standard_lower_words,
            state: Mutex::new(MutableState {
                active_geometry: Arc::new(KeyGeometry::qwerty_classic()),
                active_geometry_tag: 0,
                built_base: None,
                built_overlay: None,
                base_generation: 0,
                user_words: UserOverlay::default(),
                scoring_config: ScoringConfig::DEFAULT,
                personal_model: Arc::new(PersonalTypingModel::empty()),
                personal_form_index: Arc::new(PersonalFormIndex::default()),
            }),
        }
    }

    pub fn word_count(&self) -> usize {
        self.display_words.len()
    }

    pub fn bigram_count(&self) -> usize {
        self.listed_words.pairs.size
    }

    pub fn custom_word_count(&self) -> usize {
        let mut st = self.state.lock().unwrap();
        let geom = Arc::clone(&st.active_geometry);
        Self::drop_sets_built_elsewhere(&mut st, &geom);
        let overlay = self.overlay_for(&mut st, &geom);
        overlay
            .entries
            .iter()
            .filter(|e| e.rank == CUSTOM_WORD_RANK)
            .count()
    }

    pub fn update_personal_form_index(&self, index: Arc<PersonalFormIndex>) {
        self.state.lock().unwrap().personal_form_index = index;
    }

    pub fn update_scoring_config(&self, config: ScoringConfig) {
        self.state.lock().unwrap().scoring_config = config;
    }

    pub fn update_personal_model(&self, model: Arc<PersonalTypingModel>) {
        let mut st = self.state.lock().unwrap();
        if model.learned_words != st.personal_model.learned_words {
            st.built_overlay = None;
        }
        st.personal_model = model;
    }

    pub fn update_layout_geometry(&self, new_geometry: Arc<KeyGeometry>) {
        self.state.lock().unwrap().active_geometry = new_geometry;
    }

    pub fn update_layout_geometry_tagged(&self, new_geometry: Arc<KeyGeometry>, tag: u64) {
        let mut st = self.state.lock().unwrap();
        st.active_geometry = new_geometry;
        st.active_geometry_tag = tag;
    }

    pub fn release_templates(&self) {
        let mut st = self.state.lock().unwrap();
        st.built_base = None;
        st.built_overlay = None;
    }

    /// Diagnostic for tests: returns 0 if no base templates are built, else the build generation (> 0).
    pub fn built_base_generation(&self) -> u64 {
        self.state
            .lock()
            .unwrap()
            .built_base
            .as_ref()
            .map_or(0, |b| b.generation)
    }

    pub fn has_built_overlay(&self) -> bool {
        self.state.lock().unwrap().built_overlay.is_some()
    }

    /// Diagnostic for tests: `(built_base_generation_or_0, built_overlay_geometry_tag_or_0)`.
    pub fn template_diagnostics(&self) -> (u64, u64) {
        let st = self.state.lock().unwrap();
        let base_gen = st.built_base.as_ref().map_or(0, |b| b.generation);
        let overlay_tag = st.built_overlay.as_ref().map_or(0, |o| o.geometry_tag);
        (base_gen, overlay_tag)
    }

    pub fn update_user_lists(
        &self,
        custom_words: &[String],
        contact_names: &[String],
        ignored_words: &[String],
    ) {
        let lists = UserOverlay::new(custom_words, ignored_words, contact_names);
        let mut st = self.state.lock().unwrap();
        st.user_words = lists;
        st.built_overlay = None;
    }

    fn drop_sets_built_elsewhere(st: &mut MutableState, geom: &KeyGeometry) {
        if let Some(ref b) = st.built_base {
            if !b.positions.same_positions(geom) {
                st.built_base = None;
            }
        }
        if let Some(ref o) = st.built_overlay {
            if !o.positions.same_positions(geom) {
                st.built_overlay = None;
            }
        }
    }

    fn base_for(&self, st: &mut MutableState, geom: &Arc<KeyGeometry>) -> Arc<BaseTemplates> {
        if let Some(ref b) = st.built_base {
            return Arc::clone(b);
        }
        st.base_generation += 1;
        let built = Arc::new(self.build_base_templates(Arc::clone(geom), st.base_generation));
        st.built_base = Some(Arc::clone(&built));
        built
    }

    fn overlay_for(&self, st: &mut MutableState, geom: &Arc<KeyGeometry>) -> Arc<CustomOverlay> {
        if let Some(ref o) = st.built_overlay {
            return Arc::clone(o);
        }
        let mut learned: Vec<String> = st
            .personal_model
            .learned_words
            .iter()
            .filter(|w| !st.user_words.ignored_lower.contains(*w))
            .cloned()
            .collect();
        learned.sort_unstable();
        let built = Arc::new(self.build_custom_overlay(
            &st.user_words,
            &learned,
            Arc::clone(geom),
            st.active_geometry_tag,
        ));
        st.built_overlay = Some(Arc::clone(&built));
        built
    }

    fn snapshot_for_decode(&self) -> DecoderSnapshot {
        let mut st = self.state.lock().unwrap();
        let geom = Arc::clone(&st.active_geometry);
        Self::drop_sets_built_elsewhere(&mut st, &geom);
        let base = self.base_for(&mut st, &geom);
        let custom = self.overlay_for(&mut st, &geom);
        DecoderSnapshot {
            geometry: geom,
            base,
            custom,
            scoring_config: st.scoring_config,
            personal_model: Arc::clone(&st.personal_model),
            personal_form_index: Arc::clone(&st.personal_form_index),
        }
    }

    fn build_base_templates(&self, geom: Arc<KeyGeometry>, generation: u64) -> BaseTemplates {
        let total = self.collapsed_words.len();
        let mut lens = vec![0.0f32; total];
        let mut templates = vec![0.0f32; total * STRIDE];
        let mut xs = vec![0.0f32; 24];
        let mut ys = vec![0.0f32; 24];
        for i in 0..total {
            let cb = self.collapsed_words[i].as_bytes();
            let m = cb.len();
            if m > xs.len() {
                xs.resize(m, 0.0);
                ys.resize(m, 0.0);
            }
            for j in 0..m {
                let idx = (cb[j] - b'a') as usize;
                xs[j] = geom.key_x(idx);
                ys[j] = geom.key_y(idx);
            }
            lens[i] = path_length(&xs, &ys, m);
            resample_polyline(&xs, &ys, m, &mut templates, i * STRIDE, SAMPLE_COUNT);
        }
        BaseTemplates {
            generation,
            positions: geom,
            template_lens: lens,
            templates_xy: templates,
        }
    }

    fn build_custom_overlay(
        &self,
        words: &UserOverlay,
        learned: &[String],
        geom: Arc<KeyGeometry>,
        geometry_tag: u64,
    ) -> CustomOverlay {
        let mut entries: Vec<CustomEntry> = Vec::with_capacity(
            words.custom_order.len() + words.contact_order.len() + learned.len(),
        );
        let mut bucket_entries: Vec<Vec<usize>> = (0..BUCKET_COUNT).map(|_| Vec::new()).collect();
        let mut seen: HashSet<String> = HashSet::new();

        let mut append_entries = |source: &[&str], rank: i32, is_person_name: bool| {
            for &raw in source {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_numeric())
                {
                    continue;
                }
                let low = trimmed.to_ascii_lowercase();
                if is_person_name && self.standard_lower_words.contains(&low) {
                    continue;
                }
                let collapsed = collapse_letters(trimmed);
                if collapsed.len() < 2 {
                    continue;
                }
                if !seen.insert(low.clone()) {
                    continue;
                }
                let cb = collapsed.as_bytes();
                let mut xs = vec![0.0f32; cb.len()];
                let mut ys = vec![0.0f32; cb.len()];
                for i in 0..cb.len() {
                    let idx = (cb[i] - b'a') as usize;
                    xs[i] = geom.key_x(idx);
                    ys[i] = geom.key_y(idx);
                }
                let t_len = path_length(&xs, &ys, cb.len());
                let mut t_xy = [0.0f32; STRIDE];
                resample_polyline(&xs, &ys, cb.len(), &mut t_xy, 0, SAMPLE_COUNT);

                let bucket_key = (cb[0] - b'a') as usize * 26 + (cb[cb.len() - 1] - b'a') as usize;
                let letters_only = name_letters_key(trimmed);
                let wid = {
                    let id = self.listed_words.id_of(&low);
                    if id >= 0 {
                        id
                    } else {
                        self.listed_words.id_of(&letters_only)
                    }
                };
                let entry_idx = entries.len();
                entries.push(CustomEntry {
                    display: trimmed.to_string(),
                    collapsed,
                    rank,
                    word_id: wid,
                    template_len: t_len,
                    template_xy: t_xy,
                    is_person_name,
                });
                bucket_entries[bucket_key].push(entry_idx);
            }
        };

        let custom_refs: Vec<&str> = words.custom_order.iter().map(|(_, d)| d.as_str()).collect();
        let contact_refs: Vec<&str> = words
            .contact_order
            .iter()
            .map(|(_, d)| d.as_str())
            .collect();
        let learned_refs: Vec<&str> = learned.iter().map(String::as_str).collect();
        append_entries(&custom_refs, CUSTOM_WORD_RANK, false);
        append_entries(&contact_refs, CONTACT_NAME_RANK, true);
        append_entries(&learned_refs, EXTENDED_HUNSPELL_RANK, false);

        CustomOverlay {
            positions: geom,
            geometry_tag,
            user_words: words.clone(),
            entries,
            bucket_entries,
        }
    }

    pub fn decode(
        &self,
        points: &[SwipePoint],
        previous_word: Option<&str>,
        max_results: usize,
        recent_context_words: &HashSet<String>,
    ) -> Vec<SwipeCandidate> {
        if points.len() < 2 || max_results == 0 {
            return Vec::new();
        }

        let mut raw_xs = Vec::with_capacity(points.len());
        let mut raw_ys = Vec::with_capacity(points.len());
        for pt in points {
            if raw_xs.is_empty() {
                raw_xs.push(pt.x);
                raw_ys.push(pt.y);
            } else {
                let last = raw_xs.len() - 1;
                let d = (pt.x - raw_xs[last]).hypot(pt.y - raw_ys[last]);
                if d >= 0.04 {
                    raw_xs.push(pt.x);
                    raw_ys.push(pt.y);
                }
            }
        }
        let last_pt = points[points.len() - 1];
        if !raw_xs.is_empty() {
            let last = raw_xs.len() - 1;
            if (last_pt.x - raw_xs[last]).hypot(last_pt.y - raw_ys[last]) > 1e-4 {
                if raw_xs.len() < points.len() {
                    raw_xs.push(last_pt.x);
                    raw_ys.push(last_pt.y);
                } else {
                    raw_xs[last] = last_pt.x;
                    raw_ys[last] = last_pt.y;
                }
            }
        }
        let raw_count = raw_xs.len();
        if raw_count < 2 {
            return Vec::new();
        }

        let user_len = path_length(&raw_xs, &raw_ys, raw_count);
        if user_len < MIN_SWIPE_PATH_LEN {
            return Vec::new();
        }

        let mut u_xy = [0.0f32; STRIDE];
        resample_polyline(&raw_xs, &raw_ys, raw_count, &mut u_xy, 0, SAMPLE_COUNT);
        let mut u_shape = [0.0f32; STRIDE];
        normalize_shape(&u_xy, 0, &mut u_shape, SAMPLE_COUNT);
        let user_turns_xy = detect_turns(&u_xy);

        let sx = u_xy[0];
        let sy = u_xy[1];
        let ex = u_xy[(SAMPLE_COUNT - 1) * 2];
        let ey = u_xy[(SAMPLE_COUNT - 1) * 2 + 1];

        let snapshot = self.snapshot_for_decode();
        let cfg = snapshot.scoring_config;
        let personal = &snapshot.personal_model;
        let geom = &snapshot.geometry;
        let template_lens = &snapshot.base.template_lens;
        let templates_xy = &snapshot.base.templates_xy;
        let overlay = &snapshot.custom;

        let start_keys = geom.nearest_key_indices(sx, sy, ENDPOINT_RADIUS, ENDPOINT_TOP_K);
        let end_keys = geom.nearest_key_indices(ex, ey, ENDPOINT_RADIUS, ENDPOINT_TOP_K);

        let mut stage1_pool: Vec<Stage1Hit> = Vec::with_capacity(96);
        let max_template_len = user_len * 2.4 + 1.2;
        let min_template_len = user_len * 0.42;

        for &sk in &start_keys {
            let sd = (geom.key_x(sk) - sx).hypot(geom.key_y(sk) - sy);
            let row_base = sk * 26;
            for &ek in &end_keys {
                let ed = (geom.key_x(ek) - ex).hypot(geom.key_y(ek) - ey);
                let end_dist = sd + ed;
                let bucket_key = row_base + ek;

                for &entry_idx in &self.buckets[bucket_key] {
                    let t_len = template_lens[entry_idx];
                    if t_len < min_template_len || t_len > max_template_len {
                        continue;
                    }
                    let loc = mean_location_distance(&u_xy, templates_xy, entry_idx * STRIDE);
                    let lpen = (user_len - t_len).abs() / user_len.max(t_len).max(1.0);
                    let rank = self.ranks[entry_idx];
                    let uni = ((rank as f64) + (cfg.uni_rank_offset as f64)).ln() as f32;
                    let tail_pen = if rank > cfg.rare_tail_rank && cfg.rare_tail_weight > 0.0 {
                        cfg.rare_tail_weight
                            * 0.5
                            * (rank as f64 / cfg.rare_tail_rank as f64).ln() as f32
                    } else {
                        0.0
                    };
                    let pn_pen = if self.is_proper_noun[entry_idx] {
                        cfg.proper_noun_penalty * 0.7
                    } else {
                        0.0
                    };
                    let s1 = loc
                        + cfg.stage1_end_dist_weight * end_dist
                        + 0.65 * lpen
                        + cfg.stage1_uni_weight * uni
                        + tail_pen
                        + pn_pen;
                    stage1_pool.push(Stage1Hit {
                        base_idx: entry_idx as isize,
                        custom_idx: -1,
                        s1_score: s1,
                        loc,
                        end_dist,
                        lpen,
                    });
                }

                for &c_idx in &overlay.bucket_entries[bucket_key] {
                    let entry = &overlay.entries[c_idx];
                    let t_len = entry.template_len;
                    if t_len < min_template_len || t_len > max_template_len {
                        continue;
                    }
                    let loc = mean_location_distance(&u_xy, &entry.template_xy, 0);
                    let lpen = (user_len - t_len).abs() / user_len.max(t_len).max(1.0);
                    let uni = ((entry.rank as f64) + (cfg.uni_rank_offset as f64)).ln() as f32;
                    let s1 = loc
                        + cfg.stage1_end_dist_weight * end_dist
                        + 0.65 * lpen
                        + cfg.stage1_uni_weight * uni;
                    stage1_pool.push(Stage1Hit {
                        base_idx: -1,
                        custom_idx: c_idx as isize,
                        s1_score: s1,
                        loc,
                        end_dist,
                        lpen,
                    });
                }
            }
        }

        if stage1_pool.is_empty() {
            return Vec::new();
        }
        stage1_pool.sort_by(|a, b| {
            a.s1_score
                .total_cmp(&b.s1_score)
                .then_with(|| {
                    let ia = if a.custom_idx < 0 {
                        a.base_idx
                    } else {
                        isize::MAX
                    };
                    let ib = if b.custom_idx < 0 {
                        b.base_idx
                    } else {
                        isize::MAX
                    };
                    ia.cmp(&ib)
                })
                .then_with(|| {
                    let da = if a.custom_idx >= 0 {
                        overlay.entries[a.custom_idx as usize].display.as_str()
                    } else {
                        ""
                    };
                    let db = if b.custom_idx >= 0 {
                        overlay.entries[b.custom_idx as usize].display.as_str()
                    } else {
                        ""
                    };
                    da.cmp(db)
                })
        });

        let prev_low = previous_word.map(|w| w.replace('\u{2019}', "'").to_ascii_lowercase());
        let prev_id = prev_low
            .as_deref()
            .map(|p| self.listed_words.id_of(p))
            .unwrap_or(-1);
        let limit = stage1_pool.len().min(STAGE1_TOP_N);
        let mut t_shape = [0.0f32; STRIDE];
        let mut prev_dp = [INF_DIST; SAMPLE_COUNT];
        let mut cur_dp = [INF_DIST; SAMPLE_COUNT];
        let mut scored: Vec<ScoredSwipeCandidate> = Vec::with_capacity(limit);

        for hit in &stage1_pool[..limit] {
            let (offered, collapsed, rank, wid, proper_noun, person_name, tmpl_slice, tmpl_offset) =
                if hit.custom_idx >= 0 {
                    let c = &overlay.entries[hit.custom_idx as usize];
                    (
                        c.display.as_str(),
                        c.collapsed.as_str(),
                        c.rank,
                        c.word_id,
                        c.is_person_name,
                        c.is_person_name,
                        &c.template_xy[..],
                        0usize,
                    )
                } else {
                    let idx = hit.base_idx as usize;
                    (
                        self.display_words[idx].as_str(),
                        self.collapsed_words[idx].as_str(),
                        self.ranks[idx],
                        self.word_ids[idx],
                        self.is_proper_noun[idx],
                        self.is_person_name[idx],
                        &templates_xy[..],
                        idx * STRIDE,
                    )
                };

            let key = user_list_key(offered);
            let letters = if person_name {
                name_letters_key(offered)
            } else {
                key.clone()
            };
            let display = overlay
                .user_words
                .form_of(
                    &key,
                    &letters,
                    personal,
                    |w| self.standard_lower_words.contains(w),
                    None,
                )
                .unwrap_or(offered)
                .to_string();

            normalize_shape(tmpl_slice, tmpl_offset, &mut t_shape, SAMPLE_COUNT);
            let shape = mean_shape_distance(&u_shape, &t_shape);

            let cb = collapsed.as_bytes();
            let m = cb.len();
            prev_dp.fill(INF_DIST);
            let k0 = (cb[0] - b'a') as usize;
            let kx0 = geom.key_x(k0);
            let ky0 = geom.key_y(k0);
            for t in 0..3 {
                let d = (kx0 - u_xy[t * 2]).hypot(ky0 - u_xy[t * 2 + 1]);
                prev_dp[t] = d + 0.35 * d * d;
            }
            for &ch in &cb[1..] {
                let kj = (ch - b'a') as usize;
                let kx = geom.key_x(kj);
                let ky = geom.key_y(kj);
                let mut best = INF_DIST;
                for t in 0..SAMPLE_COUNT {
                    if prev_dp[t] < best {
                        best = prev_dp[t];
                    }
                    if best < INF_DIST {
                        let d = (kx - u_xy[t * 2]).hypot(ky - u_xy[t * 2 + 1]);
                        cur_dp[t] = best + d + 0.35 * d * d;
                    } else {
                        cur_dp[t] = INF_DIST;
                    }
                }
                std::mem::swap(&mut prev_dp, &mut cur_dp);
            }
            let mut end_align_best = INF_DIST;
            for t in (SAMPLE_COUNT - 3)..SAMPLE_COUNT {
                if prev_dp[t] < end_align_best {
                    end_align_best = prev_dp[t];
                }
            }
            let align = end_align_best / m as f32;

            let turn_pen = compute_turn_penalty(&user_turns_xy, cb, geom);
            let uni = ((rank as f64) + (cfg.uni_rank_offset as f64)).ln() as f32;
            let rare_tail_pen = if rank > cfg.rare_tail_rank && cfg.rare_tail_weight > 0.0 {
                cfg.rare_tail_weight * (rank as f64 / cfg.rare_tail_rank as f64).ln() as f32
            } else {
                0.0
            };
            let bg_bonus = if prev_id >= 0 && wid >= 0 {
                let q = self.listed_words.pairs.lookup_half_bits(prev_id, wid);
                if q > 0 {
                    ((12.0 - q as f32 * 0.5) * cfg.bigram_scale).max(0.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let disp_low = display.to_ascii_lowercase();
            let non_stop = rank >= 250;
            let personal_bonus = (if non_stop {
                cfg.personal_uni_weight * personal.unigram_boost_bits(&disp_low)
            } else {
                0.0
            }) + cfg.personal_bi_weight
                * personal.bigram_boost_bits(prev_low.as_deref(), &disp_low)
                + (if non_stop
                    && !recent_context_words.is_empty()
                    && recent_context_words.contains(&disp_low)
                {
                    cfg.context_bonus
                } else {
                    0.0
                });
            let pn_pen = if proper_noun {
                cfg.proper_noun_penalty
            } else {
                0.0
            };

            let final_score = 1.0 * hit.loc
                + 1.5 * shape
                + 0.85 * align
                + 0.45 * turn_pen
                + cfg.stage2_end_dist_weight * hit.end_dist
                + 0.85 * hit.lpen
                + cfg.stage2_uni_weight * uni
                + rare_tail_pen
                + pn_pen
                - bg_bonus
                - personal_bonus;

            let defer_to_ordinary_word = person_name || rank == EXTENDED_HUNSPELL_RANK;
            scored.push(ScoredSwipeCandidate {
                candidate: SwipeCandidate {
                    word: display,
                    score: final_score,
                },
                defer_to_ordinary_word,
            });
        }

        scored.sort_by(|a, b| {
            a.candidate
                .score
                .total_cmp(&b.candidate.score)
                .then_with(|| a.candidate.word.cmp(&b.candidate.word))
        });
        if scored.first().map_or(false, |s| s.defer_to_ordinary_word) {
            if let Some(regular) = scored.iter().position(|s| !s.defer_to_ordinary_word) {
                if scored[regular].candidate.score <= scored[0].candidate.score + ORDINARY_WORD_MARGIN
                {
                    let promoted = scored.remove(regular);
                    scored.insert(0, promoted);
                }
            }
        }

        let mut deduped: Vec<SwipeCandidate> = Vec::with_capacity(max_results.min(scored.len()));
        let mut seen_lower: HashSet<String> = HashSet::with_capacity(max_results * 2);
        for item in scored {
            if seen_lower.insert(item.candidate.word.to_ascii_lowercase()) {
                deduped.push(item.candidate);
                if deduped.len() >= max_results {
                    break;
                }
            }
        }

        let form_idx = &snapshot.personal_form_index;
        if !form_idx.is_empty() && !deduped.is_empty() {
            let mut punct_adds: Vec<SwipeCandidate> = Vec::with_capacity(2);
            for cand in deduped.iter().take(2) {
                let skel: String = cand
                    .word
                    .to_ascii_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_lowercase())
                    .collect();
                for p_form in form_idx.punctuated_forms_for_skeleton(&skel) {
                    let p_low = p_form.to_ascii_lowercase();
                    if seen_lower.insert(p_low) {
                        punct_adds.push(SwipeCandidate {
                            word: p_form.clone(),
                            score: cand.score + 0.35,
                        });
                    }
                }
            }
            for add in punct_adds {
                if deduped.len() < max_results {
                    deduped.push(add);
                } else if max_results >= 2 {
                    deduped[max_results - 1] = add;
                }
            }
        }
        deduped
    }
}

fn mean_location_distance(u_xy: &[f32; STRIDE], t_xy: &[f32], t_offset: usize) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..SAMPLE_COUNT {
        let dx = u_xy[i * 2] - t_xy[t_offset + i * 2];
        let dy = u_xy[i * 2 + 1] - t_xy[t_offset + i * 2 + 1];
        sum += dx.hypot(dy);
    }
    sum / SAMPLE_COUNT as f32
}

fn mean_shape_distance(u_shape: &[f32; STRIDE], t_shape: &[f32; STRIDE]) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..SAMPLE_COUNT {
        let dx = u_shape[i * 2] - t_shape[i * 2];
        let dy = u_shape[i * 2 + 1] - t_shape[i * 2 + 1];
        sum += dx.hypot(dy);
    }
    sum / SAMPLE_COUNT as f32
}

fn detect_turns(u_xy: &[f32; STRIDE]) -> Vec<f32> {
    let mut peak_indices = [0usize; SAMPLE_COUNT];
    let mut peak_strengths = [0.0f32; SAMPLE_COUNT];
    let mut peak_count = 0usize;
    for i in 2..(SAMPLE_COUNT - 2) {
        let vx1 = u_xy[i * 2] - u_xy[(i - 2) * 2];
        let vy1 = u_xy[i * 2 + 1] - u_xy[(i - 2) * 2 + 1];
        let vx2 = u_xy[(i + 2) * 2] - u_xy[i * 2];
        let vy2 = u_xy[(i + 2) * 2 + 1] - u_xy[i * 2 + 1];
        let l1 = vx1.hypot(vy1);
        let l2 = vx2.hypot(vy2);
        if l1 < 1e-4 || l2 < 1e-4 {
            continue;
        }
        let cos_a = (vx1 * vx2 + vy1 * vy2) / (l1 * l2);
        if cos_a < TURN_COS_THRESHOLD {
            let strength = 1.0 - cos_a;
            if peak_count == 0 || i - peak_indices[peak_count - 1] > 2 {
                peak_indices[peak_count] = i;
                peak_strengths[peak_count] = strength;
                peak_count += 1;
            } else if strength > peak_strengths[peak_count - 1] {
                peak_indices[peak_count - 1] = i;
                peak_strengths[peak_count - 1] = strength;
            }
        }
    }
    let mut turns_xy = Vec::with_capacity(peak_count * 2);
    for &idx in &peak_indices[..peak_count] {
        turns_xy.push(u_xy[idx * 2]);
        turns_xy.push(u_xy[idx * 2 + 1]);
    }
    turns_xy
}

fn compute_turn_penalty(user_turns_xy: &[f32], collapsed: &[u8], geom: &KeyGeometry) -> f32 {
    let turn_count = user_turns_xy.len() / 2;
    if turn_count == 0 {
        return 0.0;
    }
    let mut sum_min = 0.0f32;
    for t in 0..turn_count {
        let tx = user_turns_xy[t * 2];
        let ty = user_turns_xy[t * 2 + 1];
        let mut best = f32::INFINITY;
        for &ch in collapsed {
            let k = (ch - b'a') as usize;
            let d = (tx - geom.key_x(k)).hypot(ty - geom.key_y(k));
            if d < best {
                best = d;
            }
        }
        sum_min += best;
    }
    sum_min / turn_count as f32
}

// =========================================================================
// SwipeTextHelper (pure Rust port of SwipeTextHelper.kt)
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ShiftMode {
    Off,
    Shifted,
    CapsLock,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormattedInsertion {
    pub committed_word: String,
    pub full_text: String,
    pub had_leading_space: bool,
}

fn ends_with_lone_letter_apostrophe(s: &str) -> bool {
    let mut rev = s.chars().rev();
    if rev.next() != Some('\'') {
        return false;
    }
    let Some(prev) = rev.next() else {
        return false;
    };
    if !prev.is_alphabetic() {
        return false;
    }
    match rev.next() {
        None => true,
        Some(before) => !before.is_alphabetic(),
    }
}

pub fn needs_leading_space(text_before_cursor: &str) -> bool {
    let Some(last) = text_before_cursor.chars().next_back() else {
        return false;
    };
    if last.is_whitespace() {
        return false;
    }
    if last == '\'' && ends_with_lone_letter_apostrophe(text_before_cursor) {
        return false;
    }
    if last == '"' || last == '\'' {
        let trimmed = &text_before_cursor[..text_before_cursor.len() - last.len_utf8()];
        return needs_leading_space(trimmed);
    }
    !matches!(
        last,
        '(' | '['
            | '{'
            | '\u{201C}'
            | '\u{2018}'
            | '/'
            | '-'
            | '\u{2014}'
            | '\u{2013}'
            | '@'
            | '#'
            | '$'
    )
}

pub fn apply_shift_mode(word: &str, shift_mode: ShiftMode) -> String {
    match shift_mode {
        ShiftMode::CapsLock => word.to_ascii_uppercase(),
        ShiftMode::Shifted => with_first_capital(word),
        ShiftMode::Off => word.to_string(),
    }
}

pub fn extract_previous_word(text_before_cursor: &str) -> Option<String> {
    if text_before_cursor.is_empty() || text_before_cursor.ends_with('\n') {
        return None;
    }
    let trimmed = text_before_cursor.trim_end_matches(|c| c == ' ' || c == '\t');
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() || !bytes[bytes.len() - 1].is_ascii_alphabetic() {
        return None;
    }
    let mut start = bytes.len() - 1;
    while start > 0 && bytes[start - 1].is_ascii_alphabetic() {
        start -= 1;
    }
    Some(trimmed[start..].to_ascii_lowercase())
}

pub fn format_swipe_insertion(
    word: &str,
    text_before_cursor: &str,
    shift_mode: ShiftMode,
) -> FormattedInsertion {
    let cased = apply_shift_mode(word, shift_mode);
    let add_space = needs_leading_space(text_before_cursor);
    let full_text = if add_space {
        format!(" {cased}")
    } else {
        cased.clone()
    };
    FormattedInsertion {
        committed_word: cased,
        full_text,
        had_leading_space: add_space,
    }
}

pub fn build_alternatives(
    candidates: &[SwipeCandidate],
    chosen_word: &str,
    shift_mode: ShiftMode,
    max_alternatives: usize,
) -> Vec<String> {
    if candidates.is_empty() || max_alternatives == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(max_alternatives);
    let mut seen: HashSet<String> = HashSet::with_capacity(max_alternatives + 2);
    seen.insert(chosen_word.to_ascii_lowercase());
    for cand in candidates {
        let cased = apply_shift_mode(&cand.word, shift_mode);
        if seen.insert(cased.to_ascii_lowercase()) {
            out.push(cased);
            if out.len() >= max_alternatives {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_path(geom: &KeyGeometry, word: &str) -> Vec<SwipePoint> {
        let mut pts: Vec<SwipePoint> = Vec::new();
        let bytes = word.as_bytes();
        for i in 0..bytes.len() {
            let k = (bytes[i] - b'a') as usize;
            let x = geom.key_x(k);
            let y = geom.key_y(k);
            if i > 0 {
                let prev = pts.last().copied().unwrap();
                for s in 1..=4 {
                    let t = s as f32 / 5.0;
                    pts.push(SwipePoint {
                        x: prev.x + t * (x - prev.x),
                        y: prev.y + t * (y - prev.y),
                    });
                }
            }
            pts.push(SwipePoint { x, y });
        }
        pts
    }

    #[test]
    fn decodes_word_and_manages_template_lifecycle() {
        let decoder = SwipeDecoder::from_assets(
            "the\nand\nhello\nworld\nkeyboard\n",
            "",
            &LexiconFilter::Unfiltered,
            "",
        );
        assert_eq!(decoder.built_base_generation(), 0);
        let geom = KeyGeometry::qwerty_classic();
        let path = synthetic_path(&geom, "hello");
        let res = decoder.decode(&path, None, 5, &HashSet::new());
        assert_eq!(res.first().map(|c| c.word.as_str()), Some("hello"));
        let gen1 = decoder.built_base_generation();
        assert_eq!(gen1, 1);

        // Second decode reuses templates.
        let _ = decoder.decode(&path, None, 5, &HashSet::new());
        assert_eq!(decoder.built_base_generation(), gen1);

        // release_templates drops them and next decode rebuilds.
        decoder.release_templates();
        assert_eq!(decoder.built_base_generation(), 0);
        let res2 = decoder.decode(&path, None, 5, &HashSet::new());
        assert_eq!(res2.first().map(|c| c.word.as_str()), Some("hello"));
        assert_eq!(decoder.built_base_generation(), 2);
    }

    #[test]
    fn swipe_text_helper_spacing_and_casing() {
        assert!(!needs_leading_space(""));
        assert!(needs_leading_space("hello"));
        assert!(!needs_leading_space("hello "));
        assert!(!needs_leading_space("O'"));
        assert!(needs_leading_space("word\""));
        assert!(!needs_leading_space("(\""));
        assert_eq!(extract_previous_word("hello world  "), Some("world".to_string()));
        assert_eq!(extract_previous_word("hello\n"), None);
        assert_eq!(apply_shift_mode("iPhone", ShiftMode::Shifted), "iPhone");
        assert_eq!(apply_shift_mode("hello", ShiftMode::Shifted), "Hello");
    }
}
