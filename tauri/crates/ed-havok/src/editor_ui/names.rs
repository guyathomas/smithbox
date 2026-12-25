//! What the lists call binders and files (`HavokSelection.cs`).

use sb_project::project_model::{AliasType, Aliases};

use crate::bank::{file_name, has_extension, is_dcx_name, stem, Category};

/// The name that people gave to what a binder is for (`BuildBinderAliasCache`). Empty for none.
pub(super) fn binder_alias<'a>(aliases: &'a Aliases, category: Category, binder: &str) -> &'a str {
    let rest: String = binder.chars().skip(1).collect();
    let found = match category {
        Category::Map_Collision | Category::Navmesh => aliases.name(AliasType::MapNames, &format!("m{rest}")),
        Category::Animation => aliases.animation(None, binder),
        Category::Behavior | Category::Character => aliases.name(AliasType::Characters, binder),
        Category::Part_Collidable => aliases.name(AliasType::Parts, &binder.replace("_l", "")),
        Category::Asset_Collision => aliases.name(AliasType::Assets, &binder.replace("_l", "").replace("_h", "")),
        Category::Cutscene => {
            let map: String = rest.chars().take(5).collect();
            aliases.name(AliasType::MapNames, &format!("m{map}_00_00"))
        }
        Category::Rumble => None,
    };
    found.unwrap_or_default()
}

/// The name of a file in a binder, by the character of the binder (`AddToFileAliasCache`). Split binders such as `c0000_a00_hi`
/// belong to the character at their start.
pub(super) fn file_alias<'a>(aliases: &'a Aliases, category: Category, binder: &str, file: &str) -> &'a str {
    if !matches!(category, Category::Animation | Category::Navmesh) {
        return "";
    }
    let start = binder
        .get(..5)
        .filter(|start| start.starts_with(['c', 'C']) && start[1..].bytes().all(|digit| digit.is_ascii_digit()));
    aliases.animation(start, bare_name(file)).unwrap_or_default()
}

/// `a000_000000` of `N:\...\a000_000000.hkx.dcx`.
pub(super) fn bare_name(file: &str) -> &str {
    let name = stem(file);
    if is_dcx_name(file) {
        stem(name)
    } else {
        name
    }
}

/// Only these are listed. The others, such as a compendium, are counted (`HavokFileView.IsHavokFile`).
pub(super) fn is_havok_file(file: &str) -> bool {
    has_extension(file, ".hkx") || has_extension(file, ".hkx.dcx")
}

/// What a file of a binder with behaviors is, by its folder (`GetBehaviorFileKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BehaviorFileKind {
    Behavior,
    Character,
    Project,
}

impl BehaviorFileKind {
    pub fn of(file: &str) -> Self {
        let folder = file[..file.len() - file_name(file).len()].to_lowercase();
        match () {
            () if folder.contains("behavior") => Self::Behavior,
            () if folder.contains("character") => Self::Character,
            () => Self::Project,
        }
    }

    /// The localization key of what is behind the name of one that is no behavior.
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::Behavior => None,
            Self::Character => Some("BHV_Havok_Kind_Character"),
            Self::Project => Some("BHV_Havok_Kind_Project"),
        }
    }
}

/// `c2010: c9997`, or `c0000` for the file that is named like its binder (`GetBehaviorRowLabel`).
pub(super) fn behavior_label(binder: &str, file: &str) -> String {
    let start = first_part(file);
    match start.eq_ignore_ascii_case(binder) {
        true => binder.to_owned(),
        false => format!("{binder}: {start}"),
    }
}

/// The name of a file up to its first dot.
pub(super) fn first_part(file: &str) -> &str {
    file_name(file).split('.').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_called_by_what_they_are() {
        let kinds = [
            (r"N:\ER\data\Export\Behaviors\c0000.hkx", BehaviorFileKind::Behavior),
            (r"Characters\c0000.hkx", BehaviorFileKind::Character),
            (r"N:\ER\data\Export\Behavior.hkx", BehaviorFileKind::Project),
            ("c0000.hkx", BehaviorFileKind::Project),
        ];
        for (file, kind) in kinds {
            assert_eq!(BehaviorFileKind::of(file), kind, "{file}");
        }
        assert_eq!(behavior_label("c2010", r"Behaviors\c9997.hkx.dcx"), "c2010: c9997");
        assert_eq!(behavior_label("c0000", r"Behaviors\C0000.hkx"), "c0000");
        assert_eq!(bare_name(r"N:\a\a000_000000.hkx.dcx"), "a000_000000");
        assert_eq!(bare_name("h1.2.hkx"), "h1.2");
        assert!(is_havok_file(r"a\b.HKX") && is_havok_file("b.hkx.dcx") && !is_havok_file("b.compendium"));
    }
}
