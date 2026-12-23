//! Line iteration that keeps the byte offset of every line.

/// An iterator over the lines of an instance of `BufRead`.
///
/// Each item is the byte offset of a line and the line without its ending, which is `\n`, `\r\n` or
/// `\r` as for a file that Python opens as text.
#[derive(Debug)]
pub struct Lines<B> {
    offset: usize,
    buf: B,
    /// The text up to the last `\n` read, which holds several lines if some of them end in `\r`.
    text: String,
    /// The start of the next line in `text`.
    next_line: usize,
}

impl<B> Lines<B> {
    /// Reads lines from `buf`, counting byte offsets from its current position.
    pub fn new(buf: B) -> Self {
        Self {
            offset: 0,
            buf,
            text: String::new(),
            next_line: 0,
        }
    }
}

impl<B: std::io::BufRead> Iterator for Lines<B> {
    type Item = Result<(usize, String), std::io::Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next_line == self.text.len() {
            self.text.clear();
            self.next_line = 0;
            match self.buf.read_line(&mut self.text) {
                Ok(0) => return None,
                Ok(_) => {}
                Err(err) => return Some(Err(err)),
            }
        }

        let rest = &self.text[self.next_line..];
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let line = rest[..end].to_string();
        let ending = match &rest[end..] {
            "" => 0,
            ending if ending.starts_with("\r\n") => 2,
            _ => 1,
        };

        let offset = self.offset;
        self.offset += end + ending;
        self.next_line += end + ending;
        Some(Ok((offset, line)))
    }
}
