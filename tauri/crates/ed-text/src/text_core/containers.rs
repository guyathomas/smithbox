//! What the path of a container says about it: its language, its name, whether the game uses it (`TextUtils.cs`,
//! `TextContainerWrapper.cs`).

use sb_contract::{Descriptor, Project, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::names::to_file_name;
use sb_project::project_model::ProjectModel;
use sb_settings::settings::TextEditorSettings;
use sb_settings::{Settings, TextContainerCategory};
use serde::Serialize;
use std::path::{Path, PathBuf};
use ts_rs::TS;

use super::assets::TextAssets;
use super::tables::{languages, LANGUAGES};

/// The folders of the languages. Case counts, and the last one that is in a path wins.
const FOLDERS: &[(TextContainerCategory, &[&str])] = &[
    (TextContainerCategory::Common, &["common"]),
    (TextContainerCategory::English, &["ENGLISH", "english", "engus"]),
    (TextContainerCategory::EnglishUK, &["enggb"]),
    (TextContainerCategory::French, &["FRENCH", "french", "frafr"]),
    (TextContainerCategory::FrenchCanadian, &["fraus"]),
    (TextContainerCategory::German, &["GERMAN", "germany", "deude"]),
    (TextContainerCategory::Italian, &["ITALIAN", "italian", "itait"]),
    (TextContainerCategory::Japanese, &["JAPANESE", "japanese", "jpnjp"]),
    (TextContainerCategory::Korean, &["KOREAN", "korean", "korkr"]),
    (TextContainerCategory::Polish, &["POLISH", "polish", "polpl"]),
    (TextContainerCategory::Russian, &["RUSSIAN", "russian", "rusru"]),
    (TextContainerCategory::Spanish, &["SPANISH", "spanish", "spaes"]),
    (TextContainerCategory::SpanishNeutral, &["neutralspanish"]),
    (TextContainerCategory::SpanishLatin, &["NSPANISH", "spaar"]),
    (TextContainerCategory::TraditionalChinese, &["TCHINESE", "chinese", "zhotw"]),
    (TextContainerCategory::SimplifiedChinese, &["SCHINESE", "zhocn"]),
    (TextContainerCategory::Danish, &["dandk"]),
    (TextContainerCategory::Finnish, &["finfi"]),
    (TextContainerCategory::Dutch, &["nldnl"]),
    (TextContainerCategory::Norwegian, &["norno"]),
    (TextContainerCategory::Swedish, &["swese"]),
    (TextContainerCategory::Turkish, &["turtr"]),
    (TextContainerCategory::PortugueseLatin, &["PORTUGUESE", "portuguese", "porbr"]),
    (TextContainerCategory::Portuguese, &["porpt"]),
    (TextContainerCategory::Arabic, &["araae"]),
    (TextContainerCategory::Thai, &["thath"]),
    (TextContainerCategory::SellRegion, &["sellregion"]),
];

/// What some paths have after `lang/`, in any case.
const SHORT_FOLDERS: &[(TextContainerCategory, &[&str])] = &[
    (TextContainerCategory::English, &["lang/en", "lang/us"]),
    (TextContainerCategory::EnglishUK, &["lang/uk"]),
    (TextContainerCategory::French, &["lang/fr"]),
    (TextContainerCategory::German, &["lang/ge"]),
    (TextContainerCategory::Italian, &["lang/it"]),
    (TextContainerCategory::Japanese, &["lang/jp"]),
    (TextContainerCategory::Korean, &["lang/kr"]),
    (TextContainerCategory::Spanish, &["lang/es", "lang/sp"]),
    (TextContainerCategory::TraditionalChinese, &["lang/cn"]),
];

/// The language of a container (`TextUtils.GetLanguageCategory`), or one of the groups beside the languages.
pub fn language_of(game: ProjectType, path: &str) -> TextContainerCategory {
    let path = path.replace('\\', "/");
    let lower = to_lower_invariant(&path);
    let has = |path: &str, parts: &[&str]| parts.iter().any(|part| path.contains(part));
    let is_short = |language| SHORT_FOLDERS.iter().any(|(other, parts)| *other == language && has(&lower, parts));
    let found = FOLDERS.iter().rev().find(|(language, parts)| has(&path, parts) || is_short(*language));
    match found {
        Some((language, _)) => *language,
        // The files of Demon's Souls that are in no folder
        None if game == ProjectType::DES => TextContainerCategory::Japanese,
        None => TextContainerCategory::None,
    }
}

/// As the C# program calls a language in its settings and exports: `TraditionalChinese`. Empty for one it doesn't know.
pub fn language_name(language: TextContainerCategory) -> &'static str {
    usize::try_from(language.0).ok().and_then(|index| LANGUAGES.get(index)).map_or("", |(name, _)| name)
}

