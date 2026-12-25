//! Images to show in place of those that the game puts into its movies itself (`MovieConfiguration.cs`). The movies stay as they
//! are. The project keeps them in `.smithbox/Project/Scaleform Configuration.json`.

use sb_contract::{AppError, Part, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::settings::json;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::images::stem;
use crate::bank::Reader;
use crate::edit::TextureViews;

/// In the project's folder.
pub const FILE: &str = ".smithbox/Project/Scaleform Configuration.json";

#[derive(Debug, Clone, Default)]
pub struct MovieConfiguration {
    entries: Vec<Substitute>,
    /// Goes up with each change.
    version: u32,
}

impl Part for MovieConfiguration {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MovieSubstitute")]
pub struct Substitute {
    /// The name of an image without its extensions. `*` stands for any characters.
    pub placeholder: String,
    /// The image to show.
    pub substitute: String,
}

/// The file.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Data {
    version: i32,
    placeholders: Vec<Entry>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Entry {
    placeholder: String,
    substitute: String,
}

fn path() -> Result<VfsPath> {
    VfsPath::new(FILE)
}

impl MovieConfiguration {
    /// A file that can't be read is in the log, and has none.
    pub(super) fn read(reader: &Reader) -> Self {
        let read = || -> Result<Option<Data>> {
            let Some(data) = reader.files.project().try_read(&path()?)? else { return Ok(None) };
            json::from_str(&json::decode(&data))
        };
        let data = read().unwrap_or_else(|error| {
            tracing::error!("{} {error}", reader.words.format("TEXVIEW_ScaleformConfig_Log_Load_Failed", &[&FILE]));
            None
        });
        let entries = data.unwrap_or_default().placeholders.into_iter();
        let entries = entries.filter(|entry| !entry.placeholder.trim().is_empty());
        let entry = |Entry { placeholder, substitute }| Substitute { placeholder, substitute };
        Self::new(entries.map(entry).collect())
    }

    pub fn new(entries: Vec<Substitute>) -> Self {
        Self { entries, version: 0 }
    }

    pub fn entries(&self) -> &[Substitute] {
        &self.entries
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    /// The image to show in place of another. A name without `*` goes before a pattern, and of those the one with the most other
    /// characters.
    pub fn substitute(&self, file_name: &str) -> Option<&str> {
        let name = stem(file_name);
        let is_pattern = |entry: &&Substitute| entry.placeholder.contains('*');
        let mut exact = self.entries.iter().filter(|entry| !is_pattern(entry));
        if let Some(entry) = exact.find(|entry| stem(&entry.placeholder) == name) {
            return Some(&entry.substitute);
        }
        let mut patterns: Vec<_> = self.entries.iter().filter(is_pattern).collect();
        let literals = |entry: &&Substitute| entry.placeholder.encode_utf16().filter(|c| *c != u16::from(b'*')).count();
        patterns.sort_by_key(|entry| std::cmp::Reverse(literals(entry)));
        patterns.into_iter().find(|entry| fits(&stem(&entry.placeholder), &name)).map(|entry| entry.substitute.as_str())
    }

    /// Sets the image for a placeholder, which can have one already. Written at once.
    pub fn set(project: &mut Project, placeholder: &str, substitute: &str) -> Result<()> {
        let (placeholder, substitute) = (placeholder.trim(), substitute.trim().to_owned());
        if placeholder.is_empty() {
            return Err(AppError::invalid("There is no placeholder"));
        }
        let mut entries = project.parts.get::<Self>()?.entries.clone();
        let known = placeholder.to_lowercase();
        match entries.iter_mut().find(|entry| entry.placeholder.to_lowercase() == known) {
            Some(entry) => entry.substitute = substitute,
            None => entries.push(Substitute { placeholder: placeholder.to_owned(), substitute }),
        }
        Self::write(project, entries)
    }

    /// Nothing happens when there is no such placeholder.
    pub fn remove(project: &mut Project, placeholder: &str) -> Result<()> {
        let mut entries = project.parts.get::<Self>()?.entries.clone();
        let Some(index) = entries.iter().position(|entry| entry.placeholder == placeholder) else { return Ok(()) };
        entries.remove(index);
        Self::write(project, entries)
    }

    /// If that fails they are as before.
    fn write(project: &mut Project, entries: Vec<Substitute>) -> Result<()> {
        let words = project.shared.get::<Localization>();
        let written =
            entries.iter().cloned().map(|Substitute { placeholder, substitute }| Entry { placeholder, substitute });
        let data = json::to_string(&Data { version: 1, placeholders: written.collect() }, json::Encoder::Default)?;
        let files = &project.parts.get::<ProjectModel>()?.files;
        files.write(&path()?, data.as_bytes(), &WriteOptions::NO_COPIES).map_err(|error: AppError| {
            let message = words.format("TEXVIEW_ScaleformConfig_Log_Save_Failed", &[&FILE]);
            AppError { message, ..error.clone().with_details(error.message) }
        })?;
        let config = project.parts.get_mut::<Self>()?;
        config.entries = entries;
        config.version += 1;
        TextureViews::refresh(project);
        Ok(())
    }
}

/// Whether a name fits a pattern, in which `*` stands for any characters.
fn fits(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    let Some(last) = parts.next_back() else { return rest.is_empty() };
    for part in parts {
        // The first place is always as good as a later one
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn stars_stand_for_anything() {
        let cases = [("a*c", "abc", true), ("a*c", "ac", true), ("a*c", "acb", false), ("*", "", true)];
        let more = [("a*b*c", "aXbYbZc", true), ("ab*ba", "aba", false), ("*_l*", "x_low", true), ("a", "ab", false)];
        for (pattern, name, expected) in cases.into_iter().chain(more) {
            assert_eq!(fits(pattern, name), expected, "{pattern} {name}");
        }
    }
}
