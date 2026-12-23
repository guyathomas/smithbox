//! What a client's model reads about the server before it calls anything.

use sb_contract::Shared;

use super::catalog::Catalog;
use super::editors::{EditorPart, EDITORS};

/// The C# program's text (`McpTools.ServerInstructions`), word for word, by sentences, with the tools and resources each
/// one promises. As long as one of them doesn't exist, the sentence is left out.
const SENTENCES: &[(&[&str], &str)] = &[
    (
        &[],
        "Smithbox is an editor for FromSoftware game data (Demon's Souls to Elden Ring and Armored Core VI). ",
    ),
    (
        &[
            "list_params",
            "list_text_files",
            "list_maps",
            "list_gparams",
            "list_time_act_sources",
            "list_emevd_files",
            "list_esd_files",
            "list_lua_scripts",
            "list_materials",
            "list_behavior_files",
            "list_havok_files",
            "list_cutscenes",
            "list_effects",
            "simulate_projectile",
            "list_models",
            "get_texture_info",
        ],
        "These tools work on the project open in Smithbox: its params (game data tables: rows with an ID and named \
        fields), its text (FMG files: entries with an ID and a string), its maps (MSB files: parts such as enemies and \
        assets, regions and events, each with a unique name in its map), graphics params (lighting and fog), time acts \
        (the timed events of each animation), event scripts (EMEVD), state machines (ESD: talk, menu and character \
        scripts), Lua AI scripts, materials (MTD/MATBIN), Havok behavior graphs and other Havok files (skeletons, \
        animations, collision, navmeshes), cutscenes (MQB), effects (FXR/FFX), projectiles (bullet and spell params, \
        with simulate_projectile to see them fly), models (FLVER dummies, nodes, materials and meshes) and textures \
        (export, and replace from an image file). ",
    ),
    (
        &["list_sound_banks", "list_animations", "check_faces", "list_files", "get_file_info", "read_file"],
        "Read-only tools cover sounds (banks, search, export), animations (clips, root motion, skeletons), faces (who \
        wears a face, its parts, the face check), the game and project files (list_files, get_file_info, read_file, \
        inside binders too) and the project setup and aliases. ",
    ),
    (&["get_status"], "Start with get_status, which also lists the editors this project has. "),
    (
        &["list_params", "get_row", "set_fields", "duplicate_row", "delete_rows", "select_map_entity"],
        "Each editor's tools follow the same pattern: list_* to find things, get_* to read them, set_* to change them, \
        add_* / create_* / duplicate_* and delete_* to add and remove entries (rows, text entries, map objects, events, \
        states, values), select_* to show them to the user. ",
    ),
    (
        &["describe_param"],
        "Before reading or editing a param, call describe_param to learn its fields, types, enums and references. ",
    ),
    (&["load_map"], "A map must be loaded (load_map) before its objects can be read or edited. "),
    (&["set_fields"], "Values are passed and returned as strings. "),
    (
        &[
            "new_behavior_action",
            "add_behavior_clip",
            "add_behavior_transition",
            "add_behavior_variable",
            "bind_behavior_variable",
            "edit_behavior_script",
        ],
        "A new behavior flow is built with new_behavior_action (state + selector + clips + event + wildcard, copied \
        from a similar state), then add_behavior_clip, add_behavior_transition, add_behavior_variable / \
        bind_behavior_variable as needed, and edit_behavior_script so the action script raises the event. ",
    ),
    (
        &[
            "smithbox://params/{param}",
            "smithbox://reference/mass-edit",
            "smithbox://emevd/instructions",
            "smithbox://esd/{kind}",
            "smithbox://timeacts/events",
        ],
        "Reference material is also offered as resources, to attach rather than call: smithbox://params/{param} (a \
        param's fields), smithbox://reference/mass-edit, smithbox://emevd/instructions, smithbox://esd/{kind} and \
        smithbox://timeacts/events. ",
    ),
    (
        &["undo"],
        "Edits show in Smithbox as normal unsaved changes and can be undone (the undo tool with the editor's name, or \
        Ctrl+Z in Smithbox). ",
    ),
    (&["save"], "Nothing reaches the project files until save is called. "),
    (
        &["get_recent_logs"],
        "get_recent_logs shows Smithbox's log, including the warnings an edit or save produced. ",
    ),
    (
        &["get_status"],
        "Only the tools of the editors this project uses are offered; get_status lists the tool groups. ",
    ),
    (
        &["run_mass_edit", "get_mass_edit_help", "set_fields"],
        "For changes to many rows, prefer run_mass_edit (see get_mass_edit_help) over many set_fields calls. ",
    ),
    (
        &["run_checks", "compare_vanilla", "revert_to_vanilla"],
        "After editing, run_checks runs an editor's own problem checks, and compare_vanilla shows what differs from the \
        game's files (revert_to_vanilla takes it back). ",
    ),
    (
        &["find_row_references", "query_maps"],
        "find_row_references lists what uses a param row; query_maps searches every map without loading it. ",
    ),
    (
        &[
            "render_texture",
            "render_icon",
            "render_model_thumbnail",
            "render_map",
            "render_model",
            "render_gparam",
            "render_time_act",
            "render_behavior",
            "render_lua",
            "render_fx",
            "render_cutscene",
            "render_animation",
            "render_facegen",
            "render_projectile",
        ],
        "render_texture, render_icon, render_model_thumbnail, render_map, render_model and the other render_ tools (one \
        per editor with a viewport: gparam, time_act, behavior, lua, fx, cutscene, animation, facegen, projectile) \
        return images, to check visual work. ",
    ),
    (
        &["render_map", "compare_captures"],
        "Give one a name before and after an edit, then compare_captures shows what changed.",
    ),
];

