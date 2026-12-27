//! `worldloadlistlist` and `ingamestay`, which name the files that are loaded with the world or stay loaded: text, one
//! `device:/path` a line, and comments after `#` (`LoadList.cs`).

use sb_io::encoding::{decode_shift_jis, encode_shift_jis};

use super::store::ListFile;

/// Some games fill the end with zeros up to a multiple of this.
const ALIGNMENT: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadList {
    pub lines: Vec<LoadListLine>,
    is_windows: bool,
    /// Whether the last line ends as well.
    has_last_end: bool,
    padding: Option<Padding>,
}

/// The zeros at the end, which aren't in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Padding {
    /// Of the text that it came after.
    text: usize,
    count: usize,
}

impl LoadList {
    /// Text of the same length as before is filled up as it was, so that an unchanged file stays the same.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut data = encode_shift_jis(&self.text());
        if let Some(Padding { text, count }) = self.padding {
            let filled = if data.len() == text { text + count } else { data.len().next_multiple_of(ALIGNMENT) };
            data.resize(filled, 0);
        }
        data
    }

    pub fn from_bytes(data: &[u8]) -> Self {
        let text = data.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
        let count = data.len() - text;
        let padding = (count > 0).then_some(Padding { text, count });
        Self { padding, ..Self::parse(&decode_shift_jis(&data[..text])) }
    }

    pub fn parse(text: &str) -> Self {
        let is_windows = text.contains("\r\n") || !text.contains('\n');
        let mut lines: Vec<_> = text.split('\n').collect();
        let has_last_end = lines.len() > 1 && lines.last() == Some(&"");
        if has_last_end {
            lines.pop();
        }
        let line = |line: &str| {
            let line = if is_windows { line.strip_suffix('\r').unwrap_or(line) } else { line };
            LoadListLine::parse(line)
        };
        Self { lines: lines.into_iter().map(line).collect(), is_windows, has_last_end, padding: None }
    }

    pub fn text(&self) -> String {
        self.joined(if self.is_windows { "\r\n" } else { "\n" })
    }

    /// For the page: its lines end with `\n`.
    pub fn plain_text(&self) -> String {
        self.joined("\n")
    }

    /// Another text, as the page has it, for the same file.
    pub fn set_plain_text(&mut self, text: &str) {
        *self = Self { is_windows: self.is_windows, padding: self.padding, ..Self::parse(text) };
    }

    fn joined(&self, end: &str) -> String {
        let lines: Vec<_> = self.lines.iter().map(LoadListLine::text).collect();
        lines.join(end) + if self.has_last_end { end } else { "" }
    }

    /// How a new path begins: like most in the file.
    pub fn default_path(&self) -> String {
        let device = |line: &LoadListLine| line.path.find(":/").map(|at| line.path[..at + 2].to_owned());
        let mut counts: Vec<(String, usize)> = Vec::new();
        for device in self.lines.iter().filter_map(device) {
            match counts.iter_mut().find(|(known, _)| *known == device) {
                Some((_, count)) => *count += 1,
                None => counts.push((device, 1)),
            }
        }
        // The first of those that are there equally often
        let most = counts.into_iter().rev().max_by_key(|(_, count)| *count).map(|(device, _)| device);
        match most.as_deref() {
            Some("map:/") => "map:/MapStudio/".to_owned(),
            Some(device) => device.to_owned(),
            None => "other:/".to_owned(),
        }
    }
}

impl ListFile for LoadList {
    const TEXTS: &'static str = "MAP_Load_List";

    fn read(_: &str, data: &[u8]) -> sb_io::Result<Self> {
        Ok(Self::from_bytes(data))
    }

    fn write(&self) -> sb_io::Result<Vec<u8>> {
        Ok(self.to_bytes())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadListLine {
    pub path: String,
    /// The blanks between the path and the comment.
    pub separator: String,
    /// With its `#`.
    pub comment: String,
}

impl LoadListLine {
    pub fn parse(line: &str) -> Self {
        let (before, comment) = line.split_at(line.find('#').unwrap_or(line.len()));
        let path = before.trim_end();
        Self { path: path.to_owned(), separator: before[path.len()..].to_owned(), comment: comment.to_owned() }
    }

    pub fn text(&self) -> String {
        format!("{}{}{}", self.path, self.separator, self.comment)
    }

    pub fn is_blank(&self) -> bool {
        self.path.is_empty() && self.comment.is_empty() && self.separator.trim().is_empty()
    }

    /// The path of an entry that is a comment now: `#device:/path`, without a blank in it. The rest comes after it.
    pub fn disabled(&self) -> Option<(&str, &str)> {
        let entry = self.comment.strip_prefix('#').filter(|_| self.path.is_empty())?;
        let end = entry.find(|c: char| c.is_whitespace() || c == '#').unwrap_or(entry.len());
        let (path, rest) = entry.split_at(end);
        let (device, file) = path.split_once(":/")?;
        let is_device = !device.is_empty() && device.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        (is_device && !file.is_empty()).then_some((path, rest))
    }

    pub fn set_enabled(&mut self, is_enabled: bool) {
        if is_enabled {
            if let Some((path, rest)) = self.disabled() {
                let comment = rest.trim_start();
                let separator = &rest[..rest.len() - comment.len()];
                *self = Self { path: path.to_owned(), separator: separator.to_owned(), comment: comment.to_owned() };
            }
        } else if !self.path.is_empty() {
            *self = Self { comment: format!("#{}", self.text()), ..Self::default() };
        }
    }

    /// Without `#`, which begins a comment.
    pub fn set_path(&mut self, path: &str) {
        self.path = path.replace('#', "").trim().to_owned();
        self.separate();
    }

    pub fn set_comment(&mut self, comment: &str) {
        let mark = if comment.is_empty() || comment.starts_with('#') { "" } else { "#" };
        self.comment = format!("{mark}{comment}");
        if self.comment.is_empty() {
            self.separator.clear();
        }
        self.separate();
    }

    fn separate(&mut self) {
        if !self.path.is_empty() && !self.comment.is_empty() && self.separator.is_empty() {
            self.separator = " ".to_owned();
        }
    }
}
