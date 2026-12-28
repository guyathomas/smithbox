//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_maps",
            "List maps",
            "Lists the project's maps: ID (e.g. m10_00_00_00), Smithbox's name for it, and \
                whether it is loaded in the Map Editor, loading, or has unsaved changes. Map \
                objects can only be read or edited once the map is loaded.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only maps whose ID or name contains this text.")
        .option("loadedOnly", Kind::Flag, false, "Only maps that are loaded. Default false.")
        .runs(list_maps),
        Tool::new(
            "load_map",
            "Load a map",
            "Loads a map in the Map Editor (as the Map List does) and waits until it is ready, \
                up to 2 minutes. Large maps can take a while. Already loaded maps return at once.",
            Hints { idempotent: Some(true), read_only: Some(false), ..Hints::ADDITIVE },
        )
        .input("map", Kind::Text, "Map ID, e.g. m10_00_00_00.")
        .runs(load_map),
        Tool::reads(
            "list_map_entities",
            "List map objects",
            "Lists the parts, regions and events of a loaded map: name (used by the other map \
                tools), kind, MSB type (e.g. Enemy, Asset, Treasure), and for parts the model and \
                entity ID.",
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .option("kind", Kind::Text, "all", "'parts', 'regions', 'events' or 'all'. Default 'all'.")
        .option("type", Kind::Text, Value::Null, "Optional: only this MSB type (e.g. Enemy, Asset, Collision).")
        .option("nameFilter", Kind::Text, Value::Null, "Optional: only objects whose name or model contains this text.")
        .option("offset", Kind::Integer, 0, "Objects to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 200, "Objects to return, at most 500. Default 200.")
        .runs(list_map_entities),
        Tool::reads(
            "get_map_entity",
            "Get a map object",
            "All fields of a part, region or event. Nested objects and arrays are expanded; \
                vectors are 'x, y, z'. Field paths for set_map_entity_fields are the keys joined \
                with '.', with [i] for array items.",
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("name", Kind::Text, "Object name from list_map_entities.")
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when a name is used in more than one.",
        )
        .runs(get_map_entity),
        Tool::new(
            "set_map_entity_fields",
            "Set map object fields",
            "Sets fields of a part, region or event, as one undoable edit. Paths as in \
                get_map_entity, e.g. 'Position', 'EntityID', 'EntityGroupIDs[2]', 'Unk1.SomeField'. \
                Vectors take 'x, y, z'; enums take a name or number; true/false for bools. Setting \
                'Name' renames the object.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("name", Kind::Text, "Object name from list_map_entities.")
        .input(
            "values",
            Kind::TextMap,
            "Field path to new value, e.g. {\"Position\": \"10, 0, -5\", \"EntityID\": \"10001234\"}.",
        )
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when a name is used in more than one.",
        )
        .runs(set_map_entity_fields),
        Tool::new(
            "duplicate_map_entity",
            "Duplicate a map object",
            "Copies a part, region or event in the same map, as one undoable edit. The copy \
                gets a new name (its instance number goes up) and its entity ID is cleared. Returns \
                the copy's name; use set_map_entity_fields to move or change it.",
            Hints::ADDITIVE,
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("name", Kind::Text, "Object name from list_map_entities.")
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when a name is used in more than one.",
        )
        .runs(duplicate_map_entity),
        Tool::reads(
            "select_map_entity",
            "Show a map object",
            "Selects a part, region or event in the Map Editor and frames it in the viewport, \
                to show it to the user. Changes no data.",
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("name", Kind::Text, "Object name from list_map_entities.")
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when a name is used in more than one.",
        )
        .runs(select_map_entity),
        Tool::reads(
            "list_map_entity_types",
            "List map object types",
            "Lists the part, region and event types the project's game can create (what \
                create_map_entity and change_map_entity_type take).",
        )
        .runs(list_map_entity_types),
        Tool::new(
            "create_map_entity",
            "Create a map object",
            "Creates a part, region or event of a type (from list_map_entity_types) in a loaded \
                map, as one undoable edit, as the Map Editor's Create does: the type's default \
                values, a unique name (a part's from its model, with an instance number). Returns \
                its name; use set_map_entity_fields to fill it in.",
            Hints::ADDITIVE,
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("type", Kind::Text, "Type name, e.g. 'Enemy', 'Asset', 'SpawnPoint', 'Treasure'.")
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when the type name is in more than one.",
        )
        .option("model", Kind::Text, Value::Null, "Optional, parts: the model name, e.g. 'c2010' or 'AEG099_001'.")
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: position 'x, y, z' in the map's space. Default: the origin.",
        )
        .runs(create_map_entity),
        Tool::new(
            "delete_map_entities",
            "Delete map objects",
            "Deletes parts, regions and/or events of a loaded map by name, as one undoable \
                edit. When other objects refer to them by name, the call fails and lists those \
                references, unless clearReferences is true (then they are emptied in the same \
                edit).",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("names", Kind::Texts, "Object names from list_map_entities.")
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when a name is used in more than one.",
        )
        .option(
            "clearReferences",
            Kind::Flag,
            false,
            "Optional: empty the references other objects have to them. Default false.",
        )
        .runs(delete_map_entities),
        Tool::new(
            "change_map_entity_type",
            "Change a map object's type",
            "Changes a part's, region's or event's type within its kind (e.g. Enemy to \
                DummyEnemy), as one undoable edit. Fields both types have are kept; the others take \
                the new type's defaults.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .input("name", Kind::Text, "Object name from list_map_entities.")
        .input("type", Kind::Text, "The new type, from list_map_entity_types (same kind).")
        .option(
            "kind",
            Kind::Text,
            Value::Null,
            "Optional: 'parts', 'regions' or 'events', when the name is used in more than one.",
        )
        .runs(change_map_entity_type),
        Tool::reads(
            "query_maps",
            "Search every map",
            "Searches the objects of every map in the project (maps need not be loaded), as the \
                Map Editor's Map Query tool does. Every filter is optional; text filters match part \
                of the text, '|' means OR and '+' means AND (e.g. name 'c1000|c1010'). With \
                'field', the match is on that field's value: give 'value' and a 'comparison'. \
                Returns the map, object and, for field searches, the field and value that matched. \
                Slow on a whole game: narrow it with 'map' when you can.",
        )
        .option("map", Kind::Text, Value::Null, "Optional: map ID filter (e.g. m10_00 or m60_4).")
        .option("category", Kind::Text, "all", "'all', 'parts', 'regions' or 'events'. Default 'all'.")
        .option("type", Kind::Text, Value::Null, "Optional: MSB type filter (Enemy, Asset, Treasure, ...).")
        .option("name", Kind::Text, Value::Null, "Optional: object name filter.")
        .option("field", Kind::Text, Value::Null, "Optional: field name filter (e.g. EntityID, ModelName, NPCParamID).")
        .option(
            "value",
            Kind::Text,
            Value::Null,
            "The value to compare the field with. Without 'field', matches any field's value.",
        )
        .option(
            "comparison",
            Kind::Text,
            "contains",
            "contains, equals, notEquals, less, lessOrEqual, greater, greaterOrEqual or \
                between. Default contains.",
        )
        .option("value2", Kind::Text, Value::Null, "between only: the upper bound.")
        .option("exact", Kind::Flag, false, "Text filters match whole text, not part of it. Default false.")
        .option("ignoreDummies", Kind::Flag, false, "Skip dummy parts (DummyEnemy, DummyAsset). Default false.")
        .option("limit", Kind::Integer, 200, "Most results, at most 2000. Default 200.")
        .runs(query_maps),
    ]
}
