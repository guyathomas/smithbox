# core-composition

Characters that are put together from models, and faces: which models a player or a human NPC is made of, where its weapons go, what a
face param's rows look like, and which models a project has to choose from. It is `composition` in the crate `ed-preview`. No page
shows it yet; map-entities' drawing, the character viewers, the FaceGen Editor and the asset browser are to use it.

| Here | C# |
|---|---|
| `character.rs`, `appearance.rs`, `weapon.rs` | `CharacterComposition` |
| `mesh.rs` | `CharacterComposition.CreateMesh`, `AnimatedParts` |
| `face.rs` | `FaceComposition` |
| `facegen.rs`, `face_model.rs` | `FaceGenModelData`, `FaceGenModel`, `FaceGenSliderTable` |
| `model_choices.rs` | `ModelFileChoices` |
| `sb-facegen/src/solver.rs` | `FaceGenSolver` |

`FaceGenSolver` is listed under visual-facegen-core, but it knows no editor and `FaceGenModel` needs it, so it is in `sb-facegen`.

## Use

```rust
let characters = Characters::of(project)?;
let worn = characters.of_row(chara_init, None);        // a row of CharaInitParam
let worn = characters.of_loadout(&loadout);            // chosen model by model
let shown = characters.with_parts(sex, face, Outfit::Wears(&worn));
let mesh = characters.mesh(..);                        // for a scene
let moved = characters.animated_parts(&shown);         // for an animation

let faces = characters.faces();
faces.parts(row, sex);                                 // the models of a row of a face param
faces.coefficients(row, Side::Shape, &overrides);      // and how it is shaped
faces.fit(param, &shape, Some(&texture));              // back to bytes
```

`Characters` borrows the project and is made when it is needed. What takes time to read, `CharacterFiles`, is a part of the project:
the names of the parts, the dummy polys and skeleton of `c0000`, the FaceGen files and the slider table. All of it is read once,
so what a mod changes there while the project is open is not seen until it is opened again.

`Bank::of_params` in `ed-param` makes a bank without files, for tests.

## Different from C#

`FaceGenModelData.File` never returns `null` in C#: a file that the binder lacks comes back empty, because the `null` in its
conditional becomes an empty `Memory<byte>`. `ContainerOf` therefore takes any FaceGen binder for one with a `face.flver`. In the games it
makes no difference, since only Demon's Souls has no heads among its parts and its binder has the file. Here a missing file is `None`.

## How it was checked

`parity-app/Generators/CoreComposition.cs` makes params with rows of every kind for ten games, runs the C# on them with the real file
dictionaries and writes the params and the answers to `crates/ed-preview/tests/fixtures/composition`. `tests/composition.rs` reads both and
compares: rows, loadouts, extra parts, bare bodies, the models of each slot, weapons with their places, faces, sliders,
coefficients, fits and the lists of models. Coefficients and fits are equal to the last bit, places to 0.00001.

The generator can't make meshes, so which parts of a body a mesh hides and what an animation moves is compared with nothing: the
tests for it say what the C# source does.

Not checked: any of it with the games' own params and models, and how a character looks.
