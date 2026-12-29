# core-mcp-host

`sb-servers/src/mcp_host`: the MCP server, with the tools that are always offered and `find_row_references`; `src/bridge`: the
program `smithbox-mcp`, shipped as `Smithbox.Mcp(.exe)`, for clients that start a command.

## What it exports

```rust
mcp_host::start(&Arc<Host>, version);  // after app_host::start; returns at once
mcp_host::capture(env::args_os().skip(1), version, headless::host)  // before anything is loaded: Some(exit code) for --mcp-capture
// Query mcp/status -> McpStatus { running, url, error, bridge, groups }. No event tells of a change: ask again

trait ToolSource { group, tools, resources, is_available }  // registered as a service
trait EditorPart { name, id, require, history, words, .. }  // registered as a service
Tool, Kind, Hints, ToolCall, Reply, ToolError, ToolResult, Resource, Checked, Issue, GROUPS, EDITORS
Limits { wait, request, sessions }  // a shared value, for tests that can't wait 30 s
```

The server follows the settings `Mcp_*` while it runs, and tells its clients (`tools/list_changed`) when a setting or the project changes
what is offered. It has one thread with a small tokio runtime. Each tool runs on a thread of its own, may wait and read files, and may
panic.

## Registering editor tools

In a module of its own, without a change to the host:

```rust
struct MapTools;
impl ToolSource for MapTools {
    fn group(&self) -> Option<&'static str> { Some("maps") }  // of GROUPS; None: always offered
    fn tools(&self) -> Vec<Tool> {
        vec![Tool::reads("get_map_entity", "Read a map object", "...")  // the C# program's texts, word for word
            .input("map", Kind::Text, "Map ID, e.g. m10_00_00_00.")
            .option("limit", Kind::Integer, 100, "At most this many. Default 100.")
            .runs(|call| {
                let map = call.trimmed("map").ok_or_else(|| ToolError::new("A map is required."))?;
                call.read(|project| Ok(json!({ "map": map })))  // null keys are left out
            })]
    }
}
r.service::<dyn ToolSource>(Arc::new(MapTools));
```

* A tool that changes something is `Tool::new(.., Hints::DESTRUCTIVE)`, begins with `call.require_edits()?` and edits in `call.edit(..)`
  through the editor's history, with an action that has a name: the user can undo it.
  `require_file_access` is for files outside of the project and the game.
* `call.read` and `call.edit` wait 30 s for the project. When they get it, they look again whether the client still wants the answer, the
  server is on, edits are allowed and the same project is selected. `call.host()` does none of that: don't edit with it.
* `ToolError::new(text)` is what the client reads. Any other error (`?` on an `AppError`) only says that the tool failed, and is logged.
* Don't read files or wait inside `call.read` and `call.edit`: they lock the project.
* `Reply::picture(png, json)` is an image. The first package with one also brings `compare_captures`, `list_captures` and the store of 16
  named pictures (`McpCaptures.cs`, `McpImages.cs`).
* `resources` gives reference texts (`smithbox://...`). The prompts in `prompts.rs` and the sentences in `instructions.rs` are complete
  and appear by themselves as soon as the tools they name exist.

An editor registers what the tools for all editors need of it. What it leaves out has defaults that say so:

```rust
impl EditorPart for MapPart {
    fn name(&self) -> &'static str { "maps" }  // of EDITORS
    fn id(&self) -> &'static str { "map" }  // sb_contract::Editor::id
    fn require(&self, project: &Project) -> ToolResult<()> { .. }  // the C# program's text when it isn't enabled or loaded
    fn history(&self, project: &Project, call: &ToolCall) -> ToolResult<HistoryId> { .. }
    fn words(&self) -> (&'static str, &'static str) { ("map", "map(s)") }
    fn check(&self, call: &ToolCall) -> ToolResult<Checked> { .. }  // also compare, revert, not_saved, nothing_to_undo
}
```

## Registered providers

