//! The colours of the interface (`UI.cs`): Interface.json, or one of the themes in the assets.

use std::fs;
use std::path::PathBuf;

use indexmap::IndexMap;
use sb_contract::{AppError, Result, Shared};

use super::json::{from_node, to_node, to_string, Encoder, Node, Object};
use super::{colors, files, Assets, Localization, Vector4};

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Empty for the user's own colours, which are in Interface.json.
    pub name: String,
    colors: IndexMap<&'static str, [f32; 4]>,
}

impl Default for Theme {
    fn default() -> Self {
        Self { name: String::new(), colors: colors::DEFAULTS.iter().copied().collect() }
    }
}

impl Theme {
    /// Red, green, blue and opacity from 0 to 1. `name` is the C# member, such as `ImGui_MainBg`.
    pub fn color(&self, name: &str) -> Option<[f32; 4]> {
        self.colors.get(name).copied()
    }

    /// False when there is no such colour.
    pub fn set_color(&mut self, name: &str, color: [f32; 4]) -> bool {
        self.colors.get_mut(name).map(|old| *old = color).is_some()
    }

    pub fn colors(&self) -> impl Iterator<Item = (&'static str, [f32; 4])> + '_ {
        self.colors.iter().map(|(name, color)| (*name, *color))
    }

    /// The themes that can be selected.
    pub fn names() -> Vec<String> {
        let files = fs::read_dir(folder()).into_iter().flatten().flatten().map(|entry| entry.path());
        let names = files.filter(|path| path.is_file()).filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()));
        let mut names: Vec<String> = names.collect();
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    /// Numbers JSON can't hold are left out.
    pub(super) fn to_object(&self) -> Object {
        let finite = self.colors.iter().filter(|(_, color)| color.iter().all(|part| part.is_finite()));
        let nodes = finite.filter_map(|(name, [x, y, z, w])| {
            Some(((*name).to_owned(), to_node(&Vector4 { x: *x, y: *y, z: *z, w: *w }).ok()?))
        });
        nodes.collect()
    }

    /// Reads a file over the defaults. A colour that can't be read keeps its default and is reported.
    pub(super) fn from_object(name: &str, object: &Object) -> (Self, Vec<(String, AppError)>) {
        let mut theme = Self { name: name.to_owned(), ..Self::default() };
        let mut problems = Vec::new();
        for (key, node) in object.iter().filter(|(_, node)| **node != Node::Null) {
            if let Some(color) = theme.colors.get_mut(key.as_str()) {
                match from_node::<Vector4>(node) {
                    Ok(Vector4 { x, y, z, w }) => *color = [x, y, z, w],
                    Err(error) => problems.push((key.clone(), error)),
                }
            }
        }
        (theme, problems)
    }

    /// A file from before the shared vanilla colours keeps those it had: the Map Editor's, or else the ones every other
    /// editor used.
    pub(super) fn migrate(&mut self, file: &Object) {
        for (new, map_editor, others) in [
            ("ImGui_Vanilla_Modified_Text", "ImGui_MapEditor_VanillaModified_Text", "ImGui_PrimaryChanged_Text"),
            ("ImGui_Vanilla_Added_Text", "ImGui_MapEditor_VanillaAdded_Text", "ImGui_AuxAdded_Text"),
        ] {
            if !file.contains_key(new) {
                let old = if file.contains_key(map_editor) { map_editor } else { others };
                self.colors[new] = self.colors[old];
            }
        }
    }
}

fn folder() -> PathBuf {
    Assets::path("Themes")
}

pub(super) fn file(name: &str) -> PathBuf {
    folder().join(format!("{name}.json"))
}

/// Shows a theme and makes it the selected one; "" is the user's own colours. Reads files, so call it in a task, and send
/// `settings-changed` afterwards.
pub fn select_theme(shared: &Shared, name: &str) {
    files::select_theme(shared, name);
}

/// Writes the current colours as a theme. `Conflict` when there is one of that name and `overwrite` is false.
pub fn export_theme(shared: &Shared, name: &str, overwrite: bool) -> Result<()> {
    let localization = shared.get::<Localization>();
    // `FilePathUtils.IsValidFileName` on Windows
    let forbidden = |c: char| !(' '..='\u{7f}').contains(&c) || "\"<>|:*?\\/".contains(c);
    if name.trim_matches(['.', ' ']).is_empty() || name.contains(forbidden) {
        return Err(AppError::invalid(localization.get("INTERFACE_Theme_Invalid_Filename")));
    }
    let file = file(name);
    if file.exists() && !overwrite {
        return Err(AppError::conflict(localization.get("INTERFACE_Theme_Already_Exists")));
    }
    let text = to_string(&shared.get::<Theme>().to_object(), Encoder::Default)?;
    files::write_file(&file, text.as_bytes())
}
