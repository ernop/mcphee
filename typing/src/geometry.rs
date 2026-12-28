use serde::{Deserialize, Serialize};

pub const ROW_ASPECT: f32 = 1.25;
pub const SAMPLE_COUNT: usize = 24;
pub const Q_CANONICAL_X: f32 = 0.5;
pub const Q_CANONICAL_Y: f32 = 0.0;

/// Spread constants from `meant-word-rule.json` / `Aim.kt`.
pub const AIM_SPREAD_X: f64 = 0.0265;
pub const AIM_SPREAD_Y: f64 = 0.1533;

/// One thumb press's horizontal scatter, in key widths; narrower measured spreads count as this.
pub const TYPICAL_PRESS_STD_X: f32 = 0.30;

/// The lowest letter row, from its middle on up by this many rows.
const LOW_ROWS: f32 = 0.72;

/// Polygon-board constants (from `BoardGeometry.kt`).
pub const BOARD_WIDTH: f64 = 10.0;
pub const BOARD_SPACE_REACH: f32 = 3.2;
pub const BOARD_FACING_SPACE: f32 = (0.3 / AIM_SPREAD_Y) as f32;

const MIN_SPACE_PRESSES: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SwipePoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwipeCandidate {
    pub word: String,
    pub score: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aim {
    pub shift_x: f64,
    pub shift_y: f64,
    pub spread_x: f64,
    pub spread_y: f64,
}

impl Aim {
    pub const PAINTED: Aim = Aim {
        shift_x: 0.0,
        shift_y: 0.0,
        spread_x: AIM_SPREAD_X,
        spread_y: AIM_SPREAD_Y,
    };
}

impl Default for Aim {
    fn default() -> Self {
        Self::PAINTED
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceReach {
    pub count: i32,
    pub mean_x: f32,
    pub std_x: f32,
}

impl SpaceReach {
    pub const NONE: SpaceReach = SpaceReach {
        count: 0,
        mean_x: 0.0,
        std_x: 0.0,
    };

    #[inline]
    pub fn is_ready(&self) -> bool {
        self.count >= MIN_SPACE_PRESSES
    }

    pub fn build(count: i32, sum_x: f64, sum_x_sq: f64) -> Self {
        if count <= 0 || !sum_x.is_finite() || !sum_x_sq.is_finite() {
            return Self::NONE;
        }
        let mean = sum_x / count as f64;
        let variance = (sum_x_sq / count as f64 - mean * mean).max(0.0);
        Self {
            count,
            mean_x: mean as f32,
            std_x: variance.sqrt() as f32,
        }
    }
}

impl Default for SpaceReach {
    fn default() -> Self {
        Self::NONE
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchCalibrationProfile {
    #[serde(default = "default_aims")]
    pub aims: Vec<Aim>,
    #[serde(default)]
    pub presses: i32,
    #[serde(default)]
    pub geometry_key: String,
    #[serde(default)]
    pub space_reach: SpaceReach,
}

fn default_aims() -> Vec<Aim> {
    vec![Aim::PAINTED; 26]
}

impl Default for TouchCalibrationProfile {
    fn default() -> Self {
        Self {
            aims: default_aims(),
            presses: 0,
            geometry_key: String::new(),
            space_reach: SpaceReach::NONE,
        }
    }
}

impl TouchCalibrationProfile {
    #[inline]
    pub fn aim_of(&self, letter_idx: usize) -> Aim {
        self.aims.get(letter_idx).copied().unwrap_or(Aim::PAINTED)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyRoom {
    pub strips: Vec<Strip>,
    pub area: f32,
}

/// Wire DTO passed once per layout change from Kotlin (`KeyGeometry` or `BoardGeometry`) or Web UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyGeometrySpec {
    pub key_x: Vec<f32>,
    pub key_y: Vec<f32>,
    #[serde(default)]
    pub merged_groups: Vec<String>,
    #[serde(default = "default_max_letter_row_y")]
    pub max_letter_row_y: f32,
    pub row_width: f32,
    #[serde(default)]
    pub space_below_x: Vec<Option<f32>>,
    #[serde(default)]
    pub tap_letters: Vec<char>,
    #[serde(default = "default_key_width")]
    pub key_width: f32,
    /// Optional explicit space neighbors string (for polygon boards).
    #[serde(default)]
    pub space_neighbors: Option<String>,
    /// Optional explicit total letters area (for polygon boards).
    #[serde(default)]
    pub letters_area: Option<f32>,
    /// Optional explicit per-letter rooms (for polygon boards; row layouts compute rooms lazily/eagerly).
    #[serde(default)]
    pub rooms: Option<Vec<KeyRoom>>,
    /// Optional polygon Space cells already scaled into press-spread coordinates (`BoardGeometry.spaces`).
    /// When `Some`, activates polygon-board Space semantics (`mayMeanSpace`, `facesSpace`, `spreadsFromSpace`).
    #[serde(default)]
    pub space_polygons_in_spreads: Option<Vec<Vec<SwipePoint>>>,
    /// Optional identity string (for equality on polygon boards).
    #[serde(default)]
    pub geometry_id: Option<String>,
}

fn default_max_letter_row_y() -> f32 {
    ROW_ASPECT * 2.0
}

fn default_key_width() -> f32 {
    1.0
}

#[derive(Debug, Clone)]
pub struct KeyGeometry {
    pub key_x: [f32; 26],
    pub key_y: [f32; 26],
    pub merged_groups: [String; 26],
    pub max_letter_row_y: f32,
    pub row_width: f32,
    pub space_below_x: [f32; 52],
    pub tap_letters: [u8; 26],
    pub key_width: f32,
    pub space_neighbors: String,
    pub space_neighbor_mask: u32,
    pub letters_area: f32,
    pub has_merged_keys: bool,
    pub key_of: [u8; 26],
    pub spacebar_outlier_y: f32,
    letter_distance: [f32; 26 * 26],
    rooms: [KeyRoom; 26],
    space_polygons_in_spreads: Option<Vec<Vec<SwipePoint>>>,
    pub geometry_id: Option<String>,
}

impl KeyGeometry {
    pub fn from_spec(spec: KeyGeometrySpec) -> Result<Self, String> {
        if spec.key_x.len() != 26 || spec.key_y.len() != 26 {
            return Err(format!(
                "KeyGeometry requires 26 key coordinates (got {}, {})",
                spec.key_x.len(),
                spec.key_y.len()
            ));
        }
        let mut key_x = [0.0f32; 26];
        let mut key_y = [0.0f32; 26];
        key_x.copy_from_slice(&spec.key_x);
        key_y.copy_from_slice(&spec.key_y);

        let merged_groups: [String; 26] = std::array::from_fn(|i| {
            spec.merged_groups.get(i).cloned().unwrap_or_default()
        });
        let tap_letters: [u8; 26] = std::array::from_fn(|i| {
            spec.tap_letters
                .get(i)
                .copied()
                .map(|c| c.to_ascii_lowercase() as u8)
                .unwrap_or(b'a' + i as u8)
        });

        for i in 0..26 {
            for ch in merged_groups[i].bytes() {
                if !ch.is_ascii_lowercase() {
                    return Err(format!("INVALID_MERGED_GROUP key={}", merged_groups[i]));
                }
                if tap_letters[(ch - b'a') as usize] != tap_letters[i] {
                    return Err(format!(
                        "MERGED_KEY_WITHOUT_ONE_TAP_LETTER key={}",
                        merged_groups[i]
                    ));
                }
            }
        }

        let mut space_below_x = [f32::NAN; 52];
        if spec.space_below_x.len() == 52 {
            for (i, v) in spec.space_below_x.iter().enumerate() {
                space_below_x[i] = v.unwrap_or(f32::NAN);
            }
        }

        let space_neighbors = match spec.space_neighbors {
            Some(s) => s,
            None => {
                let mut s = String::new();
                for i in 0..26 {
                    if !space_below_x[2 * i].is_nan() {
                        s.push((b'a' + i as u8) as char);
                    }
                }
                s
            }
        };
        let mut space_neighbor_mask = 0u32;
        for b in space_neighbors.bytes() {
            if b.is_ascii_lowercase() {
                space_neighbor_mask |= 1u32 << (b - b'a');
            }
        }

        let letters_area = spec
            .letters_area
            .unwrap_or_else(|| spec.row_width * (spec.max_letter_row_y + ROW_ASPECT));
        let has_merged_keys = merged_groups.iter().any(|g| g.len() >= 2);
        let key_of: [u8; 26] = std::array::from_fn(|i| {
            let grp = &merged_groups[i];
            if grp.len() >= 2 {
                grp.bytes().min().unwrap_or(b'a' + i as u8) - b'a'
            } else {
                i as u8
            }
        });
        let key_width = spec.key_width;
        let mut letter_distance = [0.0f32; 26 * 26];
        for ia in 0..26 {
            for ib in 0..26 {
                let merged = ia == ib
                    || (merged_groups[ia].len() >= 2
                        && merged_groups[ia].as_bytes().contains(&(b'a' + ib as u8)));
                letter_distance[ia * 26 + ib] = if merged {
                    0.0
                } else {
                    ((key_x[ia] - key_x[ib]) / key_width).hypot(key_y[ia] - key_y[ib])
                };
            }
        }

        let rooms: [KeyRoom; 26] = if let Some(r) = spec.rooms {
            if r.len() != 26 {
                return Err(format!("KeyGeometry rooms must have length 26 (got {})", r.len()));
            }
            let mut iter = r.into_iter();
            std::array::from_fn(|_| iter.next().unwrap())
        } else {
            std::array::from_fn(|idx| compute_row_room(&key_x, &key_y, idx))
        };

        Ok(Self {
            key_x,
            key_y,
            merged_groups,
            max_letter_row_y: spec.max_letter_row_y,
            row_width: spec.row_width,
            space_below_x,
            tap_letters,
            key_width,
            space_neighbors,
            space_neighbor_mask,
            letters_area,
            has_merged_keys,
            key_of,
            spacebar_outlier_y: spec.max_letter_row_y + ROW_ASPECT * 0.5,
            letter_distance,
            rooms,
            space_polygons_in_spreads: spec.space_polygons_in_spreads,
            geometry_id: spec.geometry_id,
        })
    }

    /// Standard even QWERTY grid geometry (useful for tests and standalone fallback).
    pub fn qwerty_classic() -> Self {
        let mut key_x = [0.0f32; 26];
        let mut key_y = [0.0f32; 26];
        let rows: [(&str, f32, f32); 3] = [
            ("qwertyuiop", 0.5, 0.0),
            ("asdfghjkl", 1.0, ROW_ASPECT),
            ("zxcvbnm", 2.0, ROW_ASPECT * 2.0),
        ];
        for (letters, start_x, y) in rows {
            for (i, ch) in letters.bytes().enumerate() {
                let idx = (ch - b'a') as usize;
                key_x[idx] = start_x + i as f32;
                key_y[idx] = y;
            }
        }
        // Classic bottom row has Space spanning ~[2.5, 7.5], under c, v, b, n, m.
        let mut space_below_x: Vec<Option<f32>> = vec![None; 52];
        for ch in b"cvbnm" {
            let i = (*ch - b'a') as usize;
            space_below_x[2 * i] = Some(2.5);
            space_below_x[2 * i + 1] = Some(7.5);
        }
        Self::from_spec(KeyGeometrySpec {
            key_x: key_x.to_vec(),
            key_y: key_y.to_vec(),
            merged_groups: vec![String::new(); 26],
            max_letter_row_y: ROW_ASPECT * 2.0,
            row_width: 10.0,
            space_below_x,
            tap_letters: (0..26).map(|i| (b'a' + i as u8) as char).collect(),
            key_width: 1.0,
            space_neighbors: None,
            letters_area: None,
            rooms: None,
            space_polygons_in_spreads: None,
            geometry_id: None,
        })
        .unwrap()
    }

    #[inline]
    pub fn key_x(&self, idx: usize) -> f32 {
        self.key_x[idx]
    }

    #[inline]
    pub fn key_y(&self, idx: usize) -> f32 {
        self.key_y[idx]
    }

    #[inline]
    pub fn room_of(&self, idx: usize) -> &KeyRoom {
        &self.rooms[idx]
    }

    #[inline]
    pub fn is_space_neighbor(&self, ch: u8) -> bool {
        ch.is_ascii_lowercase() && (self.space_neighbor_mask & (1u32 << (ch - b'a'))) != 0
    }

    #[inline]
    pub fn key_index_of(&self, ch: u8) -> usize {
        self.key_of[(ch - b'a') as usize] as usize
    }

    #[inline]
    pub fn same_key(&self, a: u8, b: u8) -> bool {
        a == b
            || (a.is_ascii_lowercase()
                && b.is_ascii_lowercase()
                && self.key_of[(a - b'a') as usize] == self.key_of[(b - b'a') as usize])
    }

    #[inline]
    pub fn key_mask(&self, letter_mask: u32) -> u32 {
        if !self.has_merged_keys {
            return letter_mask;
        }
        let mut rest = letter_mask;
        let mut out = 0u32;
        while rest != 0 {
            let bit = rest.trailing_zeros() as usize;
            if bit < 26 {
                out |= 1u32 << self.key_of[bit];
            }
            rest &= rest - 1;
        }
        out
    }

    #[inline]
    pub fn merged_group_of(&self, ch: u8) -> &str {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_lowercase() {
            let grp = &self.merged_groups[(low - b'a') as usize];
            if grp.len() >= 2 {
                return grp.as_str();
            }
        }
        ""
    }

    #[inline]
    pub fn merged_group_bytes(&self, ch: u8) -> &[u8] {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_lowercase() {
            let grp = self.merged_groups[(low - b'a') as usize].as_bytes();
            if grp.len() >= 2 {
                return grp;
            }
        }
        &[]
    }

    #[inline]
    pub fn is_merged_char(&self, ch: u8) -> bool {
        let low = ch.to_ascii_lowercase();
        low.is_ascii_lowercase() && self.merged_groups[(low - b'a') as usize].len() >= 2
    }

    #[inline]
    pub fn tap_letter_of(&self, ch: u8) -> u8 {
        self.tap_letters[(ch - b'a') as usize]
    }

    #[inline]
    pub fn is_tap_on_merged_key(&self, ch: u8) -> bool {
        let low = ch.to_ascii_lowercase();
        low.is_ascii_lowercase()
            && self.is_merged_char(low)
            && self.tap_letter_of(low) == low
    }

    #[inline]
    pub fn are_merged(&self, a: u8, b: u8) -> bool {
        let la = a.to_ascii_lowercase();
        let lb = b.to_ascii_lowercase();
        if la == lb {
            return true;
        }
        if !la.is_ascii_lowercase() || !lb.is_ascii_lowercase() {
            return false;
        }
        let grp = self.merged_groups[(la - b'a') as usize].as_bytes();
        grp.len() >= 2 && grp.contains(&lb)
    }

    #[inline]
    pub fn distance(&self, a: u8, b: u8) -> f32 {
        if a.is_ascii_lowercase() && b.is_ascii_lowercase() {
            return self.letter_distance[(a - b'a') as usize * 26 + (b - b'a') as usize];
        }
        let la = a.to_ascii_lowercase();
        let lb = b.to_ascii_lowercase();
        if la == lb {
            return 0.0;
        }
        if !la.is_ascii_lowercase() || !lb.is_ascii_lowercase() {
            return 4.0;
        }
        self.letter_distance[(la - b'a') as usize * 26 + (lb - b'a') as usize]
    }

    pub fn may_mean_space(&self, letter: u8, press: Option<SwipePoint>) -> bool {
        if let Some(ref spaces) = self.space_polygons_in_spreads {
            return match press {
                None => self.is_space_neighbor(letter),
                Some(p) => spreads_from_space_polygons(spaces, p) <= BOARD_SPACE_REACH,
            };
        }
        let y = press
            .map(|p| p.y)
            .unwrap_or_else(|| self.key_y[(letter - b'a') as usize]);
        y > self.max_letter_row_y - LOW_ROWS * ROW_ASPECT
    }

    pub fn faces_space(&self, letter: u8, press: SwipePoint) -> bool {
        if let Some(ref spaces) = self.space_polygons_in_spreads {
            return spreads_from_space_polygons(spaces, press) <= BOARD_FACING_SPACE;
        }
        press.y >= self.key_y[(letter - b'a') as usize] + ROW_ASPECT / 5.0
    }

    pub fn spreads_from_space(
        &self,
        letter: u8,
        press: Option<SwipePoint>,
        aim_x: f32,
        reach: SpaceReach,
    ) -> f32 {
        if let Some(ref spaces) = self.space_polygons_in_spreads {
            return match press {
                None => 0.0,
                Some(p) => spreads_from_space_polygons(spaces, p),
            };
        }
        let (mean_x, std_x) = if reach.is_ready() {
            (reach.mean_x, reach.std_x)
        } else {
            let idx = (letter - b'a') as usize;
            let left = self.space_below_x[2 * idx];
            let right = self.space_below_x[2 * idx + 1];
            ((left + right) / 2.0, (right - left) / 12.0f32.sqrt())
        };
        let px = press.map(|p| p.x).unwrap_or(aim_x);
        (px - mean_x).abs() / std_x.max(TYPICAL_PRESS_STD_X)
    }

    pub fn nearest_key_indices(&self, x: f32, y: f32, max_radius: f32, max_count: usize) -> Vec<usize> {
        let mut dists = [0.0f32; 26];
        let mut order: [usize; 26] = std::array::from_fn(|i| i);
        for i in 0..26 {
            dists[i] = ((self.key_x[i] - x) / self.key_width).hypot(self.key_y[i] - y);
        }
        for i in 1..26 {
            let idx = order[i];
            let d = dists[idx];
            let mut j = i;
            while j > 0 && dists[order[j - 1]] > d {
                order[j] = order[j - 1];
                j -= 1;
            }
            order[j] = idx;
        }
        let limit = max_count.clamp(1, 26);
        let mut result = Vec::with_capacity(limit * 2);
        let mut distinct_keys = 0usize;
        for &idx in &order {
            let d = dists[idx];
            if !result.is_empty() && d > max_radius {
                break;
            }
            let gx = self.key_x[idx];
            let gy = self.key_y[idx];
            let same_physical = result
                .iter()
                .any(|&prev| self.key_x[prev] == gx && self.key_y[prev] == gy);
            if !same_physical {
                if distinct_keys >= limit {
                    break;
                }
                distinct_keys += 1;
            }
            result.push(idx);
        }
        result
    }

    pub fn same_positions(&self, other: &KeyGeometry) -> bool {
        self.max_letter_row_y == other.max_letter_row_y
            && self.key_x == other.key_x
            && self.key_y == other.key_y
            && self.merged_groups == other.merged_groups
    }
}

fn compute_row_room(key_x: &[f32; 26], key_y: &[f32; 26], index: usize) -> KeyRoom {
    let x = key_x[index];
    let y = key_y[index];
    let mut left_max: Option<f32> = None;
    let mut right_min: Option<f32> = None;
    for i in 0..26 {
        if key_y[i] == y {
            let ox = key_x[i];
            if ox < x {
                left_max = Some(match left_max {
                    Some(cur) => cur.max(ox),
                    None => ox,
                });
            } else if ox > x {
                right_min = Some(match right_min {
                    Some(cur) => cur.min(ox),
                    None => ox,
                });
            }
        }
    }
    let left = left_max.map(|it| (x - it) / 2.0);
    let right = right_min.map(|it| (it - x) / 2.0);
    let to_left = left.or(right).unwrap_or(0.5);
    let to_right = right.or(left).unwrap_or(0.5);
    let half_row = ROW_ASPECT / 2.0;
    KeyRoom {
        strips: vec![Strip {
            left: x - to_left,
            top: y - half_row,
            right: x + to_right,
            bottom: y + half_row,
        }],
        area: (to_left + to_right) * ROW_ASPECT,
    }
}

fn polygon_contains(shape: &[SwipePoint], x: f32, y: f32) -> bool {
    let mut right = false;
    let mut left = false;
    let n = shape.len();
    for i in 0..n {
        let a = shape[i];
        let b = shape[(i + 1) % n];
        let side = (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        if side > 1e-4 {
            right = true;
        } else if side < -1e-4 {
            left = true;
        }
    }
    !(right && left)
}

fn point_to_polygon_distance(shape: &[SwipePoint], place: SwipePoint) -> f32 {
    if shape.is_empty() {
        return f32::INFINITY;
    }
    if polygon_contains(shape, place.x, place.y) {
        return 0.0;
    }
    let n = shape.len();
    let mut best = f32::INFINITY;
    for i in 0..n {
        let p = shape[i];
        let q = shape[(i + 1) % n];
        if p == q {
            continue;
        }
        let dx = q.x - p.x;
        let dy = q.y - p.y;
        let denom = dx * dx + dy * dy;
        let part = if denom > 0.0 {
            (((place.x - p.x) * dx + (place.y - p.y) * dy) / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cx = p.x + dx * part;
        let cy = p.y + dy * part;
        let d = (cx - place.x).hypot(cy - place.y);
        if d < best {
            best = d;
        }
    }
    best
}

fn spreads_from_space_polygons(spaces: &[Vec<SwipePoint>], press: SwipePoint) -> f32 {
    let at = SwipePoint {
        x: (press.x as f64 / (AIM_SPREAD_X * BOARD_WIDTH)) as f32,
        y: (press.y as f64 / (AIM_SPREAD_Y * ROW_ASPECT as f64)) as f32,
    };
    spaces
        .iter()
        .map(|s| point_to_polygon_distance(s, at))
        .fold(f32::INFINITY, f32::min)
}

/// Canonical even QWERTY coordinates (used for `qwerty_distance` fallback).
fn even_qwerty_coords() -> ([f32; 26], [f32; 26]) {
    let mut kx = [0.0f32; 26];
    let mut ky = [0.0f32; 26];
    let rows: [(&str, f32, f32); 3] = [
        ("qwertyuiop", 0.5, 0.0),
        ("asdfghjkl", 1.0, ROW_ASPECT),
        ("zxcvbnm", 2.0, ROW_ASPECT * 2.0),
    ];
    for (letters, start_x, y) in rows {
        for (i, ch) in letters.bytes().enumerate() {
            let idx = (ch - b'a') as usize;
            kx[idx] = start_x + i as f32;
            ky[idx] = y;
        }
    }
    (kx, ky)
}

pub fn qwerty_distance(a: u8, b: u8) -> f32 {
    if a == b {
        return 0.0;
    }
    if !a.is_ascii_lowercase() || !b.is_ascii_lowercase() {
        return 3.0;
    }
    let (kx, ky) = even_qwerty_coords();
    let ia = (a - b'a') as usize;
    let ib = (b - b'a') as usize;
    (kx[ia] - kx[ib]).hypot(ky[ia] - ky[ib])
}

pub fn collapse_letters(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev = 0u8;
    for b in raw.bytes() {
        let lower = if b.is_ascii_lowercase() {
            b
        } else if b.is_ascii_uppercase() {
            b + 32
        } else {
            continue;
        };
        if lower != prev {
            out.push(lower as char);
            prev = lower;
        }
    }
    out
}

pub fn path_length(xs: &[f32], ys: &[f32], count: usize) -> f32 {
    let mut total = 0.0f32;
    if count < 2 {
        return 0.0;
    }
    for i in 0..count - 1 {
        total += (xs[i + 1] - xs[i]).hypot(ys[i + 1] - ys[i]);
    }
    total
}

pub fn resample_polyline(
    xs: &[f32],
    ys: &[f32],
    count: usize,
    out_xy: &mut [f32],
    out_offset: usize,
    sample_count: usize,
) {
    if count == 0 || sample_count == 0 {
        return;
    }
    let total = path_length(xs, ys, count);
    if total < 1e-6 || count == 1 || sample_count == 1 {
        let x = xs[0];
        let y = ys[0];
        for s in 0..sample_count {
            out_xy[out_offset + s * 2] = x;
            out_xy[out_offset + s * 2 + 1] = y;
        }
        return;
    }
    let step = total / (sample_count - 1) as f32;
    out_xy[out_offset] = xs[0];
    out_xy[out_offset + 1] = ys[0];
    let mut written = 1usize;
    let mut acc = 0.0f32;
    let mut i = 0usize;
    let mut x0 = xs[0];
    let mut y0 = ys[0];
    while written < sample_count && i < count - 1 {
        let x1 = xs[i + 1];
        let y1 = ys[i + 1];
        let seg = (x1 - x0).hypot(y1 - y0);
        if acc + seg >= step {
            let t = if seg > 1e-9 { (step - acc) / seg } else { 0.0 };
            let nx = x0 + t * (x1 - x0);
            let ny = y0 + t * (y1 - y0);
            out_xy[out_offset + written * 2] = nx;
            out_xy[out_offset + written * 2 + 1] = ny;
            written += 1;
            x0 = nx;
            y0 = ny;
            acc = 0.0;
        } else {
            acc += seg;
            i += 1;
            x0 = x1;
            y0 = y1;
        }
    }
    let last_x = xs[count - 1];
    let last_y = ys[count - 1];
    while written < sample_count {
        out_xy[out_offset + written * 2] = last_x;
        out_xy[out_offset + written * 2 + 1] = last_y;
        written += 1;
    }
}

pub fn normalize_shape(xy: &[f32], offset: usize, out_xy: &mut [f32], sample_count: usize) {
    let mut sum_x = 0.0f32;
    let mut sum_y = 0.0f32;
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for i in 0..sample_count {
        let x = xy[offset + i * 2];
        let y = xy[offset + i * 2 + 1];
        sum_x += x;
        sum_y += y;
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    }
    let mean_x = sum_x / sample_count as f32;
    let mean_y = sum_y / sample_count as f32;
    let scale = (max_x - min_x).max(max_y - min_y).max(1.0);
    let inv_scale = 1.0 / scale;
    for i in 0..sample_count {
        out_xy[i * 2] = (xy[offset + i * 2] - mean_x) * inv_scale;
        out_xy[i * 2 + 1] = (xy[offset + i * 2 + 1] - mean_y) * inv_scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qwerty_classic_geometry_distances_and_rooms() {
        let g = KeyGeometry::qwerty_classic();
        assert_eq!(g.distance(b'a', b'a'), 0.0);
        assert!((g.distance(b'a', b's') - 1.0).abs() < 1e-5);
        assert!(g.is_space_neighbor(b'v'));
        assert!(!g.is_space_neighbor(b'q'));
        let room_s = g.room_of((b's' - b'a') as usize);
        assert_eq!(room_s.strips.len(), 1);
        assert!((room_s.area - ROW_ASPECT).abs() < 1e-4);
    }

    #[test]
    fn resample_and_normalize_shape_basic() {
        let xs = [0.0f32, 4.0];
        let ys = [0.0f32, 0.0];
        let mut resampled = [0.0f32; SAMPLE_COUNT * 2];
        resample_polyline(&xs, &ys, 2, &mut resampled, 0, SAMPLE_COUNT);
        assert!((resampled[0] - 0.0).abs() < 1e-5);
        assert!((resampled[(SAMPLE_COUNT - 1) * 2] - 4.0).abs() < 1e-4);
        let mut norm = [0.0f32; SAMPLE_COUNT * 2];
        normalize_shape(&resampled, 0, &mut norm, SAMPLE_COUNT);
        assert!((norm[0] - (-0.5)).abs() < 1e-4);
        assert!((norm[(SAMPLE_COUNT - 1) * 2] - 0.5).abs() < 1e-4);
    }
}
