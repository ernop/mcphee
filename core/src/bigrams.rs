use std::collections::HashMap;

/// Parsed `vendor/wordfreq/en-30k.txt` frequency ranks (1-based) and ordered word list (0-based).
#[derive(Debug, Clone, Default)]
pub struct FreqTable {
    pub words: Vec<String>,
    pub ranks: HashMap<String, u32>,
}

impl FreqTable {
    pub fn parse(text: &str) -> Self {
        let mut words = Vec::with_capacity(30_000);
        let mut ranks = HashMap::with_capacity(32_768);
        for line in text.lines() {
            let w = line.trim();
            if w.is_empty() || w.starts_with('#') {
                continue;
            }
            let lower = if w.bytes().all(|b| b.is_ascii() && !b.is_ascii_uppercase()) {
                w.to_string()
            } else {
                w.to_lowercase()
            };
            let rank = (words.len() + 1) as u32;
            words.push(lower.clone());
            ranks.entry(lower).or_insert(rank);
        }
        Self { words, ranks }
    }

    #[inline]
    pub fn get(&self, word: &str) -> Option<u32> {
        self.ranks.get(word).copied()
    }

    #[inline]
    pub fn freq_id(&self, lower: &str) -> Option<u32> {
        let mut r = self.ranks.get(lower).copied();
        if r.is_none() && lower.contains('\'') {
            let stripped = lower.replace('\'', "");
            r = self.ranks.get(&stripped).copied();
        }
        r.filter(|&rank| (1..=30_000).contains(&rank)).map(|rank| rank - 1)
    }

    pub fn is_empty(&self) -> bool {
        self.ranks.is_empty()
    }
}

/// Compact bigram table parsed from `vendor/wordfreq/en-bigrams.txt`.
/// Key: `(id1 << 15) | id2`, Value: quantized half-bit cost (`u8`, 1..=31 -> 0.5..=15.5 bits).
#[derive(Debug, Clone, Default)]
pub struct BigramTable {
    map: HashMap<u32, u8>,
}

impl BigramTable {
    pub fn parse(text: &str) -> Self {
        let mut map = HashMap::with_capacity(262_144);
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split(' ');
            let Some(first) = parts.next() else {
                continue;
            };
            let Ok(id1) = u32::from_str_radix(first, 36) else {
                continue;
            };
            if id1 >= 32_768 {
                continue;
            }
            let hi = id1 << 15;
            for pair in parts {
                let Some((id2_s, q_s)) = pair.split_once(':') else {
                    continue;
                };
                if let (Ok(id2), Ok(q)) =
                    (u32::from_str_radix(id2_s, 36), u8::from_str_radix(q_s, 36))
                {
                    if id2 < 32_768 && q > 0 {
                        map.insert(hi | id2, q);
                    }
                }
            }
        }
        Self { map }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    #[inline]
    pub fn lookup_half_bits(&self, id1: u32, id2: u32) -> Option<u8> {
        if id1 >= 32_768 || id2 >= 32_768 {
            return None;
        }
        self.map.get(&((id1 << 15) | id2)).copied()
    }

    #[inline]
    pub fn lookup_bits(&self, id1: u32, id2: u32) -> Option<f64> {
        self.lookup_half_bits(id1, id2).map(|q| (q as f64) * 0.5)
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (u32, u32, u8)> + '_ {
        self.map
            .iter()
            .map(|(&key, &q)| (key >> 15, key & 0x7FFF, q))
    }

    #[inline]
    pub fn contains_pair(&self, id1: u32, id2: u32) -> bool {
        self.map.contains_key(&((id1 << 15) | id2))
    }
}
