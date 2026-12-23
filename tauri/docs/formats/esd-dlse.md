# esd-dlse

What the ESD Editor needs beyond the two file formats: ESDs of Demon's Souls as the editor's model and back, and the ESD entries of
binders. Package `script-esd-dlse-edd`. The formats themselves are in `sb_scripts::esd` and `sb_fx::esddlse`; the EDD files are in
`sb_scripts` as well.

## Crate

`sb-fx`, folder `src/esd/`: it is the one crate that knows both formats.

| Module | From | What |
|---|---|---|
| `convert` | `EsdDlseConvert.cs` | `to_esd`, `from_esd`, `problems` |
| `binder` | `EsdBinderEntries.cs` | `apply` (what a save does to a binder's entries), `copy`, `blank`, and what names are allowed |

## Ported

- A DLSE file is read into the ESD of the later games: machines, states, conditions and commands. `DlseSource` keeps the original
  file and which of its objects each condition and command came from.
- Writing goes from the original: only what differs is changed, so an untouched file keeps its order, its shared objects and its
  header value.
- `problems` lists what Demon's Souls can't hold (subconditions beside a target, other banks, more than one argument, IDs
  beyond 32 bits, targets that aren't there). `DlseProblemKind::name_key` is the localization key of each.
- `apply` replaces, adds, renames and removes the ESDs of a binder. Entries keep their place, IDs and flags, other files are left
  alone, and a new binder gets the paths of its own name.

## Not ported

- Nothing of the two files. `EsdBank`, which calls them, belongs to `script-esd-core`.

## Deliberate differences

- Origins are kept by place (machine, state, list, index) and not by object, because commands and conditions are values here.
  The editor's model gives every object an id and works out the places when it saves.
- A name of a binder entry is split at `\` and `/` on every system.
- `Esd` has no compression, so whoever reads it from a binder or a file remembers that beside it.
- Two errors have other texts than the exceptions of C#: a condition shared by machines whose target only one of them has, and two
  entries with the same name. Both sides refuse the same files.

## Tests

`tests/esd.rs` with fixtures of `parity-app/Generators/EsdDlseEdd.cs` (694 KB): conversions both ways, edited files, binders,
names, and new files.