/// The localization key of a language's name.
pub fn language_key(language: TextContainerCategory) -> &'static str {
    usize::try_from(language.0).ok().and_then(|index| LANGUAGES.get(index)).map_or("", |(_, key)| key)
}

/// The language with the name that [`language_name`] gives.
pub fn language_named(name: &str) -> Option<TextContainerCategory> {
    LANGUAGES.iter().position(|(other, _)| *other == name).map(|index| TextContainerCategory(index as i32))
}

/// The language that the preferences call so. They have the names of the descriptors, which aren't those of
/// [`language_name`]: `Traditional Chinese`, and `Portuguese` for a folder whose containers are [`language_of`]
/// `PortugueseLatin`. So it is the language of the folder that counts.
fn preferred_language(game: ProjectType, name: &str, assets: &TextAssets) -> Option<TextContainerCategory> {
    let mut languages = assets.descriptors.languages.iter();
    let folder = languages.find(|language| language.language.as_deref() == Some(name))?.abbreviation.as_deref();
    // Demon's Souls has none
    let folder = folder.filter(|folder| !folder.is_empty())?;
    Some(language_of(game, folder)).filter(|language| *language != TextContainerCategory::None)
}

/// The languages that a game has, in the order of its menus (`CategoryGroupings.cs`).
///
/// For the games before Bloodborne C# has `Portuguese` there, although the containers in their folder for it are
/// `PortugueseLatin`, so that nothing is found for that language.
pub fn languages_of(game: ProjectType) -> impl ExactSizeIterator<Item = TextContainerCategory> {
    let is_old = matches!(game, ProjectType::DS1 | ProjectType::DS1R | ProjectType::DS2 | ProjectType::DS2S);
    languages(game).iter().map(move |number| match TextContainerCategory(*number) {
        TextContainerCategory::Portuguese if is_old => TextContainerCategory::PortugueseLatin,
        language => language,
    })
}

/// The language whose texts load with the editor, and that [`find_text`](super::find_text) looks in. When another one is
/// chosen in an open project, [`preload`](super::preload) reads what is missing.
///
/// C# has a preference for it, "Primary Language", for each game, but only reads `TextEditor_Primary_Category`, which can't
/// be set anywhere. Here the preference works; the other setting counts while the preference is as it was.
pub fn primary_language(
    game: ProjectType,
    settings: &TextEditorSettings,
    assets: &TextAssets,
) -> TextContainerCategory {
    let chosen = match game {
        ProjectType::DES => &settings.TextEditor_Primary_Language_DES,
        ProjectType::DS1 => &settings.TextEditor_Primary_Language_DS1,
        ProjectType::DS1R => &settings.TextEditor_Primary_Language_DS1R,
        ProjectType::DS2 => &settings.TextEditor_Primary_Language_DS2,
        ProjectType::DS2S => &settings.TextEditor_Primary_Language_DS2S,
        ProjectType::BB => &settings.TextEditor_Primary_Language_BB,
        ProjectType::DS3 => &settings.TextEditor_Primary_Language_DS3,
        ProjectType::SDT => &settings.TextEditor_Primary_Language_SDT,
        ProjectType::ER => &settings.TextEditor_Primary_Language_ER,
        ProjectType::AC6 => &settings.TextEditor_Primary_Language_AC6,
        ProjectType::NR => &settings.TextEditor_Primary_Language_NR,
        ProjectType::DB_NT => &settings.TextEditor_Primary_Language_DB_NT,
        ProjectType::DB => &settings.TextEditor_Primary_Language_DB,
        ProjectType::Undefined => return settings.TextEditor_Primary_Category,
    };
    let chosen = preferred_language(game, chosen, assets).or_else(|| language_named(chosen));
    let chosen = chosen.filter(|language| *language != TextContainerCategory::English);
    chosen.unwrap_or(settings.TextEditor_Primary_Category)
}

