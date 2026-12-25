# visual-model-check-diff: changes against the game's model, history and the save check

`ed-model/src/check_diff` and `ui/src/editors/model/check-diff`: two tools of the Model Editor, a window before a save, and the settings for it in
the File menu. C#: `FlverDiff.cs`, `ModelVanillaCompare.cs`, `ModelVanillaCompareTool.cs`, `ModelCheck.cs`, `ModelCheckRules.cs`,
`ModelSaveCheckWindow.cs`, `ModelHistoryTool.cs`.

## Where

- `diff.rs`: which object of a model is which of another state of it, and the fields that differ. Bones and materials are compared by name.
- `vanilla.rs`: `model/vanilla/read` reads the game's model of a view, `compare` gives all that the tool shows, `revert` and `restore` are edits.
  Only what a view shows is kept, so it is read again when needed: `hasVanilla` is null then.
- `rules.rs`: the check of a model. The models of the games must have no errors by it, or nobody could save them.
- `save_check.rs`: `model/check`, `model/check/places` (where a problem can be selected), and `model/save`, which writes one model whether or not a
  view shows it.
- `save-check.svelte.ts`: what stops a save, and how it goes on.

## For other packages

- `FloatingWindow` and `StepList` are in `$lib/shell`: a window that isn't modal, and the steps of a view, for the history tool of any editor.
- The function of `defineSaveCheck` gets a third argument, true when the project or the program is being closed.
- `saveWith(project, run)` runs a save of an editor's own; what fails is told as after any other.
- `Shared::select(api, view, object)` in `model/ui/shared.svelte.ts` selects an object and shows it in the contents. Search does the same.
- The page asks for the game's model by `Shared::readVanilla`, however many panels need it.

## Different on purpose

- With nothing selected the tool compares the model itself. C# wants its root to be selected, or something else.
- The game's model is read in the background, and the tool says so.
- After Save Anyway on a save of everything, the other editors still ask what they have to before a save.
- An object in the save check can be selected as long as it exists and a view shows its model, also when it was loaded again after the check.
- Several flags with no common name are shown as a number.
- Dynamic isn't listed beside UseBoneWeights: it is the same value.

## Tests

`cargo test -p ed-model --test check_diff --test check_diff_rules`, `pnpm vitest run src/editors/model`, and
`e2e/visual-model-check-diff.spec.ts`: a renamed bone and a mesh with a missing material are compared, the save is stopped, the history goes back, and the save
goes on.

`tests/fixtures/check_diff.json` has what the C# makes of 150 random changes to a small model (`parity-app/Generators/VisualModelCheckDiff.cs`): pairs,
fields, the geometry a mesh would get back, and what the check finds. No model of a real game was opened.

## Left to others

- Framing the object in the viewport when a problem or a change is clicked: visual-model-scene.

## To check with real files

- Several characters and map pieces of each game have no errors in Check Model Now.
- Vanilla Comparison of a model that wasn't changed has no changes, also for one with many vertices, and it is there without a long wait.
- A mesh whose geometry is set back looks as in the game.
