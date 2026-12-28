//! ProjectReleaseBuilder.cs. The first matching exclusion supplies the reason shown in the list.
use sb_io::encoding::to_lower_invariant;
use serde::Serialize;
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq)]
pub(super) enum Reason {
    None,
    HiddenData,
    Backup,
    UnpackedFolder,
    SerializedCopy,
    Archive,
    SystemFile,
    ProjectFile,
    UserPattern,
    Link,
}

pub(super) struct Pattern {
    text: String,
    relative: bool,
    folders: bool,
    tokens: Vec<Token>,
}

enum Token {
    Literal(u16),
    One,
    Star,
    Recursive,
}

const SLASH: u16 = b'/' as u16;

impl Pattern {
    pub fn compile(lines: &[String]) -> Vec<Self> {
        lines.iter().map(|s| s.trim()).filter(|s| !s.is_empty() && !s.starts_with('#')).map(Self::new).collect()
    }

    fn new(text: &str) -> Self {
        let normal = to_lower_invariant(text).replace('\\', "/");
        let mut source = normal.trim_matches('/').encode_utf16().peekable();
        let mut tokens = Vec::new();
        while let Some(c) = source.next() {
            tokens.push(match c {
                63 => Token::One,
                42 if source.next_if_eq(&42).is_some() => {
                    // C# emits .*/? for **/ so the slash is optional, even at the top level.
                    source.next_if_eq(&SLASH);
                    Token::Recursive
                }
                42 => Token::Star,
                _ => Token::Literal(c),
            });
        }
        Self {
            text: text.into(),
            relative: normal.trim_end_matches('/').contains('/'),
            folders: normal.ends_with('/'),
            tokens,
        }
    }

    // Work on UTF-16 units as .NET Regex does. Keep only the reachable prefixes of the name for
    // each token. Repeated '**' cannot trigger recursive backtracking.
    fn matches(&self, input: &[u16]) -> bool {
        let mut seen = vec![false; input.len() + 1];
        seen[0] = true;
        for token in &self.tokens {
            match token {
                Token::Star | Token::Recursive => {
                    let recursive = matches!(token, Token::Recursive);
                    for (i, &c) in input.iter().enumerate() {
                        if seen[i] && (recursive || c != SLASH) {
                            seen[i + 1] = true;
                        }
                    }
                }
                Token::One | Token::Literal(_) => {
                    for (i, &c) in input.iter().enumerate().rev() {
                        seen[i + 1] = seen[i]
                            && match token {
                                Token::Literal(wanted) => c == *wanted,
                                _ => c != SLASH,
                            };
                    }
                    seen[0] = false;
                }
            }
        }
        seen[input.len()]
    }
}

pub(super) fn user(patterns: &[Pattern], relative: &str, folder: bool) -> (Reason, String) {
    if !patterns.is_empty() {
        let path: Vec<_> = to_lower_invariant(relative).encode_utf16().collect();
        let name = path.rsplit(|&c| c == SLASH).next().unwrap_or_default();
        for pattern in patterns {
            if (folder || !pattern.folders) && pattern.matches(if pattern.relative { &path } else { name }) {
                return (Reason::UserPattern, pattern.text.clone());
            }
        }
    }
    (Reason::None, String::new())
}

pub(super) fn manifest(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".xml") else { return false };
    ["_witchy-", "_yabber-"].iter().any(|s| stem.starts_with(s) && stem.len() > s.len())
}

pub(super) fn unpacked(mut name: String, siblings: &HashSet<String>) -> bool {
    for _ in 0..3 {
        let Some(dash) = name.rfind('-').filter(|d| *d > 0) else { break };
        name.replace_range(dash..=dash, ".");
        if siblings.contains(&name) {
            return true;
        }
    }
    false
}

fn copy(name: &str, siblings: &HashSet<String>) -> bool {
    let Some((stem, "xml" | "json" | "js" | "py" | "csv" | "yaml" | "yml")) = name.rsplit_once('.') else {
        return false;
    };
    if siblings.contains(stem) {
        return true;
    }
    let source = stem.strip_suffix(".dcx").unwrap_or(stem);
    matches!(
        source.rsplit_once('.'),
        Some((
            _,
            "fmg"
                | "param"
                | "gparam"
                | "matbin"
                | "mtd"
                | "fxr"
                | "luagnl"
                | "luainfo"
                | "mqb"
                | "msb"
                | "tae"
                | "dbsub"
                | "paramdef"
                | "btab"
                | "btl"
                | "anc"
                | "buddy"
        ))
    )
}

/// Names of files in this folder have already been folded for the sibling check.
pub(super) fn file(name: &str, at_root: bool, siblings: &HashSet<String>) -> Reason {
    if name.starts_with('.') {
        return Reason::HiddenData;
    }
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("bak" | "prev" | "temp" | "tmp" | "old" | "backup" | "partial") => Reason::Backup,
        Some("zip" | "7z" | "rar") => Reason::Archive,
        Some("log") => Reason::SystemFile,
        _ if matches!(name, "thumbs.db" | "desktop.ini") => Reason::SystemFile,
        _ if manifest(name) => Reason::UnpackedFolder,
        _ if copy(name, siblings) => Reason::SerializedCopy,
        _ if at_root && name == "project.json" => Reason::ProjectFile,
        _ => Reason::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_separators_select_paths_and_directories_and_keep_the_displayed_rule() {
        let rules = Pattern::compile(&[r"private\*.txt".into(), r"draft\".into()]);
        assert_eq!(user(&rules, "Private/report.txt", false), (Reason::UserPattern, r"private\*.txt".into()));
        assert_eq!(user(&rules, "elsewhere/report.txt", false).0, Reason::None);
        assert_eq!(user(&rules, "private/nested/report.txt", false).0, Reason::None);
        assert_eq!(user(&rules, "notes/draft", true), (Reason::UserPattern, r"draft\".into()));
        assert_eq!(user(&rules, "notes/draft", false).0, Reason::None);
    }

    #[test]
    fn stars_differ_at_subfolders_and_can_match_empty_text() {
        for (source, name, expected) in [
            ("bin/*/one", "bin/a/one", true),
            ("bin/*/one", "bin/a/b/one", false),
            ("bin/**/one", "bin/one", true),
            ("/bin/**/one", "bin/a/b/one", true),
            ("*.md", "one/two/THREE.md", true),
            ("?.md", "test/🗝.md", false),
            ("??.md", "test/🗝.md", true),
            ("*.md", "README.txt", false),
            ("data/", "data", false),
            ("A[1]*", "a[1]", true),
        ] {
            let reason = user(&[Pattern::new(source)], name, false).0;
            assert_eq!(reason == Reason::UserPattern, expected, "{source}, {name}");
        }
    }
}
