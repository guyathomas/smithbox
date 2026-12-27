# map-data-ui: the panel Map Data

Crate `ed-map`, module `page::data`, and `ui/src/editors/map/ui/data/`. All entries of one type of a map as a table, with columns that the user chooses.
C#: `MapDataView`, `MsbCategories`, `MsbCategoryView`, `MsbEntryColumns`, `MsbEntryView` with its parts Checks and Overview.

## Where

- `categories.rs` and `categories.tsv`: which categories and types each game has. A test compares the table with what the C# makes.
- `columns.rs`: the columns that a type starts with, and how a value is written. `entries.rs`: the table and the edit of a cell. `checked.rs`: the
  result of the save check for each entry. `overview.rs`: what is shown while no category is chosen.
- `Data.svelte` is the panel, `Entries.svelte` the table, `Columns.svelte` the choice of columns, `Overview.svelte` the overview.
- `Table` of the kit can sort: `sort` and `onsort`.

## Lists and commands

| Name | What it does |
|---|---|
| `map/data/entries` | The table. Cells: index, name, alias, severity, issues, their text, uses, users, entity ID, then the columns |
| `map/data/categories`, `map/data/place` | The categories with their counts; where the selected object is in them |
| `map/data/info`, `map/data/fields` | The columns of a type; the fields that can be columns |
| `map/data/value`, `map/data/set` | The text of a cell to edit; sets it on all selected entries of the type if the entry is one of them |
| `map/data/overview` | Counts, issues, entity IDs and models of the map |

## Different on purpose

- Three types that the C# leaves out are shown: DummyObject and DummyEnemy among the models of Demon's Souls, and Other among the regions of Elden Ring.
- A value that a field refuses is named to the user. The C# only logs it.
- Columns are chosen and ordered in one place, not from their titles.
- A cell can also be edited from the menu of an entry, so that the keyboard is enough. A double click selects the entry under it alone, so several
  entries are set from the menu.

## Left for others

- `map-scene`: a double click that frames the object. The preview of a placement variation comes with the session preview.
- New lights can't be made here.

## Tests

`cargo test -p ed-map --test map_data`, `pnpm vitest run src/editors/map/data.test.ts` and `e2e/map-data.spec.ts`, on made-up maps. Categories, columns and
the text of numbers are compared with the C# (`parity-app/Generators/MapData.cs`). No file of a real game was used.

## To verify by hand

G87 in [the list](../PROGRESS/to-verify.md).
