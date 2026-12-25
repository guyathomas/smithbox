//! Which editors a game has: `EditorConditions.cs` and `EditorRegistry.cs`.

use sb_contract::{Availability, Descriptor, ProjectType};
use sb_io::encoding::to_lower_invariant;

use super::{FileKind, ProjectModel};

/// Whether the project has this editor: `EditorEntry.IsAvailable`. For [`Editor::available`](sb_contract::Editor::available).
pub fn available(editor: &str, descriptor: &Descriptor) -> Availability {
    if !supports(editor, descriptor.project_type) {
        return Availability::Unsupported;
    }
    let has_switch = !matches!(editor, "project" | "settings" | "test");
    if has_switch && !descriptor.is_enabled(editor) {
        return Availability::Off;
    }
    if matches!(editor, "projectile" | "facegen") && !descriptor.enable_param_editor {
        return Availability::Needs { editor: "param" };
    }
    Availability::Available
}

/// Whether the editor can work with this game at all. False for an unknown editor.
pub fn supports(editor: &str, game: ProjectType) -> bool {
    use ProjectType::*;
    match editor {
        "project" | "settings" | "test" | "file" | "map" | "model" | "material" | "texture" | "param" | "text" => true,
        "tae" => !matches!(game, DS2 | DS2S),
        "fx" => supports_fx_playback(game) || matches!(game, DES | DS1 | DS1R | DS2 | DS2S | BB),
        "cutscene" => matches!(game, DS3 | SDT | ER | AC6 | NR),
        "projectile" => !matches!(game, Undefined | DB_NT | DB),
        "facegen" => matches!(game, DES | DS1 | DS1R | BB | DS3 | SDT | ER | NR),
        "hkx" => !matches!(game, Undefined | DS2),
        "behavior" => uses_bhv_behaviors(game) || supports("hkx", game),
        // The games whose animations can be written back. That of Dark Souls (Havok 2010) can't
        "animation" => !matches!(game, Undefined | DS1 | DS2 | DS2S),
        "gparam" => !matches!(game, DES | DS1 | DS1R),
        "emevd" => !matches!(game, Undefined | DES | DB),
        "esd" => !matches!(game, Undefined | DB),
        "lua" => matches!(game, DES | DS1R | BB | DS3 | SDT | ER | NR | AC6 | DB_NT),
        "sound" => !matches!(game, Undefined | DES | DB),
        _ => false,
    }
}

/// Whether effects can be played in viewports. The FX Editor also has games without that.
pub fn supports_fx_playback(game: ProjectType) -> bool {
    use ProjectType::*;
    matches!(game, DS3 | SDT | ER | AC6 | NR)
}

/// Behaviors are `.bhv` state machines instead of Havok graphs.
pub fn uses_bhv_behaviors(game: ProjectType) -> bool {
    game == ProjectType::AC6
}

/// Sound is Wwise (`.bnk`, `.wem`). The other games of the Sound Editor have FMOD (`.fsb`).
pub fn uses_wwise(game: ProjectType) -> bool {
    use ProjectType::*;
    matches!(game, ER | NR | AC6 | DB_NT)
}

/// The key of a text that says why the Behavior Editor can't add clips for new animations of a character. `None` when it can.
/// The text can name the character.
pub fn behavior_registration_refusal(model: &ProjectModel, character: &str) -> Option<&'static str> {
    use ProjectType::*;
    let game = model.descriptor.project_type;
    if available("behavior", &model.descriptor) != Availability::Available || uses_bhv_behaviors(game) {
        return Some("TAE_Register_No_Behavior_Editor");
    }
    // Only the games whose behaviors were surveyed
    if !matches!(game, ER | NR | DS3 | SDT) {
        return Some("TAE_Register_Unsupported_Game");
    }
    let name = to_lower_invariant(character);
    let mut behaviors = model.locator.list(FileKind::HavokBehaviors).iter();
    let has_binder = behaviors.any(|file| to_lower_invariant(&file.name) == name);
    (!has_binder).then_some("TAE_Register_No_Behavior")
}
