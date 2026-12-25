# havok-behavior-scripts: the action scripts that go with a behavior

`ed-havok/src/scripts` and `ui/src/editors/behavior/ui/{Script,CheckResult,Find,Mentions,ScriptStatus}.svelte`: the Script window of the
Behavior Editor, and what the events and the properties say about scripts. C#: `HavokScriptIndex.cs`, `HavokScriptAnnotations.cs`,
`HavokScriptCheck.cs`, `HavokCompletionSource.cs`, `HavokHoverDocs.cs`, `HavokScriptView.cs` and `HavokEventView_Scripts.cs`.

## Where

- `bank.rs`: the scripts that were read, each a document of the Behavior Editor by its path. `Paired` has those of one file: the
  character's own, that with the name of the behavior, then every `<character>_….hks`. `behavior/scripts/load` reads what is missing. The
  pages start it when `behavior/scripts` says `unread` (`useScripts`). It also makes the files for a save.
- `script_text.rs`: a text with its lines, functions, strings and definitions. All searches use it, and nothing keeps results.
- `annotations.rs`: names for the numbers and Japanese names in `env` and `act`, from `Assets/HAVOK/Script Annotations`.
- `check.rs`: runs a script after its companions, in Lua 5.2 (`mlua`) without access to files or programs.
- `edit.rs`: applying, Revert and "Name Japanese Strings". Every one is a step of the view.
- `view.rs`: which script and line a view shows, the way back, and the link `behavior/script/<name>/<line from 1>`. A page that follows such
  a link has to open the window too: `showScript`, or `follow` in the properties.
- `mentions.rs`: what scripts say about events, and where a function is that a `hkbScriptGenerator` calls.

## Different on purpose

- What is typed, Revert and "Name Japanese Strings" can be undone with the other steps of the Behavior Editor. In C# only Revert takes them
  back. After Revert the script counts as changed until it is saved or the steps are undone, as every document.
- A text that was typed while the script was changed by something else is refused and stays in the editor. C# replaces the script.
- Reload closes the scripts without unsaved changes, so their steps can't be undone any more.
- The check has the Lua of the game's age, 5.2, and not MoonSharp. Messages about the syntax are worded otherwise. It also ends a script
  that catches the error which stops an endless loop, or that takes more than 1 GB.
- A script is compressed when it is saved as the settings say, like every other file. C# keeps the compression it had.
- The tip of an event's name no longer says that the Script window is read-only.

## To verify by hand

G75 in [PROGRESS](../PROGRESS.md).