/// [`primary_language`] of an open project.
pub fn primary_language_of(project: &Project) -> Result<TextContainerCategory> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    Ok(primary_language(game, &project.shared.get::<Settings>().text_editor, project.parts.get::<TextAssets>()?))
}

/// Dark Souls II: the folder that a file is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
pub enum TextFolder {
    Common,
    BloodMessage,
    Talk,
}

/// `TextUtils.GetSubCategory`. `None` for the other games, which have containers instead of folders.
pub fn folder_of(game: ProjectType, path: &str) -> Option<TextFolder> {
    matches!(game, ProjectType::DS2 | ProjectType::DS2S).then(|| match path {
        path if path.contains("bloodmes") => TextFolder::BloodMessage,
        path if path.contains("talk") => TextFolder::Talk,
        _ => TextFolder::Common,
    })
}

/// Whether the game doesn't read a container because a newer one replaced it (`IsContainerUnused`).
pub fn is_unused(game: ProjectType, name: &str) -> bool {
    match game {
        ProjectType::ER => matches!(name, "item" | "menu" | "item_dlc01" | "menu_dlc01"),
        ProjectType::NR => matches!(name, "item" | "menu"),
        ProjectType::DS3 => matches!(name, "item_dlc1" | "menu_dlc1"),
        _ => false,
    }
}

/// Containers that only older versions of the game have (`IsObsoleteContainer`). They aren't loaded, unless
/// `TextEditor_Container_List_Display_Obsolete_Containers` is on.
pub fn is_obsolete(game: ProjectType, name: &str) -> bool {
    game == ProjectType::NR && matches!(name, "item" | "menu")
}

/// `Item - DLC 2` for `item_dlc02` (`GetContainerDisplayName`). Without the DLC when the containers that aren't used are
/// hidden, as there is only one then.
pub fn display_name(game: ProjectType, name: &str, with_dlc: bool) -> String {
    if game == ProjectType::DES && name.contains("sample") {
        return "Sample".to_owned();
    }
    let kinds = [("ngword", "Blocked Words"), ("sellregion", "Sell Region"), ("menu", "Menu"), ("item", "Item")];
    let mut shown = kinds.iter().find(|(part, _)| name.contains(part)).map_or(name, |(_, shown)| shown).to_owned();
    if with_dlc {
        for (parts, dlc) in [(["dlc01", "dlc1"], " - DLC 1"), (["dlc02", "dlc2"], " - DLC 2")] {
            if parts.iter().any(|part| name.contains(part)) {
                shown.push_str(dlc);
            }
        }
    }
    shown
}

/// Makes the name of an export a file name (`SanitizeFileName`): what Windows refuses becomes `_`, and a typed `.json` goes.
/// Empty when nothing is left.
pub fn export_file_name(name: &str) -> String {
    let name = to_file_name(name.trim());
    let end = name.len().saturating_sub(".json".len());
    let is_typed = name.get(end..).is_some_and(|end| end.eq_ignore_ascii_case(".json"));
    name[..if is_typed { end } else { name.len() }].trim_end_matches(['.', ' ']).to_owned()
}

/// Where the project keeps exported texts: `.smithbox/Workflow/Exported Text`.
pub fn stored_text_folder(descriptor: &Descriptor) -> PathBuf {
    Path::new(&descriptor.project_path).join(".smithbox").join("Workflow").join("Exported Text")
}

/// Where exports are written: the folder that the user chose, or that of the project.
pub fn export_folder(descriptor: &Descriptor, settings: &TextEditorSettings) -> PathBuf {
    match settings.TextEditor_DataTransfer_Export_Directory.trim() {
        "" => stored_text_folder(descriptor),
        chosen => PathBuf::from(chosen),
    }
}
