//! What programs say while they work.

use tokio::io::{AsyncRead, AsyncReadExt};

/// Reads what a program says to people. Progress overwrites itself on a terminal, so
/// a line can also end with a carriage return.
pub(crate) struct Lines<R> {
    from: R,
    read: Vec<u8>,
    /// The last ones, to say what went wrong.
    last: Vec<String>,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    pub fn new(from: R) -> Self {
        Self {
            from,
            read: Vec::new(),
            last: Vec::new(),
        }
    }

    /// May be dropped and called again without losing anything.
    pub async fn next(&mut self) -> Option<String> {
        loop {
            let end = self
                .read
                .iter()
                .position(|byte| matches!(byte, b'\r' | b'\n'));
            if let Some(end) = end {
                let line: Vec<u8> = self.read.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line).trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if self.last.len() == 20 {
                    self.last.remove(0);
                }
                self.last.push(line.clone());
                return Some(line);
            }
            match self.from.read_buf(&mut self.read).await {
                Ok(1..) => {}
                // A last line without an end.
                _ if !self.read.is_empty() => self.read.push(b'\n'),
                _ => return None,
            }
        }
    }

    pub fn last_words(&self) -> String {
        let telling = ["fatal:", "error:", "remote:", "ssh:", "ERROR:"];
        let tells = |line: &&String| telling.iter().any(|word| line.starts_with(word));
        let mut words: Vec<&str> = self.last.iter().filter(tells).map(String::as_str).collect();
        if words.is_empty() {
            words = self
                .last
                .iter()
                .rev()
                .take(3)
                .rev()
                .map(String::as_str)
                .collect();
        }
        words.join("\n")
    }
}
