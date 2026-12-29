# core-mcp-tools-scene

The optional MCP service exposes 28 tools under
`crates/sb-servers/src/mcp_host/scene`. The loaded project and each group's
MCP settings determine which tools are available. Editing requires the
existing edit permission. Writing a capture to disk requires file access.

| Group | Operations |
| --- | --- |
| maps | List and load maps, browse and select entities, query maps, inspect types and fields, set fields, duplicate, create, delete and change entity types |
| models | List files and models, read or check a FLVER, select a model, edit typed object properties |
| Editor pictures | Render a map, model, graphics param, behavior, Lua, Time Act, FX, cutscene, animation, FaceGen character or projectile |

Map and model edits use the editors' own history actions. A batch resolves
field paths, indexed entries and value types before the first edit.
Duplicate keys and invalid array indexes fail the request. A read of an
unloaded model leaves the open view unchanged. A repeated tool edit of
the current model keeps its selection and undo history.

If several model containers share a name, pass the relative `path` returned
by `list_models` as `file`. A map comparison or revert by name requires one
match across current and removed objects. An edit during the initial read
of the game's map invalidates the request.

## Captures

A request uses the editor's mounted viewport when present. Otherwise it
opens a temporary viewport and releases it on every return path. The
capture prepares the target, waits for a drawable scene and checks the
lease and selected document again after GPU readback. The rendering
context owns a private camera with the requested aspect ratio. An orbit
can frame the selected object or scene. A position and target together
set an explicit camera. A cutscene without a requested camera follows its
own shot and field of view. With no camera options, an open animation,
behavior, Lua or Time Act viewport keeps its framing. A detached player
and the GPARAM map fit the subject using the current orientation.

A capture can select a file or clip and load a map. It restores temporary
playback and lighting overrides without overwriting a newer user choice.
Nested loads check for disconnects and the capture timeout. Cleanup can still
release a temporary viewport when a request is cancelled.
MCP playback captures serialize access to the editor state. Images,
resize limits, named comparisons and exports use the shared
[image service](core-mcp-tools-data.md).

## Checks

The loopback tests in `crates/sb-servers/tests/mcp_scene` compare tool
schemas and argument ordering against the linked C# catalog. They use
generated MSBs, binders and editor assets to exercise selection, typed
edits, permission changes, undo and detached GPU rendering.

```sh
SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p sb-servers --test mcp_host mcp_scene -- --test-threads=1
cargo test --locked -p sb-servers --lib
```

These checks require a Vulkan adapter for GPU cases. A software adapter
works on Linux. They do not establish visual parity for every game asset
or native graphics driver.
