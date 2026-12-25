# havok-behavior-tools: the tools of the Behavior Editor

`ed-havok/src/behavior_tools` and `ui/src/editors/behavior/tools`: Search, Mass Edit, Changes, Bookmarks, Templates, Variable Assignment and
Problems. C#: `HavokBehaviorSearchTool.cs`, `HavokMassEdit*.cs`, `HavokBehaviorChangesTool.cs`, `HavokBehaviorBookmarksTool.cs`,
`HavokBehaviorTemplatesTool.cs`, `HavokVariableAssignment*.cs` and `HavokBehaviorProblemsTool.cs`. What they do to a file is in
`behavior_ops`; what is compared and checked is in `behavior_core`.

## Where

- `scans.rs`: Search and Problems, which go through files in the background. The page has the results while the task still runs.
- `find.rs`: the objects that Variable Assignment and Mass Edit begin with, kept for each view and tool. Any edit makes them stale.
- `fields.rs`: which fields the objects have, and what an operator does to a value.
- `assign.rs`, `mass_edit.rs`: a plan is made after every change of the inputs and kept with an id. Applying takes that id, so what happens is
  what the page showed. One step per tool and use, also for several files.
- `templates.rs`: the templates of the app and the project. The page sends all inputs and gets the plan; applying plans again.
- `changes.rs`: the comparison with the game's file as rows. Reverting needs the `version` that the page has.
- `bookmarks.rs`: `behavior/bookmark/toggle` and `/remove`. They are saved in the project, not in the files, and aren't steps.
- `state.svelte.ts` has what was typed and chosen. It is there as long as the view, also when another tool is shown.
- `planning.svelte.ts`: plans one at a time, and not again after a failure until something changes.

`tests/fixtures/behavior_tools` has 540 plans of the C# app for Variable Assignment and Mass Edit in files of Elden Ring, Dark Souls 3 and
Sekiro (`parity-app/Generators/HavokBehaviorTools.cs`).

## Different on purpose

- The category States of Mass Edit finds states. C# looks for `hkbStateMachineStateInfo`, a class that they don't have, and finds none.
- In a condition a float is compared by the number that is shown, a reference only by its class, and a vector as `1, 2, 3, 4`.
- `hkPropertyBag` isn't an object that can be found. C# lists one for every object of the file.
- A text that is made empty where there was none is no change.
- The state that a template copies follows the category until the user picks one.
- Any edit makes what was found stale, as a whole. C# counts the objects that are gone.
- What was found and planned belongs to its view, so two views can have different ones. Bookmarks are the same in all.
- "Revert Values" is a button with an icon. The variables of the shown file are in a list below the name.

## To verify by hand

G76 in [PROGRESS](../PROGRESS.md).
