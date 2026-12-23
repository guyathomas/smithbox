# core-mcp-host

`sb-servers/src/mcp_host`: the MCP server, with the tools that are always offered and `find_row_references`; `src/bridge`: the
program `smithbox-mcp`, shipped as `Smithbox.Mcp(.exe)` beside Smithbox, for clients that start a command. Specification:
map-core-2 §15.

## What it exports

```rust
mcp_host::start(&Arc<Host>, version);                                  // after app_host::start; returns at once
mcp_host::capture(env::args_os().skip(1), version, headless::host)     // before anything is loaded: Some(exit code) for --mcp-capture
// Query mcp/status -> McpStatus { running, url, error, bridge, groups }. No event tells of a change: ask again

trait ToolSource { group, tools, resources, is_available }             // registered as a service
trait EditorPart { name, id, require, history, words, .. }             // registered as a service
Tool, Kind, Hints, ToolCall, Reply, ToolError, ToolResult, Resource, Checked, Issue, GROUPS, EDITORS
```

The server follows the settings `Mcp_*` while it runs: it starts, stops, moves to another port, and tells its clients
(`tools/list_changed`) when a setting or the project changes what is offered. It has one thread with a small tokio runtime. Each
tool runs on a thread of its own, may wait and read files, and may panic.

## A later package adds its tools

In a module of its own, without a change to the host:

```rust
struct MapTools;
impl ToolSource for MapTools {
    fn group(&self) -> Option<&'static str> { Some("maps") }           // of GROUPS; None: always offered
    fn tools(&self) -> Vec<Tool> {
        vec![Tool::reads("get_map_entity", "Read a map object", "...")  // the C# program's texts, word for word
            .input("map", Kind::Text, "Map ID, e.g. m10_00_00_00.")
            .option("limit", Kind::Integer, 100, "At most this many. Default 100.")
            .runs(|call| {
                let map = call.trimmed("map").ok_or_else(|| ToolError::new("A map is required."))?;
                call.read(|project| Ok(json!({ "map": map })))          // null keys are left out
            })]
    }
}
r.service::<dyn ToolSource>(Arc::new(MapTools));
```

* A tool that changes something is `Tool::new(.., Hints::DESTRUCTIVE)`, begins with `call.require_edits()?` and edits in `call.edit(..)`
  through the editor's history, with an action whose name says what it did: the user can undo it, and `undo` shows the name.
  `require_file_access` is for files outside of the project and the game.
* `ToolError::new(text)` is what the client reads. Any other error (`?` on an `AppError`) only says that the tool failed, and is logged.
* Don't read files or wait inside `call.read` and `call.edit`: they lock the project.
* `Reply::picture(png, json)` is an image. The first package with one also brings `compare_captures`, `list_captures` and the store of 16
  named pictures (`McpCaptures.cs`, `McpImages.cs`; longest side 768 by default, 64 to 1536).
* `resources` gives reference texts (`smithbox://...`). The prompts in `prompts.rs` and the sentences in `instructions.rs` are complete
  and appear by themselves as soon as the tools they name exist. Tests there find a name that is written differently.

An editor registers what `get_status`, `undo`, `save`, `run_checks`, `compare_vanilla` and `revert_to_vanilla` need of it. `params.rs` is an
example with all of it. The rest has defaults that say so:

```rust
impl EditorPart for MapPart {
    fn name(&self) -> &'static str { "maps" }                          // of EDITORS
    fn id(&self) -> &'static str { "map" }                             // sb_contract::Editor::id
    fn require(&self, project: &Project) -> ToolResult<()> { .. }      // the C# program's text when it isn't enabled or loaded
    fn history(&self, project: &Project, call: &ToolCall) -> ToolResult<HistoryId> { .. }
    fn words(&self) -> (&'static str, &'static str) { ("map", "map(s)") }
    fn check(&self, call: &ToolCall) -> ToolResult<Checked> { .. }     // also compare, revert, not_saved, nothing_to_undo
}
```

**The text part** (`text.rs`) is still empty and lists what it has to do, with the C# lines.

## Not offered yet

The tools of the packages core-mcp-tools-data, -scripts and -scene, `query_maps`, `compare_captures`, `list_captures`; all five resources; the prompts
`edit_params`, `place_enemy` and `check_project`. The instructions say that only listed tools exist, and which editors have a part. A
tool that is asked for another editor answers that this version of Smithbox doesn't have its part yet.

## Different from the C# program

* A `Host` that isn't this computer, or an `Origin` that isn't, gets 403: a page in a browser could otherwise reach the server under its own
  name. The C# server checks neither.
* A port that is taken or wrong is also shown by `mcp/status`. It is tried again when the setting changes.
* `list_files` fails for the path of a file (C# lists the folder around it), and finds folders in any case. `list_aliases` doesn't take
  numbers or lists for a type.
* `undo` names the step after a whole param was reverted. After everything is undone, a param is no longer unsaved.
* Errors before a request reaches a tool have the same status and nearly always the same code, but rmcp's words. A request with another
  protocol version than its session's is answered.
* Clients of protocol 2026-07-28 have no session and hear of no changes, as in C#.
* The capture mode needs no window, and refuses a wrong port or number of minutes instead of taking the default.
* The bridge refuses `https`, as Smithbox doesn't speak it and it would need a TLS library. It ends when Smithbox was restarted meanwhile, so
  that the client starts it again; the C# one answers "Session not found" from then on.

## Bugs found in the C# program

* No check of `Host` and `Origin` (above), with edits and saving on by default.
* `list_files` lists the parent folder for the path of a file, without sources.
* Reverting a whole param makes a step without a name, and params stay unsaved after everything is undone.
* `get_file_info` promises the textures of a TPF and lists none, and calls a loose file an archive's when loose files are preferred. (Rust says
  loose, and lists no textures either.)
* The bridge sends one request after the other: during a long call nothing else gets through, not even its cancellation. When the input ends at
  once, the error that Smithbox can't be reached is lost.

## To check

1. Settings > System > MCP Server isn't in the window yet: close Smithbox, set `"Mcp_Enable_Server": true` in `Configuration/Configuration.json` of its
   app data and start it. The log says "The MCP server is running at http://127.0.0.1:22730/mcp."
2. Connect a client by the address `http://127.0.0.1:22730/mcp` (Streamable HTTP); to look around without an assistant,
   `npx @modelcontextprotocol/inspector`. Or one that starts a command:
   `{ "mcpServers": { "smithbox": { "command": "<folder>\\Smithbox.Mcp.exe", "args": ["--port", "22730"] } } }`.
3. Ask it for the status, for what uses a param row, and to compare a param with the game's. Let it revert a row, and undo that in Smithbox.
4. On Windows: no question by the firewall comes up, since only this computer is listened to.
5. `Smithbox.exe --mcp-capture ER --game-data game_data.txt` with a real game: `mcp-capture.log` in `%TEMP%\Smithbox MCP Capture` says when it
   is ready. Nothing changes in the game's folder, the settings and the list of projects.
