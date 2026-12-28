/// Bidirectional UTF-8 byte offset <-> UTF-16 code-unit offset mapper.
///
/// Rust strings index by UTF-8 bytes, while both JavaScript DOM selections and
/// Android Kotlin `String` / `Editable` offsets index by UTF-16 code units.
/// Pure-ASCII inputs take an O(1) zero-allocation fast path.
#[derive(Debug, Clone)]
pub struct SpanMapper {
    ascii: bool,
    text_len: usize,
    /// `byte_to_u16[byte_idx]` = UTF-16 offset (defined at every UTF-8 char boundary).
    byte_to_u16: Vec<usize>,
    /// `u16_to_byte[u16_idx]` = UTF-8 byte offset of the character covering `u16_idx`.
    u16_to_byte: Vec<usize>,
}

impl SpanMapper {
    pub fn new(text: &str) -> Self {
        if text.is_ascii() {
            return Self {
                ascii: true,
                text_len: text.len(),
                byte_to_u16: Vec::new(),
                u16_to_byte: Vec::new(),
            };
        }
        let mut byte_to_u16 = vec![0usize; text.len() + 1];
        let mut u16_to_byte = Vec::with_capacity(text.len() + 1);
        let mut u16_pos = 0usize;
        for (b_idx, ch) in text.char_indices() {
            let blen = ch.len_utf8();
            let ulen = ch.len_utf16();
            for b in b_idx..(b_idx + blen) {
                byte_to_u16[b] = u16_pos;
            }
            for _ in 0..ulen {
                u16_to_byte.push(b_idx);
            }
            u16_pos += ulen;
        }
        byte_to_u16[text.len()] = u16_pos;
        u16_to_byte.push(text.len());
        Self {
            ascii: false,
            text_len: text.len(),
            byte_to_u16,
            u16_to_byte,
        }
    }

    #[inline]
    pub fn utf16_len(&self) -> usize {
        if self.ascii {
            self.text_len
        } else {
            self.u16_to_byte.len().saturating_sub(1)
        }
    }

    #[inline]
    pub fn byte_to_u16(&self, byte_idx: usize) -> usize {
        if self.ascii {
            byte_idx.min(self.text_len)
        } else {
            self.byte_to_u16[byte_idx.min(self.text_len)]
        }
    }

    #[inline]
    pub fn u16_to_byte(&self, u16_idx: usize) -> usize {
        if self.ascii {
            u16_idx.min(self.text_len)
        } else {
            let max_u16 = self.utf16_len();
            self.u16_to_byte[u16_idx.min(max_u16)]
        }
    }

    pub fn u16_ranges_to_byte(&self, ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
        ranges
            .iter()
            .filter_map(|&(s, e)| {
                let bs = self.u16_to_byte(s);
                let be = self.u16_to_byte(e);
                if bs < be {
                    Some((bs, be))
                } else {
                    None
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::SpanMapper;

    #[test]
    fn maps_ascii_and_surrogate_pairs_roundtrip() {
        let s = "Hi 👋 café!";
        let m = SpanMapper::new(s);
        // "Hi " = 3 u16, "👋" = 2 u16 (4 utf8), " " = 1 u16, "café!" = 5 u16 (6 utf8)
        let cafe_byte = s.find("café").unwrap();
        assert_eq!(m.byte_to_u16(cafe_byte), 6);
        assert_eq!(m.u16_to_byte(6), cafe_byte);
        let bang_byte = s.find('!').unwrap();
        assert_eq!(m.byte_to_u16(bang_byte), 10);
        assert_eq!(m.u16_to_byte(10), bang_byte);
        assert_eq!(m.utf16_len(), 11);
    }
}
