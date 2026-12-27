# Particles of effects (renderer-fx)

What the FX Editor and the players of animations draw of an effect: flat particles, trails, lens flares, distortion, and small models. The
C# is `Renderer/FX/{FxBillboardRenderableProxy,FxModelRenderableProxy}.cs` with `FxBillboard` and `FxModel` of the shaders.

## Where it is

`crates/sb-render/src/particles`:

- `Particles<S>` is a batch: one draw of any number of particles with the same shape and material. It can be filled anew in each frame, from
  any thread.
- `Billboards` are batches of a `Quad`. A `Billboard` is made of a `Sprite`, a `Segment` of a trail or line, or a `Flare`. `Facing` in the
  `BillboardMaterial` says which of the three the batch has.
- `ModelParticles` are batches of a `ModelShape`, which is a `MeshPart` of a loaded model.

## For visual-fx-viewport

- One `Quad` does for all batches. `ParticleBlend`, `Facing`, `LayerOpacity`, `Distortion` and `Reflection` have a `from_file` for the
  numbers of the files. Turns are in radians here, and in degrees in the runtime.
- The particles are drawn in the order of the list, so the farthest comes first. Batches are ordered by the middle of their bounds.
- Textures are handles. They are taken when they are loaded, and until then there is a soft round spot, or white on a model.
- A flare is made of a material with `Facing::Flares`, whose `blend` is that of the file. Light shafts are flares too.
- `BillboardEffect::{Distortion, RadialBlur}` need no copy of the scene from the caller. The view makes one when something asks for it.
- The place of the mesh in its model (`local_transform`) is applied here, so `ModelParticle::world` is only the particle's. The bounds of a
  batch have to have it.

## Different from the C#

- **Flares are hidden by what is in front of their source.** The C# looks for the source in the depth with the height turned over, so that
  something at the bottom of the screen hides a flare at the top.
- The number of the material and the copy of the scene aren't part of what the caller gives.
- A mesh without UVs can't be a particle. The C# leaves it to the caller to skip those.
- An empty batch that is set to nothing again asks for no new picture.

## As in the C#

- A click goes through particles, and they get neither fog nor light. Models can have a little shade.
- How far a normal map bends the scene, and how strong an intensity is, are guesses that look right. The files have intensities up to 200.

## Checked

- `src/particles/parity_tests.rs`: 105 random pictures, 15 of each kind, with up to three particles over a random scene, go through the C#
  shaders and through these on the same software card. No channel is more than 1 % apart.
- `tests/particles.rs`: batches come, grow, change and go, blend, bend what is behind them, and hide each other as opaque models.

## Not checked

- An effect of a game. That needs visual-fx-viewport.

Fixtures: `parity-app/Generators/RendererParticles.cs`.
