//! Prompts for common tasks (`McpPrompts.cs`): a client offers them as commands. Each is a short plan in terms of the tools,
//! so one is offered only when all tools it names exist.

use serde_json::{Map, Value};

use super::catalog::Catalog;

pub(super) struct Prompt {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// Name and description. Each has to be given, and stands in braces in the text.
    pub arguments: &'static [(&'static str, &'static str)],
    needs: &'static [&'static str],
    text: &'static str,
}

impl Prompt {
    /// `None` when an argument is missing.
    pub fn fill(&self, given: &Map<String, Value>) -> Option<String> {
        self.arguments.iter().try_fold(self.text.to_owned(), |text, (name, _)| {
            let value = given.get(*name).filter(|value| value.is_string() || value.is_null())?;
            Some(text.replace(&format!("{{{name}}}"), value.as_str().unwrap_or_default()))
        })
    }
}

pub(super) fn offered(catalog: &Catalog) -> impl Iterator<Item = &'static Prompt> + '_ {
    PROMPTS.iter().filter(|prompt| prompt.needs.iter().all(|tool| catalog.has(tool)))
}

const PROMPTS: &[Prompt] = &[
    Prompt {
        name: "edit_params",
        title: "Change param values",
        description:
            "Plan and make a param change (e.g. 'make every dagger 20% lighter'), checking the fields first and \
            the result after.",
        arguments: &[("goal", "What to change, in your words.")],
        needs: &[
            "get_status",
            "list_params",
            "describe_param",
            "find_rows",
            "list_rows",
            "set_fields",
            "run_mass_edit",
            "get_mass_edit_help",
            "compare_vanilla",
            "run_checks",
        ],
        text: "In Smithbox, make this param change: {goal}

1. Call get_status to see the project and its game.
2. Find the param and the fields with list_params and describe_param (read the field descriptions and enums;
   don't guess what a field does). Find the rows with find_rows or list_rows.
3. Tell me which rows and fields you will change and to what, before changing them.
4. Make the change with set_fields, or run_mass_edit for many rows (get_mass_edit_help has the syntax).
5. Show what changed with compare_vanilla (editor 'params') and run run_checks for params.
6. Don't save: tell me it is ready, and I will save or ask you to.",
    },
    Prompt {
        name: "review_changes",
        title: "Review the unsaved changes",
        description: "Summarise every unsaved change in the project and check it for problems.",
        arguments: &[],
        needs: &["get_status", "compare_vanilla", "run_checks"],
        text: "Review the unsaved changes in the Smithbox project:

1. Call get_status: its 'unsaved' list names each editor's unsaved files.
2. For each editor with changes, show what differs from the game's files with compare_vanilla.
3. Run run_checks for those editors and report any errors or warnings.
4. Summarise the changes by editor in a short list, and list anything that looks wrong or unfinished.
Don't edit, undo or save anything.",
    },
    Prompt {
        name: "place_enemy",
        title: "Place an enemy in a map",
        description: "Add an enemy to a map by copying a similar one, then show it in the map.",
        arguments: &[
            ("map", "Map ID, e.g. m10_00_00_00."),
            ("what", "What to place and where, e.g. 'a c3000 soldier near the first bonfire'."),
        ],
        needs: &[
            "load_map",
            "list_map_entities",
            "query_maps",
            "get_map_entity",
            "duplicate_map_entity",
            "set_map_entity_fields",
            "describe_param",
            "select_map_entity",
            "render_map",
            "run_checks",
        ],
        text: "In Smithbox, add to map {map}: {what}

1. load_map {map}, then find a similar enemy to copy with list_map_entities or query_maps (same character
   if the map has one), and read it with get_map_entity.
2. Tell me which enemy you will copy and where the new one will go, before making it.
3. duplicate_map_entity it, then set its position, rotation, NPC and think params and entity ID with
   set_map_entity_fields (use an unused entity ID). describe_param NpcParam / NpcThinkParam if needed.
4. select_map_entity the new enemy and render_map around it, so we can both see it in place.
5. Run run_checks for maps. Don't save: tell me it is ready.",
    },
    Prompt {
        name: "check_project",
        title: "Check the project for problems",
        description: "Run every editor's checks and report the problems, most serious first.",
        arguments: &[],
        needs: &["get_status", "run_checks", "check_faces", "check_model"],
        text: "Check the Smithbox project for problems:

1. Call get_status to see which editors the project has.
2. Run run_checks for each editor that has checks, check_faces if the project has faces, and check_model for
   any model the unsaved changes touch.
3. Report the problems grouped by editor, errors first, with the file and object each is in.
Don't change anything.",
    },
];