/// The sentences that are true with these tools, and after the first one that something is missing, if it is.
pub(super) fn text(catalog: &Catalog, shared: &Shared) -> String {
    let exists = |name: &&str| catalog.has(name) || catalog.resources.iter().any(|resource| resource.uri == *name);
    let is_true = |needs: &[&str]| needs.iter().all(&exists);
    let mut sentences = SENTENCES.iter();
    let mut text = sentences.next().map_or("", |(_, first)| first).to_owned();
    if !SENTENCES.iter().all(|(needs, _)| is_true(needs)) {
        text.push_str(
            "This version doesn't have all of its tools yet: only those in the tool list exist, even where a \
            description or an argument names others. They work on the project open in Smithbox. ",
        );
    }
    let parts = shared.services::<dyn EditorPart>();
    if parts.len() < EDITORS.len() {
        let names: Vec<_> = parts.iter().map(|part| part.name()).collect();
        text.push_str(&format!(
            "undo, save, run_checks, compare_vanilla and revert_to_vanilla only work for these editors yet: {}. ",
            names.join(", ")
        ));
    }
    text.extend(sentences.filter(|(needs, _)| is_true(needs)).map(|(_, sentence)| *sentence));
    text.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::Value;

    use super::*;

    fn fixture(name: &str) -> Value {
        let file = format!("{}/tests/fixtures/mcp_host/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    #[test]
    fn the_whole_text_is_that_of_the_c_sharp_program() {
        let whole: String = SENTENCES.iter().map(|(_, sentence)| *sentence).collect();
        assert_eq!(Some(whole.as_str()), fixture("instructions")["ServerInstructions"].as_str());
    }

    #[test]
    fn sentences_wait_for_tools_that_will_exist() {
        let (tools, resources) = (fixture("tools")["tools"].take(), fixture("resources"));
        let texts = |list: &Value, key: &str| -> Vec<String> {
            list.as_array().unwrap().iter().map(|entry| entry[key].as_str().unwrap().to_owned()).collect()
        };
        let mut known: HashSet<_> = texts(&tools, "name").into_iter().collect();
        known.extend(texts(&resources["List"]["resources"], "uri"));
        known.extend(texts(&resources["Templates"]["resourceTemplates"], "uriTemplate"));
        for (needs, sentence) in SENTENCES {
            for name in *needs {
                assert!(known.contains(*name), "{name}");
            }
            // A tool that is named is needed. "save" is also only a word
            for word in sentence.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                assert!(!word.contains('_') || !known.contains(word) || needs.contains(&word), "{word}");
            }
        }
    }
}
