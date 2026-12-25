# havok-bhv-ui: the Behavior Editor of Armored Core VI

`ed-havok/src/bhv_ui` and `ui/src/editors/bhv`: the pages for `.bhv` state machines, which the Behavior Editor shows instead of those for
Havok files when the project is one of Armored Core VI. C#: `Editors/Behavior Editor/Bhv` without its graph. Reading, changing and saving
the files are in `bhv_backend`.

## Where

- `definePages('behavior', 'bhv', [9])` in `ui/panels.ts` is new in the shell: the editor has the panels of `bhv/…` in this game, and its
  own in the others. The tools of `bhv/…` follow the same rule.
- `mod.rs`: `BhvViews`, what the pages show. There is one view. `bhv/info` is what every page asks for first.
- `files.rs`: the binders with their files. `records.rs`: states, animations and structures. `transitions.rs`: where a state leads to, and
  what leads to it.
- `properties.rs` makes the rows of `bhv/object`. `meaning.rs` adds what a number stands for. Paths are `info/…`, `value/<BhvValue>` and
  `<BhvRecordKind>/0x<offset>`, so that groups stay open from one record to the next.
- `hex.rs`: the bytes at the cursor of `Hex.svelte`, which is the property widget `bhv/hex`.
- `edits.rs`: adding, copying, moving and deleting, all with undo.
- `tools.rs`: Search, Used By and Problems are tasks. What they found stays in Rust as the list `bhv/results`, until the next run.

Links: `behavior/select/<binder>/<file>`, and behind that `/<state>` or `/animation/<index>`.

## Different on purpose

- The time acts of a character are read from its saved files, so "Check TAE animations" also works without the Time Act Editor. Changes
  there that aren't saved aren't seen.
- A search in the files opens the binders with a match.
- Bytes are entered in fields under the hex view that apply when they are left. C# types over the digits. The arrow keys move the cursor.
- Add, Duplicate and Delete are also in the Edit menu, for what the Properties window shows.

## Left to others

- The Graph window: havok-node-graph. The viewport with the character: havok-behavior-tools.

## To verify by hand

G71 in [PROGRESS](../PROGRESS.md). Also with real files: how long a search in all files takes, and whether the time acts of c0000 are found.
