# core-mcp-tools-data

`sb-servers/src/mcp_host/data` registers 46 tools across eight groups. The same project, editor files,
selection, undo steps and save commands are shared by the application and connected clients.
Availability follows the existing MCP settings and the loaded project.

| Group | Operations |
| --- | --- |
| params | Inspect params, typed fields and row references, search, edit, duplicate or delete rows, run mass edits |
| text | Load languages, inspect, search and edit FMGs, change IDs, add and remove entries |
| gparams | Inspect and select groups, edit values by ID and time of day, add, move and delete values |
| materials | Inspect, select, edit or complete MTD and MATBIN entries using the editor's templates |
| faces | Resolve FACE_PARAM fields and check character data |
| projectiles | Search bullets, inspect linked spells and damage, simulate trajectories |
| sounds | Search sound banks, inspect events and samples, export WAV or WEM files |
| textures | Inspect containers, export textures and replace texture pixels with mip and format options |

The params group supplies `smithbox://params/{param}` and `smithbox://reference/mass-edit`.
The tools use the param editor's asset metadata, including enum labels and references. Selection alone
does not require edits. Operations that load a language, texture or parameter file outside the project
turn validate the original project and target again before editing. A pending live preview is withdrawn
before an edit calculates row indices or IDs. Each accepted batch is one undo step.

## Pictures

`mcp_host/captures` adds five tools. `render_icon` uses the game's icon layout. `render_texture` uses
the texture editor's current pixels. `render_model_thumbnail` uses the same untextured model preview
as the browser. `list_captures` and `compare_captures` share a store of the latest sixteen named
pictures for the running application. Giving an existing name replaces its picture. Names ignore case.

The returned PNG fits the requested side limit, 768 pixels by default. A named or saved picture keeps
the original size. Comparisons require equal sizes and use the largest RGB difference per pixel.
Changing only alpha does not count. Bounds include both ends of the changed area.

Publishing a file requires the user's file access setting. A staged export is discarded if preparation
fails or the project or permission changes before publication. The image store itself is in memory.
Sound export uses the editor's available decoders.

## Checks

Run `cargo test -p sb-servers --locked --lib --test mcp_host`. The loopback tests match the linked
C# tool schemas, defaults and argument order. `CoreMcpToolsData` in `parity-app/Generators/CoreMcpHost.cs`
generates a separate transcript of 33 calls against the same small Sekiro project used by the host.
The test makes explicit the extra enum metadata, translated mass edit report and named text undo
action supplied by the running editor. Other checks cover permission denial, whole-batch rollback,
repeated IDs at different times of day, material templates, real texture replacement and undo,
capture comparison and sound export. Model thumbnails also require an available GPU and preview
resources for the chosen game.
