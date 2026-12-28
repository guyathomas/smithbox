//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_behavior_files",
            "List behavior binders",
            "Lists the project's behavior binders (*.behbnd, e.g. c0000, c2010; in Bloodborne \
                chr/cNNNN.anibnd, which also hold the clips: saving writes the graph files back \
                into the anibnd) and whether they have unsaved changes. Not for AC6, whose \
                behaviors use FromSoftware's .bhv format: use list_bhv_files.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only binders whose name contains this text.")
        .runs(list_behavior_files),
        Tool::reads(
            "list_behavior_graphs",
            "List the graphs in a behavior binder",
            "Lists the behavior graph files in a binder (internal paths, used by the other \
                behavior tools), with whether each is loaded or modified.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files, e.g. c0000.")
        .option("allFiles", Kind::Flag, false, "Include the binder's other Havok files too. Default false.")
        .runs(list_behavior_graphs),
        Tool::reads(
            "get_behavior_names",
            "Behavior name tables",
            "A behavior graph's name tables, by index: events, variables, character properties \
                or animations. Integer fields such as m_eventId or m_variableIndex refer to these.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("table", Kind::Text, "'events', 'variables', 'properties' or 'animations'.")
        .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
        .runs(get_behavior_names),
        Tool::reads(
            "list_behavior_nodes",
            "List behavior objects",
            "Lists the objects of a behavior graph: node reference (used by the other behavior \
                tools: the object's name, 'Class:Name' when a name is shared, '#n' for repeats, or \
                'Class#n' for an unnamed object), class (e.g. hkbStateMachine, hkbClipGenerator, \
                CustomManualSelectorGenerator) and name.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .option("class", Kind::Text, Value::Null, "Optional: only objects of a class whose name contains this text.")
        .option("nameFilter", Kind::Text, Value::Null, "Optional: only objects whose name contains this text.")
        .option("includeUnnamed", Kind::Flag, false, "Include unnamed objects (binding sets, data). Default false.")
        .option("offset", Kind::Integer, 0, "Objects to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 300, "Objects to return, at most 1000. Default 300.")
        .runs(list_behavior_nodes),
        Tool::reads(
            "get_behavior_node",
            "Read a behavior object",
            "The fields of a behavior object. Value fields show their value; fields pointing at \
                other objects show that object's node reference ('-> ...'), which get_behavior_node \
                can read in turn; lists are expanded. For a state machine, its states (ID and name) \
                are listed too, and the objects referencing this one.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("node", Kind::Text, "Node reference from list_behavior_nodes.")
        .runs(get_behavior_node),
        Tool::new(
            "set_behavior_node_fields",
            "Set behavior object fields",
            "Sets value fields of a behavior object, as one undoable edit: 'm_field' or \
                'm_list[2]'. Numbers, enums by name or number, true/false, strings, and vectors as \
                'x, y, z, w'. Fields pointing at other objects can't be set here.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("node", Kind::Text, "Node reference from list_behavior_nodes.")
        .input(
            "values",
            Kind::TextMap,
            "Field to new value, e.g. {\"m_playbackSpeed\": \"1.2\", \"m_enable\": \"false\"}.",
        )
        .runs(set_behavior_node_fields),
        Tool::reads(
            "select_behavior_file",
            "Show a behavior graph",
            "Opens a behavior graph in the Behavior Editor and, when it is already open there, \
                selects an object in its outline, to show it to the user. Changes no data.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .option("node", Kind::Text, Value::Null, "Optional: node reference to select.")
        .runs(select_behavior_file),
        Tool::new(
            "add_behavior_event",
            "Add a behavior event",
            "Adds an event to a behavior graph's event table (its name and event info), as one \
                undoable edit. Transitions fire on events; the action script raises them by name \
                (e.g. ExecEvent(\"W_MyAction\")). Returns the event's index.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("name", Kind::Text, "The new event's name, e.g. W_MyAction.")
        .runs(add_behavior_event),
        Tool::new(
            "add_behavior_variable",
            "Add a behavior variable",
            "Adds a variable to a behavior graph (name, info, bounds when the file has them, \
                initial value), as one undoable edit. Types: bool, int8, int16, int32, real, \
                pointer, vector3, vector4, quaternion. Returns the variable's index. Variables \
                drive object fields through bind_behavior_variable.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("name", Kind::Text, "The new variable's name.")
        .input("type", Kind::Text, "The variable type, e.g. 'int32' or 'real'.")
        .option(
            "initialValue",
            Kind::Number,
            0,
            "Initial value (numbers; vectors and pointers start at zero). Default 0.",
        )
        .runs(add_behavior_variable),
        Tool::new(
            "delete_behavior_name",
            "Delete a behavior event or variable",
            "Deletes an event or a variable, as one undoable edit. Deleting an event removes \
                the transitions on it, sets other fields naming it to -1 and moves later event \
                indices down; deleting a variable removes its bindings and moves later variable \
                indices down. Scripts naming it are not changed.",
            Hints::DESTRUCTIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("table", Kind::Text, "'event' or 'variable'.")
        .input("name", Kind::Text, "The event or variable: its name (name#n for a repeated name) or index.")
        .runs(delete_behavior_name),
        Tool::new(
            "new_behavior_action",
            "Add a new action state",
            "The Behavior Editor's New Action, as one undoable edit: a new state in the \
                template state's state machine, holding a copy of the template's selector \
                (CustomManualSelectorGenerator) retargeted to a new animation ID (its clips become \
                aCCC_<animId>), plus an event and a wildcard transition on it into the new state, \
                copied from the template's own wildcard. Pick a template state that behaves like \
                the new action (e.g. an existing attack). Returns the new state, selector and \
                clips.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("template", Kind::Text, "The template: a state, or any object inside one (its selector or a clip).")
        .input("stateName", Kind::Text, "The new state's name.")
        .input("selectorName", Kind::Text, "The new selector's name.")
        .input("animId", Kind::Long, "The new animation ID (the number after the category, e.g. 3999 for a000_003999).")
        .option(
            "newEvent",
            Kind::Text,
            Value::Null,
            "Optional: a new event to create for the wildcard, e.g. W_MyAction.",
        )
        .option(
            "event",
            Kind::Text,
            Value::Null,
            "Optional: an existing event (name or index) for the wildcard, instead of newEvent.",
        )
        .option("addWildcard", Kind::Flag, true, "Add the wildcard transition into the new state. Default true.")
        .runs(new_behavior_action),
        Tool::new(
            "clone_behavior_state",
            "Clone a behavior state",
            "Copies a state into the same state machine with a new name and the next free state \
                ID, as one undoable edit. Its outgoing transitions are copied; transitions into it \
                aren't (add them with add_behavior_transition). Objects it shares with other states \
                stay shared unless copyShared.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("state", Kind::Text, "The state to copy (node reference).")
        .input("name", Kind::Text, "The new state's name.")
        .option("copyShared", Kind::Flag, false, "Copy objects the state shares with others too. Default false.")
        .runs(clone_behavior_state),
        Tool::new(
            "add_behavior_transition",
            "Add a behavior transition",
            "Adds a transition on an event into a state, as one undoable edit: from one state, \
                or from any state of the machine (a wildcard, when fromState is omitted). The \
                transition copies one from the same list (keeping its blend effect shared). With \
                newEvent the event is created in the same edit.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .option(
            "stateMachine",
            Kind::Text,
            Value::Null,
            "The state machine (node reference). Optional when fromState is given.",
        )
        .option(
            "fromState",
            Kind::Text,
            Value::Null,
            "Optional: the state the transition leaves from; omit for a wildcard.",
        )
        .option("toState", Kind::Text, Value::Null, "The target state: its ID or its name in the machine.")
        .option("event", Kind::Text, Value::Null, "Optional: an existing event (name or index).")
        .option("newEvent", Kind::Text, Value::Null, "Optional: a new event to create, instead of event.")
        .runs(add_behavior_transition),
        Tool::new(
            "duplicate_behavior_generator",
            "Duplicate a selector or state machine",
            "Copies a selector (CustomManualSelectorGenerator, hkbManualSelectorGenerator) or \
                state machine where it is held, as one undoable edit: at the end of the selector \
                list holding it, or in a new state (next free ID, the original's outgoing \
                transitions) when a state holds it. A CustomManualSelectorGenerator given animId \
                has its clips copied and retargeted. When the object is held in several places, \
                pick one with placement (the error lists them).",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("node", Kind::Text, "The selector or state machine (node reference).")
        .input("name", Kind::Text, "The copy's name.")
        .option("stateName", Kind::Text, Value::Null, "The new state's name, when a state holds the object.")
        .option(
            "animId",
            Kind::Long,
            Value::Null,
            "Optional: a new animation ID for a CustomManualSelectorGenerator copy.",
        )
        .option("copyShared", Kind::Flag, false, "Copy objects shared with the rest of the file too. Default false.")
        .option("placement", Kind::Integer, 0, "Which place to copy into, when there are several. Default 0.")
        .runs(duplicate_behavior_generator),
        Tool::new(
            "add_behavior_clip",
            "Add a clip to a selector",
            "Adds a clip (hkbClipGenerator) to a CustomManualSelectorGenerator for an animation \
                category, as one undoable edit: aCCC_<the selector's animId>. It copies a clip of \
                the selector (or the template clip given), and takes the animation's internal ID \
                from a clip of the same animation or a new animation name entry (DS3: the character \
                file's list, in the same edit).",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("selector", Kind::Text, "The CustomManualSelectorGenerator (node reference).")
        .option(
            "category",
            Kind::Long,
            Value::Null,
            "Optional: the category (the aCCC part, e.g. 0 or 30); default the one after the \
                selector's highest.",
        )
        .option("template", Kind::Text, Value::Null, "Optional: a clip to copy settings from (node reference).")
        .runs(add_behavior_clip),
        Tool::new(
            "add_behavior_modifier",
            "Add a modifier",
            "Adds a modifier to the end of a modifier list (hkbModifierList), as one undoable \
                edit: a copy of a template modifier, named uniquely. The template is an existing \
                modifier (node reference), or a modifier class name, which copies the first \
                modifier of that class in the file.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("modifierList", Kind::Text, "The hkbModifierList (node reference).")
        .input("template", Kind::Text, "A modifier node reference, or a modifier class name.")
        .runs(add_behavior_modifier),
        Tool::new(
            "bind_behavior_variable",
            "Bind a variable to a field",
            "Makes a variable drive one of an object's own value fields (a variable binding), \
                as one undoable edit. A field already bound has its binding changed. The object \
                gets a binding set if it has none.",
            Hints::ADDITIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("node", Kind::Text, "The object (node reference).")
        .input("field", Kind::Text, "The field to drive, e.g. m_playbackSpeed.")
        .input("variable", Kind::Text, "The variable: its name or index.")
        .runs(bind_behavior_variable),
        Tool::new(
            "link_behavior_node",
            "Link an object into a field",
            "Points a reference field of an object at another existing object, or adds it to a \
                reference list (at the end, or at index), as one undoable edit: e.g. a state's \
                m_generator to a selector, or a selector's m_generators to an existing clip. The \
                child must be of a type the field holds. Inserting into a selector's m_generators \
                before the end moves the indices of the later entries.",
            Hints::DESTRUCTIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("parent", Kind::Text, "The object holding the field (node reference).")
        .input("field", Kind::Text, "The field, e.g. m_generator or m_generators.")
        .input("child", Kind::Text, "The object to link (node reference).")
        .option("index", Kind::Integer, -1, "For a list: where to insert. Default the end.")
        .runs(link_behavior_node),
        Tool::new(
            "unlink_behavior_node",
            "Unlink an object",
            "Removes one reference from a parent to a child (its list entry, or the field set \
                to null), as one undoable edit. An object no longer referenced from anywhere leaves \
                the file.",
            Hints::DESTRUCTIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("parent", Kind::Text, "The parent (node reference).")
        .input("child", Kind::Text, "The child (node reference).")
        .runs(unlink_behavior_node),
        Tool::new(
            "delete_behavior_objects",
            "Delete behavior objects",
            "Deletes objects, as one undoable edit: selectors, state machines and clips from \
                every place they are held (a selector list entry, or the state holding them, with \
                the transitions into it); a state (when it alone holds its generator); modifiers \
                from their lists; transitions. The start state or a machine's only state can't be \
                deleted.",
            Hints::DESTRUCTIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("nodes", Kind::Texts, "The objects (node references).")
        .runs(delete_behavior_objects),
        Tool::reads(
            "list_behavior_scripts",
            "List a behavior graph's scripts",
            "The HKS action scripts paired with a behavior graph (its own X.hks and its \
                character's cXXXX*.hks), with line counts, functions, unsaved changes and whether \
                each can be saved. Vanilla scripts are decompiled, which can take a few seconds the \
                first time.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .runs(list_behavior_scripts),
        Tool::reads(
            "get_behavior_script",
            "Read a behavior script",
            "A paired HKS script's text with line numbers, in pages of lines; or, with find, \
                the lines containing a text (e.g. an event name such as W_AttackRightLight1) and \
                the function each is in.",
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("script", Kind::Text, "Script name from list_behavior_scripts, e.g. c0000.hks.")
        .option("find", Kind::Text, Value::Null, "Optional: only lines containing this text.")
        .option("startLine", Kind::Integer, 1, "First line to return (1-based). Default 1.")
        .option("lineCount", Kind::Integer, 2000, "Lines to return, at most 2000. Default 2000.")
        .runs(get_behavior_script),
        Tool::new(
            "edit_behavior_script",
            "Edit a behavior script",
            "Changes a paired HKS script, as one undoable edit in the Behavior Editor: replace \
                an exact piece of text (must occur once unless all), or give text to replace the \
                whole script. Saved with the behaviors (save 'behaviors'), as Shift-JIS source \
                text.",
            Hints::DESTRUCTIVE,
        )
        .input("binder", Kind::Text, "Binder name from list_behavior_files.")
        .input("file", Kind::Text, "Graph file from list_behavior_graphs.")
        .input("script", Kind::Text, "Script name from list_behavior_scripts.")
        .option("find", Kind::Text, Value::Null, "The exact text to replace (without the line-number prefix).")
        .option("replace", Kind::Text, Value::Null, "The new text for find.")
        .option("all", Kind::Flag, false, "Replace every occurrence of find. Default false.")
        .option("text", Kind::Text, Value::Null, "Optional: the whole new script, instead of find/replace.")
        .runs(edit_behavior_script),
        Tool::reads(
            "list_behavior_templates",
            "List behavior templates",
            "Lists the Behavior Editor's templates for this game (built-in and the project's \
                own): name, kind (Category: register an animation category on matching selectors; \
                State: copy a template state for a run of IDs), the file it is for, its inputs with \
                defaults and ranges, and its ID groups.",
        )
        .runs(list_behavior_templates),
        Tool::new(
            "apply_behavior_template",
            "Plan or apply a behavior template",
            "Plans a behavior template on a graph, as the Behavior Editor's Templates tool \
                does, and with apply=true makes it (one undoable edit; undo('behaviors')). Without \
                apply it only returns the plan: for a Category template, each animation ID and the \
                selectors that get the clip; for a State template, each new state with its \
                animation and events. Read the plan before applying.",
            Hints { idempotent: Some(false), ..Hints::ADDITIVE },
        )
        .input("template", Kind::Text, "Template name from list_behavior_templates.")
        .option(
            "binder",
            Kind::Text,
            Value::Null,
            "Binder, e.g. c0000. Default the template's file (e.g. c0000 for c0000.hkx).",
        )
        .option(
            "file",
            Kind::Text,
            Value::Null,
            "Optional: the graph file. Default the template's file (e.g. c0000.hkx).",
        )
        .option(
            "category",
            Kind::Integer,
            Value::Null,
            "The animation category to add (e.g. 400 for a400_…). Default the template's.",
        )
        .option(
            "reference",
            Kind::Integer,
            Value::Null,
            "Category templates: the reference category whose clips are copied (and, with \
                fromReference, whose IDs are used). Default the template's.",
        )
        .option(
            "fromReference",
            Kind::Flag,
            false,
            "Category templates: take the IDs from every animation the reference category has, \
                instead of the groups.",
        )
        .option(
            "groups",
            Kind::Texts,
            Value::Null,
            "Category templates: the groups to use, by name. Default the groups the template has on.",
        )
        .option("firstId", Kind::Integer, Value::Null, "State templates: the first new ID. Default the template's.")
        .option("count", Kind::Integer, Value::Null, "State templates: how many states. Default the template's.")
        .option("step", Kind::Integer, Value::Null, "State templates: the ID step. Default the template's.")
        .option(
            "templateState",
            Kind::Text,
            Value::Null,
            "State templates: the template state to copy, by name. Default the one the tool picks.",
        )
        .option("apply", Kind::Flag, false, "true to make the change; false (default) only returns the plan.")
        .runs(apply_behavior_template),
    ]
}
