//! A LOADLIST is Shift-JIS text. Empty lines, spacing before comments and the padding of its
//! original file are part of the format. Commenting a device path disables an entry.
use sb_io::encoding::{decode_shift_jis, encode_shift_jis};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadList {
    pub lines: Vec<Line>,
    newline: &'static str,
    trailing: bool,
    text_len: usize,
    padding: usize,
    original: std::sync::Arc<[u8]>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub path: String,
    pub separator: String,
    pub comment: String,
}

impl LoadList {
    pub fn read(bytes: &[u8]) -> Self {
        let text_len = bytes.iter().rposition(|&c| c != 0).map_or(0, |i| i + 1);
        let text = decode_shift_jis(&bytes[..text_len]);
        let newline = if !text.contains("\r\n") && text.contains('\n') { "\n" } else { "\r\n" };
        let mut list = Self {
            lines: Vec::new(),
            newline,
            trailing: false,
            text_len,
            padding: bytes.len() - text_len,
            original: bytes.into(),
        };
        list.raw(&text);
        list
    }

    /// Raw editing keeps the original file's line ending and padding rule.
    pub fn raw(&mut self, text: &str) {
        self.trailing = text.ends_with('\n');
        let body = text.strip_suffix('\n').unwrap_or(text);
        self.lines = body.split('\n').map(|line| Line::parse(line.strip_suffix('\r').unwrap_or(line))).collect();
    }

    pub fn text(&self, newline: &str) -> String {
        let mut text = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            text.push_str(&line.path);
            text.push_str(&line.separator);
            text.push_str(&line.comment);
            if self.trailing || i + 1 < self.lines.len() {
                text.push_str(newline)
            }
        }
        text
    }

    /// Prefer the most common device in file order, as in the C# editor.
    pub fn default_path(&self) -> String {
        let mut devices = indexmap::IndexMap::new();
        for line in &self.lines {
            if let Some(end) = line.path.find(":/") {
                *devices.entry(&line.path[..end + 2]).or_insert(0usize) += 1;
            }
        }
        match devices.into_iter().rev().max_by_key(|&(_, n)| n).map(|(d, _)| d) {
            Some("map:/") => "map:/MapStudio/".to_owned(),
            Some(device) => device.to_owned(),
            None => "other:/".to_owned(),
        }
    }

    pub fn write(&self) -> Vec<u8> {
        // CP932 has duplicate encodings. Preserve an untouched file, including mixed line endings.
        let source = decode_shift_jis(&self.original[..self.text_len]);
        if self.text("\n") == source.replace("\r\n", "\n") {
            return self.original.to_vec();
        }
        self.encode_lines()
    }

    /// Match the original editor's encoding and padding when writing changed lines.
    pub(super) fn encode_lines(&self) -> Vec<u8> {
        let mut bytes = encode_shift_jis(&self.text(self.newline));
        if self.padding > 0 {
            let padding = if self.text_len == bytes.len() { self.padding } else { (16 - bytes.len() % 16) % 16 };
            bytes.resize(bytes.len() + padding, 0);
        }
        bytes
    }
}

impl Line {
    pub fn parse(text: &str) -> Self {
        let (before, comment) = text.split_at(text.find('#').unwrap_or(text.len()));
        let path = before.trim_end();
        Self { path: path.into(), separator: before[path.len()..].into(), comment: comment.into() }
    }

    pub fn disabled_path(&self) -> Option<&str> {
        if !self.path.is_empty() {
            return None;
        }
        let comment = self.comment.strip_prefix('#')?;
        let (device, rest) = comment.split_once(":/")?;
        if device.is_empty() || !device.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return None;
        }
        let n = rest.find(|c: char| c.is_whitespace() || c == '#').unwrap_or(rest.len());
        (n > 0).then(|| &comment[..device.len() + 2 + n])
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled {
            if let Some(path) = self.disabled_path() {
                let rest = &self.comment[1 + path.len()..];
                let comment = rest.trim_start();
                self.path = path.to_owned();
                self.separator = rest[..rest.len() - comment.len()].to_owned();
                self.comment = comment.to_owned();
            }
        } else if !self.path.is_empty() {
            self.comment = format!("#{}{}{}", self.path, self.separator, self.comment);
            self.path.clear();
            self.separator.clear();
        }
    }
    pub fn set_comment(&mut self, text: &str) {
        self.comment = if text.is_empty() || text.starts_with('#') { text.to_owned() } else { format!("#{text}") };
        if self.comment.is_empty() {
            self.separator.clear()
        } else if !self.path.is_empty() && self.separator.is_empty() {
            self.separator = " ".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loadlist_keeps_comments_newlines_padding_and_device_paths() {
        let mut bytes = encode_shift_jis("map:/m10.msb   #城\r\n#dev_2:/a/b\t#町\r\n# note\r\n\r\n");
        bytes.extend([0; 7]);
        let mut list = LoadList::read(&bytes);
        assert_eq!(list.write(), bytes);
        assert_eq!(list.lines[1].disabled_path(), Some("dev_2:/a/b"));
        assert_eq!(list.lines[2].disabled_path(), None);
        list.lines[1].set_enabled(true);
        assert_eq!(list.lines[1], Line::parse("dev_2:/a/b\t#町"));
        assert_eq!(list.write().len() % 16, 0);
        list.lines[1].set_enabled(false);
        assert_eq!(list.write(), bytes);
        list.lines[0].set_comment("門");
        assert_eq!(list.lines[0].separator, "   ");
        assert_eq!(list.write().len(), bytes.len());
        list.raw("a\nb\n");
        assert_eq!(list.write(), b"a\r\nb\r\n\0\0\0\0\0\0\0\0\0\0");
    }

    #[test]
    fn unchanged_irregular_files_remain_identical() {
        for bytes in [&b""[..], b"x\n\ny", b"x\r\ny\nz\n", b"\0\0", b"#  hello", b"\x81"] {
            assert_eq!(LoadList::read(bytes).write(), bytes)
        }
    }
}
