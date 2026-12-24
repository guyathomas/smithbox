# visual-facegen-core: faces without the windows

Crate `ed-facegen`, module `facegen_core`. How the fields of a face are grouped and called, who has which face, what is wrong with the faces, random faces, and
faces in files of their own that can go from one game to another. It registers the `Editor` for `facegen` and the commands `facegen/*`. C#: `Framework/` of the
FaceGen Editor without `FaceMorpher`, `FaceTinter` and `FaceTextureBuilder`, which come with `visual-facegen-viewport`.

The maths is elsewhere: sliders, coefficients and fits in `sb_facegen::solver`, and what the fields mean, the models of the parts and the game's FaceGen files
in `ed_preview::composition` (`Faces`).

## Where

- `params`: `FaceParams`, what the editor reads of a project. `FaceParams::of(&Project)`, or `new(..)` with any bank. `users()` reads all rows of `CharaInitParam`.
- `layout`: the groups, from the param's field layout or from the names of the fields. `captions`: the names in the character creator, which Elden Ring has.
- `check`: missing faces, parts without a model, unusual values of hidden sliders. `randomise`: random values, with .NET's `Random` (now `sb_io::random`).
- `file`: `*.face.json`, and the two libraries: `Data/Faces` in the program's data, and `.smithbox/Faces` in the project. `import`: what a file gives a row.
- `edits`: steps in the history of the params. `view`: `FaceView`, a part of the project with the face that is shown; `FaceView::shown(&params)`.

## Commands

| Command | What it does |
|---|---|
| `facegen/params`, `facegen/shown`, `facegen/select` | The params with faces and with characters; the face that is shown |
| `facegen/layout` | The groups of a param's fields, with labels, captions, what the bytes are in the game, and which field has models to choose from |
| `facegen/usage`, `facegen/face`, `facegen/choices` | How many have each face; parts, characters and changed fields of one; the models that a field can choose |
| `facegen/check` | What is wrong. It takes a moment, so ask when the user does |
| `facegen/set`, `facegen/revert`, `facegen/assign` | Values for one or more faces; back to the game's; a face for characters |
| `facegen/create`, `facegen/randomise`, `facegen/variations` | A missing face; random values; changed copies. The first and the last show what they made |
| `facegen/library`, `facegen/library/folder`, `facegen/file`, `facegen/save`, `facegen/import` | Tasks: the faces in a library, one file, saving and importing |

A row's values are read with `param/*`, which also adds, copies, pastes and deletes rows. While a slider is dragged, the page keeps the value and sends it once
at the end. The link `facegen/select/<param>/<row ID>` shows a face, and `save` saves the params.

## Different on purpose

- Variations are one step of undo. In C# they are two: the copies, and their changes.
- After reading the params again the shown face comes back by its ID, as in C#. A deleted one leaves nothing shown.
- A character's missing face is made only while it is missing. C# offers it from an older list and then checks.
- Revert, assign and the others fail when a row is gone, instead of leaving it out.

## Compared with C#

Generator: `parity-app/Generators/VisualFacegenCore.cs`, on the made-up projects of `core-composition` for Demon's Souls, Dark Souls and its remaster, Bloodborne, Dark
Souls III, Sekiro, Elden Ring and Nightreign, with more faces. Equal are: the groups and captions, the changed fields, characters and missing faces, the check
with its words, the face files to the letter, the values and notes of each file imported into each game, and the values of 5 kinds of random faces. The
coefficients in a file can differ in their last bits.

Without C#: the commands, with a small project of Elden Ring that is read from a regulation.

## To check with real files

- The groups and names of the fields of each game, next to those of the C# program.
- The Face Check on an unchanged game: it finds the same as C#.
- A face saved from Elden Ring and imported into Dark Souls III, and the other way: the numbers in the notes are the same as in C#, and it looks right in the game.
- The libraries of the C# program appear, and it reads what is saved here.
