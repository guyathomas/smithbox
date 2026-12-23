# Tools of the second agents

Programs that second agents wrote to check parts of the Rust rewrite of Smithbox: random comparisons with the C#, lists of deliberate
mistakes and what applies them, stand-ins for hardware. They aren't part of the program, aren't maintained, and this branch isn't for merging.
`tauri/docs/handover/` on main says what each was for. Paths in the scripts are those of machines that are gone: change them first.

- `sound/against-csharp`: random projects made in C#, compared with `ed-sound`
- `sound/playing-and-saving`: an ALSA device without a sound card, stress tests, faults to put in
- `navigation-mesh/mistakes`: deliberate mistakes for each module of `sb-navmesh`
- `havok-files/checkers`: random edits, binder commands and damaged files for `ed-havok`
- `lua/tools`: script generators, damaged files and comparisons for the compiler, decompilers and simulation (`handover/lua.md`)
- `map-editor/checks`: random edits for `map-session` in `ed-map`
