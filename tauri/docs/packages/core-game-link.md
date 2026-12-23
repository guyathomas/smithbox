# core-game-link

`sb-process/src/game_link` and `ui/src/lib/game-link`: the connection of a project to its running game, loading the world again, quitting to
the title screen, and reloading characters. Specification: map-core-2 §14. No editor shows any of it yet.

- **Services:** `Processes` (Windows only; without it the state says that this system can't) and a `ProjectExtension`, which puts in the parts.
- **Parts of every project:** `GameLink`, and `CharacterReloader` with the list of characters and the switch for watching their files.
- **Commands `game-link/*`:** the queries `state` and `character-reloader`; the list `characters`; the edits `include-characters` and
  `watch-characters`; the tasks `reload-world`, `quit-out`, `detach` and `reload-characters`.
- **Data:** `Assets/Game Link/<GAME>` and `Assets/Character Reloader/<GAME>`, one file for each version. As in C#, a project can't override them.

## What it exports

```rust
let link = cx.read(|project| project.parts.get::<GameLink>().cloned())?;          // in a task; the example is in game_link.rs
link.status() -> Status { state, message, activity, .. }; link.doc(); link.is_available(); link.is_supported(); link.offsets()   // never wait
link.begin(Activity::Sending)? -> Operation                   // Refused while another action runs
link.begin_when_free(Activity::Sending, || cx.check())?       // waits, for what must not get lost, such as a save
link.lock() -> Access; access.attach()? -> &Game; access.game(attach_id) -> Option<&Game>; access.fail(message); link.detach()
link.wait_for(attach_id, timeout, interval, |game| ..)? -> Waited::{Met, TimedOut, GameEnded}      // the lock is free in between
game.attach_id(); version(); module(); scan(&Pattern); scan_one(..); find_in_data(b"Text\0"); find_in_heap(..); for_each_heap_piece(..)
game.read(..); read_into; read_array; read_u8; read_i32; read_pointer; read_utf16; write(address, &bytes); target(site, Relative)
let buffers = game.buffers(); buffers.allocate(size, executable)?; buffers.allocate_for_good(..)?
buffers.run_thread(start, timeout) -> ThreadOutcome::{Finished(exit_code), TimedOut, NotStarted(error)}
operation.reload_world()?; operation.quit_out()?; operation.reload_characters(names, || cx.check())?    // drop the Access first
Pattern::parse("48 8B ?? .."); Relative::parse("0x3/0x7"); OffsetGroups::<T>::load(folder, ..).for_version(version)    // for offsets of your own
testing::{FakeComputer, FakeProgram, FakeProcess}             // a game of byte arrays: shared.provide::<dyn Processes>(computer)
```

The rules for a tool that uses it:

- **Work in a task and never while the project is locked**, so not in a query, an edit or `cx.read`. A search takes seconds. A query may use the first
  line of functions above; name `link.doc()` in its answer, and the page asks again when the state changes.
- **Nothing looks for the game by itself.** Only `attach` does, so call it when the user wants something and not to show a state.
- **One action at a time for each project.** Hold an `Operation` for as long as you change the game. Reading for a list needs only `lock`.
- **An address belongs to one `attach_id`.** Keep the number beside what you found and search again when it is another one, not more often.
- **Hold `Access` for one piece of work.** `reload_world`, `quit_out`, `reload_characters`, `wait_for` and `detach` lock by themselves: drop it first.
- **Memory:** what `allocate` gave is freed with `Buffers`, but not after a thread that timed out. `allocate_for_good` is for what the game keeps
  using; it is freed only if no thread ran. Don't free anything yourself.
- **Requests** (a value that the game sets back when it takes it) are withdrawn after a time-out, an error and when the project closes. `Request`
  is private: a tool with one of its own should make it public, not write the byte itself. After the close `attach` gives `Cancelled`.

The page, `$lib/game-link`. Each component needs only the project around it. An editor registers one with `defineTools`, or builds its tool from them:

- `CharacterReloader` is a whole tool without props: the list with its filter, the button, the switch. Title `COMMON_CharacterReloader_Title`.
- `WorldActions` has Reload World, with `quitOut` also Quit Out, and how the last one ended. It shows nothing for a game that has neither.
- `LinkState` is the line with the state. `problem` replaces it with the tool's own message while the game is attached.
- `useGameLink()` gives the state as a resource, for a tool's own buttons: disable them while `activity` is set, and say why.

## What differs from C#

- **An open request is withdrawn when its project closes, another tool disconnects or an error comes.** In C# the next session may still quit by it.
- **One connection for each project.** C# has a second one for characters, so that a character could be reloaded in the middle of Reload World.
- **One character reload at a time in the whole program.** Two projects of the same game can't damage the game's list of requests.
- **A reload that takes 30 seconds is an error** (C#, in ER: done), and that game gets no other until its thread has ended, so that none pile up.
- **Several characters stop at the first failure.** C# goes on and logs the same reason for each.
- **Every failure of a character reload has a message**, also no memory or no thread. When a write fails, nothing is asked for. C# says nothing.
- **Addresses belong to one connection.** For characters, C# compares only process ids, and Windows gives those out again.
- **The search for characters also finds code at the end of a region and across two regions**, so it works with mod loaders that split them.
- **A text exactly on a 1 MB border of the game's data is found.** C# misses it, and a tool that needs it is unavailable.
- **An action that wasn't found when the link attached is looked for again when it is used**, so attaching while the game starts does no harm.
- **The version is the numeric one of the file.** A game that writes its version text in another way still gets the right offsets first.
- **Of several processes with the name of the game, the first that can be opened and is the game is used.** C# only tries the first.
- **A game that ends during an action is reported as not running.** C# shows the message from before.
- **The process is also opened for waiting on its end** (`SYNCHRONIZE`). The user sees no difference.
- **The list of characters and the switch belong to the project**, not to each view. Watching goes on while no editor shows the tool.
- **The watcher waits while the game is busy** and reloads a character once, 300 ms after its last change. After a failure it drops all that are due.
- **Folders that are made, renamed or made again later are watched**, and what is in them counts as changed. C# doesn't notice them.
- **Changes of only the metadata reload nothing on Linux.** Windows doesn't tell them apart, so there they do.
- **On a system other than Windows the tools say that it isn't available**, and their buttons are off.
- **Buttons that can't be used stay, disabled with the reason** (new text: "Reloading characters..."). C# shows a text instead or logs an error.
- **Failures of the button are shown in the tool.** Those of the watcher go to the log, as in C#.

## What only Windows or a real game can show

Tested so far with a fake process and, under Wine, a small stand-in program. Start the game without EAC. "Offsets" is the version they are from.

| Game, offsets | What to try | What must happen |
|---|---|---|
| ER, 2.7.2.0 | Reload World in the world, then Quit Out and Continue | It saves and loads the same place; the title screen comes and the save loads |
| ER | At the title screen, press Reload World or Quit Out and close Smithbox at once, then load a save | The game neither quits nor loads by itself |
| ER | Reload one enemy, `c0000`, then several at once | All get their new files, no crash, also after a minute |
| NR, 1.3.3.0 | Reload World, an enemy, then `c0000` | As ER. No player flag is known, so see whether `c0000` reloads |
| AC6, 1.9.0.0 | Reload World, then a character | The warning shows, and the last save loads without a save before it |
| SDT 1.6.0.0, DS3 1.15.2.0 | Reload an enemy, then `c0000` | Both get their new files |
| DS1R 1.0.0.0, DS2, DS2S 1.0.3.0 | Nothing yet: there is only the connection, for later tools | |
| Each with a button | Press it with the game closed, while it starts, at the title screen, in the world | A message each time; the last one works |
| One with characters | Suspend the game, reload, press again, resume, reload | Error after 30 s, refusal at once, a reload, no crash |
| One with characters | Turn on the switch and save a large character file with another tool | Exactly one reload, after the last write |
| Windows, no game | `cargo test -p sb-process` | Passes. Only there is a watched folder deleted, as Wine can't |