The full catalogue has 179 tools. The MCP settings and loaded editors determine which ones appear for a project.
The host also supplies the prompts `edit_params`, `place_enemy` and `check_project`.

* [Data](core-mcp-tools-data.md) covers params, text, GPARAM, materials, faces, projectiles, sounds and textures.
  It also registers param reference resources, image comparisons and the named capture list.
* [Scripts](core-mcp-tools-scripts.md) covers ten editors and the EMEVD, ESD and Time Act reference resources.
* [Scenes](core-mcp-tools-scene.md) covers map queries and edits, FLVER inspection and editing, and eleven editor
  viewport captures.

Text actions use the active Text Editor view's history. A tool that reads a language or file before editing rechecks
the original project when it returns to the editor.

## Different from the C# program

"Bug" marks what is wrong in the C# program.

* A `Host` or `Origin` that isn't this computer gets 403, before the rest is read. Bug: C# checks neither, so that a page in a browser can
  reach the server under its own name, with edits and saving on by default.
* The rest of a request has 10 s after its headers, then comes 408 (C#: 5 s without 240 bytes a second). With more than 1,000 sessions the
  one that nobody used for the longest time ends (C#: 10,000).
* While the project is held, a client that asks for the tools gets the last known list after 2 s. Whatever waits when the server is turned off
  does nothing; C# still does it.
* A port that is taken or wrong is also shown by `mcp/status`.
* `list_files` finds folders in any case, and fails for the path of a file. Bug: C# lists the folder around it, without sources.
  `list_aliases` doesn't take numbers or lists for a type.
* `read_file` reads only the asked part of a file that isn't compressed; an offset ends at 2 GB, as in C#. What has to be read as a whole
  (DCX, containers, the project's copy to compare it) is refused above 2 GB with a text. C# fails for every file of that size.
* `get_file_info` says that a file is loose when loose files are preferred. Bug: C# says that it is an archive's. Both promise the textures of a TPF
  and list none.
* Bug: in C#, a step that reverts a whole param or a text has no name for `undo`, and params stay unsaved after everything is undone.
* Bug: C# compares texts of another than the primary language with nothing ("The game has no such FMG."), and all entries with one ID with the
  game's last one, so that reverting the FMG changes texts nobody edited. Here each language has the game's file, read when it is asked for,
  and entries with one ID are compared in pairs. A damaged file is named, and comparing needs the editor to be enabled, too.
* Errors before a request reaches a tool have the same status and nearly always the same code, but rmcp's words. A request with another version
  than its session's is answered.
* The capture mode needs no window, and refuses a wrong port or number of minutes.
* The bridge sends `tools/call` and `resources/read` one after the other, as in C#, but everything else beside them. Bug: with the C# one, not
  even a cancellation gets through during a call, and the error that Smithbox can't be reached is lost when the input ends at once.
* The bridge refuses `https`, which would need a TLS library. It ends when Smithbox was restarted meanwhile, so that the client starts it
  again; the C# one answers "Session not found" from then on.

## To check

1. Settings > System > MCP Server: turn on "Enable MCP Server". The status says "Running at http://127.0.0.1:22730/mcp" within a second, and after
   another port is set, that one. "Copy Address" and "Copy Command Setup" give what 2. needs.
2. Connect a client by that address (Streamable HTTP), such as `npx @modelcontextprotocol/inspector`. Or one that starts a command:
   `{ "mcpServers": { "smithbox": { "command": "<folder>\\Smithbox.Mcp.exe", "args": ["--port", "22730"] } } }`.
3. Ask for the status, for what uses a param row, and to compare a param and an FMG with the game's. Let it revert a row, and undo that in
   Smithbox.
4. On Windows, no question by the firewall comes up.
5. `Smithbox.exe --mcp-capture ER --game-data game_data.txt` with a real game: `mcp-capture.log` in `%TEMP%\Smithbox MCP Capture` says when it
   is ready. Nothing changes in the game's folder and in `%LocalAppData%\Smithbox`.
