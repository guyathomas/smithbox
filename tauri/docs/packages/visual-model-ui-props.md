# visual-model-ui-props: the properties in the Model Editor

`ed-model/src/ui_props` and `Properties.svelte`, `MaterialPreview.svelte` in `ui/src/editors/model/ui`: the fields of what is selected in a model.
C#: `ModelPropertyView.cs`, `ModelPropertyDecorators.cs`, `ModelReferencePicker.cs`. The edits themselves are in `model_edits` (`EditFields`).

## Where

- `mod.rs`: the provider `model/objects`. Its objects are of one type; with a view in the target the search of that view counts.
- `rows.rs`: names, help, types, flags. The rows come from `sb_core::props::rows_of`, whose options `each` and `hidden` are new.
- `references.rs`: bones and materials that are picked by name, and links to params and objects of the model. The name of a list of choices has a
  number that changes with the names in it, because the page keeps the lists by name.
- `sb-core/src/props/search.rs`, shared with the Map Editor: field names, or values after `val:`.
- `info.rs`: `model/properties/info`, all that the panel shows beside the fields, and `model/edge/place`.
- `ed-material`: `material/preview` tells what is in the MTD or MATBIN for a path, and `material/textures/export` writes a texture of it.

## For other packages

- `Widget::List` has `entries` when a list takes several kinds, such as the assets of an ACB. The grid then asks which, and
  `PropertyEdit::Insert` says it in `entry`.
- `RowOptions::each` gets the owner, the field, the type and the value of each row. The Map and Havok Editor need the same.
- The eye beside an EDGE entry (`MODEL_Properties_Edge_Select_Entry_TT`) selects the entry, shows its markers, frames its points
  and opens the EDGE tool. This works for read-only map placements as well. `model/edge/frame-entry` checks the active model,
  selected sidecar and document revision before using the row index. The viewport reads `ModelDoc::edge_space` again after
  a `view-changed` with `Filter`.
- As in C#, the grid has no Revert to Vanilla: that is in the tool of [visual-model-check-diff](visual-model-check-diff.md).

## Different on purpose

- Flags are set one by one. C# has a list with one name for them, so a value of several flags isn't in it.
- The links between the bones of a skeleton lead to the bone they mean. C# takes the number for a bone of the model.
- A search leaves only what it finds, with the groups it is in, and finds groups by their names, too. In C# all groups stay.
- `val:` also looks at each entry of a list.
- A bone doesn't offer itself or the bones below it as its parent. In C# they are listed in grey.
- Long lists have parts of 100 that open one by one, in place of pages.
- Several objects that have long lists of different values but as many entries aren't marked as different at that list.
- A texture is exported from the files beside the model, or where the scan of the Material Editor found it. C# only has those that the viewport
  loaded.
- The fields of a Havok collision aren't shown, only its name. The Collision Editor of the Map Editor has them.
- An array has its name without the "s" that C# puts behind it.

## Tests

`cargo test -p ed-model --test ui_props`, `-p sb-core --test props`, `-p ed-material`, `pnpm vitest run src/editors/model`, and
`e2e/visual-model-ui-props.spec.ts`, which gives a bone another parent, edits two dummies at once, searches for a value and adds a texture.

Nothing was compared with the running C# program, and no model of a real game was opened.

## To check with real files

- A mesh of a character with many vertices is selected and edited without a delay, also ten of them at once.
- HKXPWV and EDGE: the ids of params have the names of their rows.
- Sekiro, a map piece with an EDGE file: Placed by has the map pieces of the map.
- Dark Souls II, an ACB: Assets asks for the kind of the new entry.
- The preview of a material names the MATBIN or MTD that the game uses, and its textures are exported.
