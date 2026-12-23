use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use sb_contract::{AppError, ErrorCode};
use serde::Deserialize;

use super::VfsPath;

/// Gives the text of a localization key with its `{0}`, `{1}` filled in.
pub type Text = Arc<dyn Fn(&str, &[&str]) -> String + Send + Sync>;

/// The English texts of this package. Other keys give the key and its arguments.
pub fn english() -> Text {
    Arc::new(|key, args| {
        static TEXTS: OnceLock<HashMap<String, String>> = OnceLock::new();
        let texts = TEXTS.get_or_init(|| {
            let file = include_str!("../../../../assets/Localization/English/core-vfs.json");
            let file: File = serde_json::from_str(file).expect("core-vfs.json is checked by a test");
            file.entries.into_iter().map(|entry| (entry.key, entry.text)).collect()
        });
        let Some(text) = texts.get(key) else { return format!("{key} {}", args.join(" ")).trim_end().to_owned() };
        // The text is split at its placeholders, so that a "{1}" in a file name stays
        let mut result = String::new();
        for (i, part) in text.split('{').enumerate() {
            let argument = part.split_once('}').and_then(|(n, rest)| Some((args.get(n.parse::<usize>().ok()?)?, rest)));
            match argument {
                Some((argument, rest)) if i > 0 => result.extend([argument, rest]),
                _ => result.push_str(part),
            }
        }
        result
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    key: String,
    text: String,
}

/// Something that didn't stop the project from opening, for the log.
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    /// For the user, in their language.
    pub message: String,
    pub error: Option<AppError>,
}

/// Says in the user's language which file an error is about. The key's text gets the file and the reason.
pub(super) fn explain(text: &Text, key: &str, file: &str, error: impl Into<AppError>) -> AppError {
    let mut error = error.into().with_details(file);
    error.message = text(key, &[file, &error.message]);
    error
}

pub(super) fn missing(text: &Text, path: &VfsPath) -> AppError {
    AppError::new(ErrorCode::Io, text("VFS_File_Missing", &[path.as_str()])).with_details(path.as_str())
}
