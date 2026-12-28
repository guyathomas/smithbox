# Particle effects

`crates/sb-render/src/fx` implements the draws in `Renderer/FX/{FxBillboardRenderableProxy,FxModelRenderableProxy}.cs`.
The editor or animation player owns the simulation.

## Submitting a batch

Create a `Batch<Billboard>` with `Batch::billboards` and a shared `Quad`, or a `Batch<ModelParticle>`
with `Batch::model` and a UV-bearing `Submesh`. Each batch has one material. Use `change` for its appearance,
filter or visibility and `set_particles` for scene-space instances and bounds. Supply instances in drawing order.
Updates coalesce on the drawing thread. Dropping the batch removes its draw.

`records.rs` packs particle and material data for the shaders. Model particles use the mesh's UV scale
and culling settings. Billboards support trails, layered textures, soft intersections, lens flares,
distortion and radial blur. The screen effects sample a scene colour copy taken after transparency.
Flares test five depth samples around their source. Particles have no selection pass.

## Checks

Run `cargo test --locked -p sb-render --lib fx::` for the packed layouts and
`cargo test --locked -p sb-render --test fx` for GPU readbacks of buffer growth, blending, visibility,
flare occlusion, distortion and blur. See [FX renderer](../packages/renderer-fx.md) for the buffer lifetime rules.
