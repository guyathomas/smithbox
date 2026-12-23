# The order of undo in combined steps

Several edits that are one step for the user are a compound. Undo takes the last action back first, everywhere: `sb_edit::Compound`,
`Edit::group` and `sb_viewport::viewport_compound`.

C#'s `ViewportCompoundAction`, with `ModelCompoundAction` and `TimeActCompoundAction`, takes the first action back first. That is right only
if the actions have nothing to do with each other. All places in the C# that build such a step were read. None needs C#'s order. In 17
places it leaves something wrong, and in one more it depends on the data. So an undo in the port can differ from C# on purpose there.

This comes from reading the source. Only the first example below was run.

## What goes wrong

The Model Editor gives a dummy the values of the game with two actions: `FollowAttachBone` = false, then `AttachBoneIndex` = -1. The second one
also writes `FollowAttachBone`, and remembers the value it finds, which is already false. Undo in C#: the first action writes true, the second
one false. The dummy had a bone and followed it; now it has the bone and doesn't follow it. (`quirks.json`, `AttachBone`, and
`an_action_that_changes_what_an_earlier_one_did`)

The same happens with positions in a list. From `[A, B, C]` A is taken out at 0, then B, also at 0. Undo in C# puts A back at 0, then B
at 0: `[B, A, C]`.

An action that reads the old values when it is made, such as `PropChangeAction`, comes out right in either order. An action that reads them
when it runs is only right when the last one is undone first.

## Where C# is wrong

Saved to a file:

| Place | What stays wrong after undo |
|---|---|
| `ModelSelectorTool.cs:911`, `MsbEntryView.cs:447`, `MsbMassEditApplier.cs:122`: another model for several parts | order of the light atlas entries, and in the first one also their part names (DS3, BB, DS2, DS2S) |
| `MapPartTransferTool.cs:621`, `:669`: transfer of parts with their models | a light atlas entry of a part that is gone, and the order (DS3, BB) |
| Model Editor `PullToCameraAction.cs:146`, `GizmoTargets.cs:129`: several meshes moved | the bounding box in the model's header stays too large |
| `ModelVanillaCompare.cs:291`, `ModelMassEditPlanner.cs:250`, `McpModelTools.cs:282` | `FollowAttachBone` of dummies; in the last two also the sibling links of bones, and in the mass edit the first child of their old parent |
| `TimeActRevert.cs:93`: several animations restored | right after undo, but redo puts them in the wrong order |

Only seen in the editor, not saved:

| Place | What stays wrong after undo |
|---|---|
| `DeleteAction.cs:117`, `McpStructureTools.Scripts.cs:134`, `MoveToMapAction.cs:208`: with the references cleared | the list of who refers to what |
| `PropInfo_Part_ConnectCollision.cs:111`, `:350`: Match, Match All (ER) | the mesh is drawn in the wrong place |
| `TimeActMergeApplier.cs:94`: several time acts removed | their order in the list |

`EntityRenameAction.cs:208` (Apply Japanese or English Names, AC6) is wrong in both orders, depending on the data, because of the first two points
below.

## What no order repairs

These actions don't undo themselves, or not completely. The port's own actions have to do it like this:

1. **Rename** (`EntRenameAction`): replace the name in its place in the selection group. C# removes the old name and adds the new one at the
   end, so a rename and its undo turn `[crate, other]` into `[other, crate]`, in `Map Groups.json`.
   `sb_maps::meta::MapGroupsList::rename_object` does that too at the moment.
2. **Rename several**: one action for all objects. It finds everything that has one of the old names first (references, places in the
   selection groups, light atlas entries, community names), then renames. One by one goes wrong when an object gets a name that another one
   still has:
   - When two parts trade names (`MapMsbPropertyView.cs:682`), both light atlas entries end up with one name, and the selection groups with the
     wrong part. `rename_object` called once for each part loses which group had which part, so it has to take all renames at once.
   - `EntityRenameAction.cs:208` makes one action for each object. If region 1 already has the new name of region 0, a reference to
     region 0 ends up at region 1 in the saved map, even without an undo.
   - A community name that is already there under the new name is lost.
3. **Move to another map** (`EntMoveAction`): note the places of all objects before the first one is taken out, as `EntDeleteAction` does.
   C# notes each one after the earlier ones are gone, so moving A and B of `[A, B, C]` and undoing it gives `[B, A, C]`, the order in the
   saved map (`MoveToMapAction.cs:176`, `:208`).
4. **`Name` and `ModelName` in one action** (`PropChangeAction`): undo the light atlas edit before the rename. C# does the rename
   first and doesn't find the entry (`McpMapTools.cs:239`).
5. **What is computed from the data**, such as references, the render groups taken from a collision and drawn meshes: work it out when it is
   needed, or once after the whole step. C# does it inside the actions, when half of the step is done. With the order turned round
   the render groups would be the ones that are wrong (`MoveToMapAction.cs:208`).
6. **Light atlas entries** are found by the part's name. An entry without a part that already has the new name is taken along by the
   rename. Hold on to the entries themselves.
7. **Delete several in the Model Editor** (`DeleteModelObjectAction`): put the objects back into the object list in the order of their places
   there, and then separately into their parents, in the order of their places there. C# does both in the first order. They differ after
   a duplicate, which goes behind the last object of its type in the list, but right behind its source under the parent. Then the undo can
   throw half-way, and doing it again adds an object twice. The Map Editor's `EntityPlacement.RestoreAll` does it right.

An action may read the old values when it is made or when it runs. With the last action undone first both come out right, also where a step
writes one thing twice, as Data Transfer can (`ModelDataTransfer.cs:193`).

## Worth a test

Each with undo and redo, by whoever writes the action:

- two parts with light atlas entries get another model
- two meshes are moved, so that the model's bounding box grows
- two bones with the same parent get another one
- two objects of one list are moved to another map
- an object in the middle of a selection group is renamed
- two parts in different selection groups trade names
- a dummy is duplicated, then the copy and the next dummy of the same bone are deleted
- two removed animations are restored
