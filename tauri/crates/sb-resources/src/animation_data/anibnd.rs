//! The binders that animations are in.

use std::borrow::Cow;

use sb_containers::{BinderFileHeader, Bnd3Reader, Bnd4Reader, ReadOptions};
use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;
use sb_io::Result;

/// The ID of the skeleton in an anibnd.
const SKELETON: i32 = 1_000_000;
/// The same in those with a version marker, which have their files elsewhere.
const SKELETON_SPLIT: i32 = 4_000_000;
/// The ID of the type compendium in an anibnd, which its other Havok files refer to.
pub const COMPENDIUM_ID: i32 = 7_000_000;
/// What later games add to the ID of an animation to get that of its file.
pub(super) const FIRST_ANIMATION: i32 = 1_000_000_000;
const LAST_LEGACY_ANIMATION: i32 = 999_999;

/// Whether the clips of a game can be read. Dark Souls II animates through Morpheme networks rather than hkx clips.
pub fn is_supported_game(game: ProjectType) -> bool {
    !matches!(game, ProjectType::DS2 | ProjectType::DS2S | ProjectType::Undefined)
}

/// Whether a game has BND3 binders, and in them the plain IDs of its animations.
pub fn uses_legacy_binders(game: ProjectType) -> bool {
    matches!(game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R)
}

/// A binder of any game, which hands out its files one by one.
#[derive(Debug)]
pub enum GameBinder {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
}

impl GameBinder {
    /// The data can be inside a DCX.
    pub fn open(game: ProjectType, data: Vec<u8>, options: &ReadOptions) -> Result<Self> {
        if uses_legacy_binders(game) {
            Ok(Self::Bnd3(Bnd3Reader::new(data, options)?))
        } else {
            Ok(Self::Bnd4(Bnd4Reader::new(data, options)?))
        }
    }

    pub fn files(&self) -> &[BinderFileHeader] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
        }
    }

    pub fn read_file(&self, file: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        match self {
            Self::Bnd3(binder) => binder.read_file(file),
            Self::Bnd4(binder) => binder.read_file(file),
        }
    }

    /// The first file with an ID.
    pub fn file(&self, id: i32) -> Option<&BinderFileHeader> {
        self.files().iter().find(|file| file.id == id)
    }

    /// Whether any of the files is a clip, without reading them. See [`is_animation_file`].
    pub fn has_animations(&self, game: ProjectType) -> bool {
        self.files().iter().any(|file| is_animation_file(game, file.id, file_name(file)))
    }

    /// The anibnd of a model in the container of an object or asset. See [`find_nested_anibnd`].
    pub fn nested_anibnd(&self, model: &str) -> Option<&BinderFileHeader> {
        let files = self.files();
        find_nested_anibnd(files.iter().map(file_name), model).map(|index| &files[index])
    }
}

/// The name of a file in a binder. Empty if the binder has none.
pub(super) fn file_name(file: &BinderFileHeader) -> &str {
    file.name.as_deref().unwrap_or_default()
}

/// Which of a container's files is the anibnd of a model. A container with several models has one for each
/// (`AEG001_420`, `AEG001_420_1`), so the one named after the model wins over the first.
pub fn find_nested_anibnd<'a>(files: impl IntoIterator<Item = &'a str>, model: &str) -> Option<usize> {
    let mut first = None;
    for (index, file) in files.into_iter().enumerate() {
        let name = base_name(file);
        if to_lower_invariant(name).contains(".anibnd") {
            if same_name(stem(name), model) {
                return Some(index);
            }
            first = first.or(Some(index));
        }
    }
    first
}

/// Whether a file of an anibnd is a clip, by its ID and name.
pub fn is_animation_file(game: ProjectType, id: i32, name: &str) -> bool {
    let is_id =
        if uses_legacy_binders(game) { (0..=LAST_LEGACY_ANIMATION).contains(&id) } else { id >= FIRST_ANIMATION };
    is_id && to_lower_invariant(base_name(name)).contains(".hkx")
}

/// The ID of the skeleton in an anibnd with these files.
pub fn skeleton_id(ids: impl IntoIterator<Item = i32>) -> i32 {
    if ids.into_iter().any(|id| id == SKELETON_SPLIT) {
        SKELETON_SPLIT
    } else {
        SKELETON
    }
}

/// The name without its folders. Binders have Windows paths.
pub(super) fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// The name up to its first dot.
pub(super) fn stem(name: &str) -> &str {
    name.split('.').next().unwrap_or_default()
}

pub(super) fn same_name(a: &str, b: &str) -> bool {
    to_lower_invariant(a) == to_lower_invariant(b)
}
