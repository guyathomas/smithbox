//! The names of clips and the animation IDs that they stand for.

use sb_contract::ProjectType;
use sb_resources::animation_data::uses_legacy_binders;

/// How many animation IDs a category has: the `a000` of a name is one.
pub fn category_size(game: ProjectType) -> i64 {
    if uses_legacy_binders(game) {
        10_000
    } else {
        1_000_000
    }
}

/// The category and the number in it: `a001_003000`, or `a01_3000` as in Demon's Souls and Dark Souls. `None` for another kind of
/// name.
pub fn parse_name(name: &str) -> Option<(i64, i64)> {
    let digits = name.strip_prefix(['a', 'A'])?;
    let (category, number) = digits.split_once('_')?;
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !matches!((category.len(), number.len()), (3, 6) | (2, 4)) || !is_number(category) || !is_number(number) {
        return None;
    }
    Some((category.parse().ok()?, number.parse().ok()?))
}

/// The animation ID of a name in either form. `None` also when the categories of the game are too small for the number.
pub fn animation_id(game: ProjectType, name: &str) -> Option<i64> {
    let (category, number) = parse_name(name)?;
    let size = category_size(game);
    (number < size).then_some(category * size + number)
}

/// The name of a clip in the form of the game.
pub fn animation_name(game: ProjectType, id: i64) -> String {
    let size = category_size(game);
    let (category, number) = (id / size, id % size);
    if uses_legacy_binders(game) {
        format!("a{category:02}_{number:04}")
    } else {
        format!("a{category:03}_{number:06}")
    }
}

/// The base character in the name of a file: `c0000` of `c0000_a00_hi`.
pub(crate) fn character_of(file: &str) -> Option<String> {
    let id = file.get(..5)?.to_ascii_lowercase();
    let is_character = id.starts_with('c') && id[1..].bytes().all(|byte| byte.is_ascii_digit());
    is_character.then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_ids() {
        use ProjectType::{DS1R, ER};
        assert_eq!(animation_id(ER, "a001_003000"), Some(1_003_000));
        assert_eq!(animation_id(ER, "A01_3000"), Some(1_003_000));
        assert_eq!(animation_id(DS1R, "a001_003000"), Some(13_000));
        assert_eq!(animation_id(DS1R, "a000_300000"), None);
        for name in ["a01_300", "a0001_3000", "a000_00300x", "b00_0000", "", "a", "a00", "a+1_3000"] {
            assert_eq!(animation_id(ER, name), None, "{name}");
        }
        assert_eq!(animation_name(ER, 1_003_000), "a001_003000");
        assert_eq!(animation_name(DS1R, 13_000), "a01_3000");
        assert_eq!(character_of("C0000_a00_hi.anibnd.dcx").as_deref(), Some("c0000"));
        assert_eq!(character_of("c000"), None);
    }
}
