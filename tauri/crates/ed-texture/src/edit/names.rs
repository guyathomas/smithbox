use std::collections::HashSet;

use sb_assets::tpf::{Platform, TexType};
use sb_assets::Tpf;
use sb_settings::Localization;

use crate::bank::Container;

/// The name of a file in a binder as its folder, its stem up to the first dot, and its extensions:
/// `N:\GR\c2010_h.tpf` is `N:\GR\`, `c2010_h` and `.tpf`.
pub fn split_name(name: &str) -> (&str, &str, &str) {
    let (folder, file) = name.split_at(name.rfind(['\\', '/']).map_or(0, |slash| slash + 1));
    let (stem, extensions) = file.split_at(file.find('.').unwrap_or(file.len()));
    (folder, stem, extensions)
}

/// The key of the text that says why a TPF or container can't have a name, whatever others there are.
pub(crate) fn stem_problem(stem: &str) -> Option<&'static str> {
    if stem.trim().is_empty() {
        return Some("TEXVIEW_TpfCommands_Name_Empty");
    }
    let is_bad = |c: char| c < ' ' || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '.');
    stem.contains(is_bad).then_some("TEXVIEW_TpfCommands_Name_Invalid")
}

/// Why a TPF of a container can't have a name, for the user. `except` is the one that gets it, if it is in there.
pub(super) fn tpf_name_problem(
    words: &Localization,
    container: &Container,
    stem: &str,
    except: Option<u32>,
) -> Option<String> {
    if let Some(key) = stem_problem(stem) {
        return Some(words.get(key).to_owned());
    }
    is_taken(container, stem, except).then(|| words.format("TEXVIEW_TpfCommands_Name_Taken", &[&stem]))
}

fn is_taken(container: &Container, stem: &str, except: Option<u32>) -> bool {
    let mut others = container.files().iter().filter(|file| Some(file.id) != except);
    others.any(|file| same_name(split_name(&file.name).1, stem))
}

/// The stem, or else the first of `stem_1`, `stem_2` and so on that no file of the container has.
pub(super) fn unique_stem(container: &Container, stem: &str) -> String {
    unique(stem, |name| is_taken(container, name, None))
}

/// Names for new textures of a TPF. Those it gave count as used.
pub(crate) struct TextureNames(HashSet<String>);

impl TextureNames {
    pub fn new(tpf: &Tpf) -> Self {
        Self(tpf.textures.iter().map(|texture| key(&texture.name)).collect())
    }

    /// The name itself if it is free, or else with a number.
    pub fn take(&mut self, name: &str) -> String {
        let name = unique(name, |name| self.0.contains(&key(name)));
        self.0.insert(key(&name));
        name
    }
}

fn unique(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let numbered = (1..).map(|number: u32| format!("{name}_{number}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    names.find(|name| !is_taken(name)).unwrap_or_default()
}

/// Names count as the same whatever their case, as in the C# program and in the games.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    key(a) == key(b)
}

fn key(name: &str) -> String {
    sb_io::encoding::to_lower_invariant(name)
}

/// As the C# program names it.
pub(crate) fn platform_name(platform: Platform) -> String {
    match platform {
        Platform::Pc => "PC",
        Platform::Xbox360 => "Xbox360",
        Platform::Ps3 => "PS3",
        Platform::Ps4 => "PS4",
        Platform::Xbone => "Xbone",
        Platform::Ps5 => "PS5",
        Platform::NintendoSwitch2 => "NintendoSwitch2",
    }
    .to_owned()
}

pub(crate) fn type_name(kind: TexType) -> &'static str {
    match kind {
        TexType::Texture => "Texture",
        TexType::Cubemap => "Cubemap",
        TexType::Volume => "Volume",
        TexType::TextureArray => "TextureArray",
    }
}
