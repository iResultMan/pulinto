//! Splitting text for `CGEventKeyboardSetUnicodeString`, which takes at most
//! 20 UTF-16 units per event.

/// Most UTF-16 units one keyboard event carries.
pub const UNICODE_CHUNK: usize = 20;

/// UTF-16 chunks of at most `max` units, never splitting a surrogate pair.
pub fn utf16_chunks(text: &str, max: usize) -> Vec<Vec<u16>> {
    let mut chunks: Vec<Vec<u16>> = Vec::new();
    let mut current = Vec::new();
    let mut units = [0u16; 2];
    for ch in text.chars() {
        let encoded = ch.encode_utf16(&mut units);
        if current.len() + encoded.len() > max && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.extend_from_slice(encoded);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut_into_twenties() {
        let text = "a".repeat(45);
        let sizes: Vec<usize> = utf16_chunks(&text, UNICODE_CHUNK).iter().map(Vec::len).collect();
        assert_eq!(sizes, [20, 20, 5]);
    }

    #[test]
    fn a_surrogate_pair_stays_whole() {
        let text = format!("{}😀b", "a".repeat(19));
        let chunks = utf16_chunks(&text, UNICODE_CHUNK);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].len(), 19);
        assert_eq!(String::from_utf16(&chunks[1]).unwrap(), "😀b");
        let joined: Vec<u16> = chunks.concat();
        assert_eq!(String::from_utf16(&joined).unwrap(), text);
    }

    #[test]
    fn cyrillic_is_one_unit_per_letter_and_empty_is_nothing() {
        let chunks = utf16_chunks("привет", UNICODE_CHUNK);
        assert_eq!(chunks, vec!["привет".encode_utf16().collect::<Vec<_>>()]);
        assert!(utf16_chunks("", UNICODE_CHUNK).is_empty());
    }
}
