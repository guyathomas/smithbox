# Decisions already taken (the architecture must fit these)

- By-name access to objects (property editor, search, diff, mass edit, columns, metadata) is one crate, `tauri/crates/sb-fields`: `Value`, `FieldDesc` with the C# names, paths such as `EntityData.EntityID`, get, set, list edits, JSON form, and a macro that gives it to a plain struct. Being written now, together with `sb-msb`. Params and Havok objects should be reached through the same contract.
- Formats being ported now, so no package is needed for them: `sb-msb` (every game), `sb-nav` (NVA, NVC, NVM, MCP, MCG, NGP), `sb-mapfiles` (small map and model companions, CLM2, HKXPWV), `sb-fx` (FXR3, FFXDLSE, ESDDLSE, FXR1), `sb-gfx`, `sb-facegen`, MQB and EDD in `sb-scripts`, ASTC and the console textures in `sb-assets`.
- `sb-io::encoding::to_lower_invariant` is .NET's lowercase, for anything that hashes or compares paths as the C# does.
- The user's rules for the UI: a text field applies when it is left (Enter, Tab, click), not on Escape; leaving it by clicking Cancel doesn't apply; a dialog with several inputs applies only by its button.
- One pull request per milestone.
