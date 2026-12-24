//! How the games number and name time acts and animations (`TimeActContainerWrapper.cs`).

use sb_contract::ProjectType;
use sb_project::vfs::VfsPath;

use super::Text;

/// The binder ID of animation 0 in the games with version 4 binders.
const FIRST_ANIMATION: i32 = 1_000_000_000;

/// The numbers of digits after the `a` of a time act's name.
const NAME_DIGITS: usize = 3;

/// The tab of the source list that a source is in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS)]
pub enum SourceKind {
    #[default]
    /// Its animations are in anibnds next to the chrbnd.
    Character,
    /// An object or asset. Its animations are in an anibnd inside its binder.
    Asset,
    /// A behbnd of Armored Core VI, whose time act goes with the BHV state machines next to it. Its animation IDs are
    /// action IDs (1, 100, 300, 10000000) without animation files, so they are shown as they are, and the time act can't
    /// be added, copied, renamed or removed.
    Behavior,
}

/// What a source's game and path say about the IDs and names in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceRules {
    pub game: ProjectType,
    pub kind: SourceKind,
}

impl SourceRules {
    pub fn new(game: ProjectType, path: &VfsPath) -> Self {
        let kind = match () {
            () if path.key().contains(".behbnd") => SourceKind::Behavior,
            () if path.relative().trim_start_matches('/').to_ascii_lowercase().starts_with("chr") => {
                SourceKind::Character
            }
            () => SourceKind::Asset,
        };
        Self { game, kind }
    }

    pub fn is_character(self) -> bool {
        self.kind == SourceKind::Character
    }

    pub fn is_behavior(self) -> bool {
        self.kind == SourceKind::Behavior
    }

    /// Demon's Souls and Dark Souls use version 3 binders and shorter IDs.
    pub fn is_early(self) -> bool {
        matches!(self.game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R)
    }

    /// How many animation IDs a category has.
    pub fn category_size(self) -> i64 {
        if self.is_early() {
            10_000
        } else {
            1_000_000
        }
    }

    /// The ID that the file of an animation is stored under. A player character's animations only hold the lower half of
    /// it; the upper half is the category of the time act.
    pub fn full_id(self, category: i32, animation: i64) -> i64 {
        let size = self.category_size();
        if animation >= size {
            animation
        } else {
            i64::from(category) * size + animation
        }
    }

    /// The name of an animation and its file, from its full ID: `a000_003000`.
    pub fn animation_name(self, id: i64) -> String {
        if self.is_behavior() {
            return id.to_string();
        }
        let size = self.category_size();
        let (category, number) = (id / size, id % size);
        if self.is_early() {
            format!("a{}_{}", digits(category, 2), digits(number, 4))
        } else {
            format!("a{}_{}", digits(category, 3), digits(number, 6))
        }
    }

    /// The binder ID of an animation's file, from its full ID.
    pub fn animation_file_id(self, id: i64) -> i32 {
        // IDs that don't fit wrap, as in C#
        if self.is_early() {
            id as i32
        } else {
            FIRST_ANIMATION.wrapping_add(id as i32)
        }
    }

    /// The full animation ID of a file in a binder. `None` for skeletons and other Havok data.
    pub fn animation_of_file(self, file_id: i32, file_name: &str) -> Option<i64> {
        if !contains_ignoring_case(file_name, ".hkx") {
            return None;
        }
        if self.is_early() {
            return (0..=999_999).contains(&file_id).then_some(i64::from(file_id));
        }
        (file_id >= FIRST_ANIMATION).then(|| i64::from(file_id - FIRST_ANIMATION))
    }

    /// How many time act categories the game loads from an anibnd: 999 in most games, so a000 to a998. It passes over the
    /// others, such as the a999 of the game's own c0000, so nothing in them runs. `None` where no limit is known.
    pub fn loaded_categories(self) -> Option<i32> {
        if self.is_behavior() {
            return None;
        }
        // The `TaeSlots` of the games' `GameReadProfile`
        match self.game {
            ProjectType::ER | ProjectType::NR | ProjectType::AC6 | ProjectType::DS3 => Some(999),
            ProjectType::SDT => Some(600),
            ProjectType::DS1R => Some(300),
            _ => None,
        }
    }

    pub fn is_loaded(self, category: i32) -> bool {
        self.loaded_categories().is_none_or(|count| category < count)
    }

    /// The last time act the game loads, for messages.
    pub fn last_loaded_name(self) -> Option<String> {
        self.loaded_categories().map(|count| self.time_act_name(count - 1))
    }

    pub fn time_act_name(self, category: i32) -> String {
        format!("a{}", digits(i64::from(category), NAME_DIGITS))
    }

    /// The category that a time act's name stands for: `a` and three digits.
    pub fn category_of_name(self, name: &str) -> Option<i32> {
        let digits = name.strip_prefix('a')?;
        let is_name = digits.len() == NAME_DIGITS && digits.bytes().all(|digit| digit.is_ascii_digit());
        is_name.then(|| digits.parse().ok()).flatten()
    }

    /// Why a name can't be used, for the user. `used` are the categories of the source's other time acts.
    pub fn check_name(self, name: &str, mut used: impl Iterator<Item = i32>, text: &Text) -> Result<i32, String> {
        let Some(category) = self.category_of_name(name) else {
            return Err(text("TAE_Name_Invalid_Mask", &[&format!("a{}", "X".repeat(NAME_DIGITS))]));
        };
        if !self.is_loaded(category) {
            return Err(text("TAE_Name_Not_Loaded", &[&self.last_loaded_name().unwrap_or_default()]));
        }
        if used.any(|other| other == category) {
            return Err(text("TAE_Name_Already_Exists", &[name]));
        }
        Ok(category)
    }

    /// The category of a time act from its binder ID. `first` is the binder ID of a000.
    pub(super) fn category_of_file(self, file_id: i32, first: i32) -> i32 {
        if self.is_behavior() {
            0
        } else {
            file_id % first
        }
    }
}

/// `D3` of .NET: the sign doesn't count as a digit.
fn digits(number: i64, count: usize) -> String {
    let sign = if number < 0 { "-" } else { "" };
    format!("{sign}{:0count$}", number.unsigned_abs())
}

pub(super) fn contains_ignoring_case(text: &str, lower_case: &str) -> bool {
    text.to_ascii_lowercase().contains(lower_case)
}
