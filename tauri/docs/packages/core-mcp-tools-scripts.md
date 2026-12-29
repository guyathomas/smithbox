# core-mcp-tools-scripts

The optional loopback MCP service registers 86 tools for ten groups under
`sb-servers/src/mcp_host/scripts`. The normal project, editor and permission
checks apply. Opening a file or selecting an object uses the editor's own
view. Reading an animation or inspecting a cutscene does not require
replacing another open document.

| Group | Tools | Editor operations |
| --- | ---: | --- |
| animations | 4 | List characters and clips, inspect motion and sample bones |
| behaviors | 25 | Inspect graphs, edit variables, events and objects, work with states, apply editor templates |
| bhv | 7 | Read packed behavior records, follow references, edit typed fields |
| cutscenes | 8 | Inspect cuts, events, resources and keyframes, edit timeline data |
| emevd | 9 | Read events and instructions, edit arguments and event structure |
| esd | 9 | Inspect groups and states, edit commands, arguments and transitions |
| fx | 6 | Browse effect banks, inspect node actions and uses, edit values |
| havok | 4 | Inspect Havok files and objects, edit fields |
| lua | 7 | Browse scripts, read source, replace text and check syntax |
| timeacts | 7 | Inspect animations and events, edit timing and parameters |

The three reference resources use the loaded game's catalogues. They are
`smithbox://emevd/instructions`, `smithbox://esd/{kind}` and
`smithbox://timeacts/events`. Each group follows its own MCP setting and
the corresponding editor's availability.

## Editing

Script edits operate on the editor's actual documents and undo stacks.
Operations spanning a file read revalidate the project and target before
making a change. Compound edits check every requested value first and use
the editor's history actions for rollback and redo. Format-specific checks,
vanilla comparisons and reverts are shared with the editors. A Lua undo
may name one script in a binder. It can cross individually identified edits
to other scripts, while a compound or structural action forms a barrier.
Saving still writes the binder as a whole.

## Checks

Run `cargo test --locked -p sb-servers --lib --test mcp_host`. The loopback
tests in `tests/mcp_scripts` compare schemas and argument ordering to the
linked C# catalogue. They exercise real editor loads and selections,
permission changes, invalid input, undo and project-specific lookups. The
Lua binder case edits two scripts, undoes the first, saves, then reads both
back. The FX test checks grouped edits against a real FXR3 example.
