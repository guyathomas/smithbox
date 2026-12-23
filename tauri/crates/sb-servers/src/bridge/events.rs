//! Server-sent events, as far as messages come in them.

/// Takes a stream apart, wherever it was cut.
#[derive(Default)]
pub struct Events {
    /// The line that isn't complete yet.
    line: Vec<u8>,
    data: Vec<u8>,
}

impl Events {
    /// Gives the data of each event that is complete now. Those without any only keep the connection open.
    pub fn read(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut events = Vec::new();
        for byte in bytes {
            if *byte != b'\n' {
                self.line.push(*byte);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            if line.is_empty() {
                let data = std::mem::take(&mut self.data);
                if !data.is_empty() {
                    events.push(data);
                }
            } else if let Some(data) = line.strip_prefix(b"data:") {
                if !self.data.is_empty() {
                    self.data.push(b'\n');
                }
                self.data.extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_in_any_pieces() {
        let stream =
            "id: 1\ndata:\n\n: ping\n\nevent: message\r\ndata: {\"a\":\"\u{e4}\"}\r\n\r\ndata:{\ndata: }\n\ndata: cut";
        for size in [1, 2, 7, 1000] {
            let mut events = Events::default();
            let found: Vec<_> = stream.as_bytes().chunks(size).flat_map(|piece| events.read(piece)).collect();
            assert_eq!(found, ["{\"a\":\"\u{e4}\"}".as_bytes(), b"{\n}"]);
        }
    }
}
