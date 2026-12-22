//! Newline-delimited JSON as Ollama streams it. A network chunk can end in the middle of a line (or of a multi-byte
//! character), so bytes are buffered until a newline arrives.

#[derive(Default)]
pub struct Lines {
    buf: Vec<u8>,
}

impl Lines {
    /// Adds a chunk and returns every line it completed (without the newline; blank lines dropped).
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]).trim().to_string();
            if !text.is_empty() {
                out.push(text);
            }
        }
        out
    }

    /// What is left when the stream ends. A well-formed stream ends with a newline, so a non-empty rest means the
    /// connection was cut mid-line.
    pub fn finish(&mut self) -> Option<String> {
        let text = String::from_utf8_lossy(&std::mem::take(&mut self.buf)).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_split_across_chunks_is_rejoined() {
        let mut l = Lines::default();
        assert!(l.push(b"{\"a\":").is_empty());
        assert_eq!(l.push(b"1}\n{\"b\":2}\n{\"c\""), vec!["{\"a\":1}", "{\"b\":2}"]);
        assert_eq!(l.push(b":3}\n"), vec!["{\"c\":3}"]);
        assert_eq!(l.finish(), None);
    }

    #[test]
    fn a_multibyte_character_split_across_chunks_survives() {
        let mut l = Lines::default();
        let bytes = "{\"t\":\"é\"}\n".as_bytes();
        let cut = bytes.iter().position(|&b| b == 0xC3).unwrap() + 1; // between the two bytes of é
        assert!(l.push(&bytes[..cut]).is_empty());
        assert_eq!(l.push(&bytes[cut..]), vec!["{\"t\":\"é\"}"]);
    }

    #[test]
    fn blank_lines_and_crlf_are_ignored() {
        let mut l = Lines::default();
        assert_eq!(l.push(b"\n\r\n{\"a\":1}\r\n\n"), vec!["{\"a\":1}"]);
    }

    #[test]
    fn a_cut_stream_leaves_a_remainder() {
        let mut l = Lines::default();
        l.push(b"{\"a\":1}\n{\"b\":");
        assert_eq!(l.finish().as_deref(), Some("{\"b\":"));
    }
}
