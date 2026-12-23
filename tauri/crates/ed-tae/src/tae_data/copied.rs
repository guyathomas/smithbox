//! Copied animations (`TimeActCopiedAnimation.cs`).

use sb_scripts::tae;

use super::model::{Animation, TimeActEntry};
use super::sources::TimeActSource;

/// An animation as it was when it was copied: later edits don't change what is pasted.
#[derive(Debug, Clone, PartialEq)]
pub struct CopiedAnimation {
    pub animation: tae::Animation,
    /// In the time act it is from: `a000_003000`.
    pub name: String,
    /// For messages.
    pub source_name: String,
    /// The byte order of the parameters. It can only go into a time act with the same.
    pub big_endian: bool,
}

impl CopiedAnimation {
    pub fn new(source: &TimeActSource, entry: &TimeActEntry, animation: &Animation) -> Self {
        Self {
            animation: animation.copy_as(animation.data.id, animation.data.anim_file_name.clone()),
            name: source.animation_name(entry, animation),
            source_name: source.name.clone(),
            big_endian: entry.big_endian(),
        }
    }

    /// The file name for a pasted copy. One with the animation's own name in it gets the new name there.
    pub fn file_name(&self, new_name: &str) -> String {
        replace_ignoring_case(&self.animation.anim_file_name, &self.name, new_name)
    }

    /// The full ID of the animation whose motion this one plays, if it isn't its own.
    pub fn imported_id(&self) -> Option<i64> {
        Animation::import_of(&self.animation.mini_header).map(|import| import.id)
    }
}

/// `old` is ASCII, as the names of animations are.
pub fn replace_ignoring_case(text: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        return text.to_owned();
    }
    let (lower, old) = (text.to_ascii_lowercase(), old.to_ascii_lowercase());
    let mut result = String::with_capacity(text.len());
    let mut end = 0;
    for (at, found) in lower.match_indices(&old) {
        result.push_str(&text[end..at]);
        result.push_str(new);
        end = at + found.len();
    }
    result + &text[end..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_replaced_in_any_case() {
        assert_eq!(replace_ignoring_case("A000_003000.hkt", "a000_003000", "a000_003001"), "a000_003001.hkt");
        assert_eq!(replace_ignoring_case("ä a1 A1", "a1", "b"), "ä b b");
        assert_eq!(replace_ignoring_case("walk", "a1", "b"), "walk");
        assert_eq!(replace_ignoring_case("walk", "", "b"), "walk");
    }
}
