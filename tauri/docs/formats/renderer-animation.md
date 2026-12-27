# Animated models (renderer-animation)

What plays a clip on a model and gives the graphics card the matrices of its nodes. The C# is `Renderer/Animation/ModelAnimator.cs`. The clips,
rigs and poses themselves are in [renderer-animation-data](renderer-animation-data.md).

## Where it is

`crates/sb-render/src/animation.rs`: `Animator`, and `RootPlacement` for where the root of the model is. What is drawn is kept in
`SceneResources::bones`, together with the nodes of the models.

## For those who use it

- Give the source of a `MeshProxy` the animator's `pose()`: `proxy.change_source(0, |look| look.pose = Some(animator.pose()))`. It can stay
  there. Set it to `None` to show the model at rest.
- Call `update` in each frame. If it returns true and `has_rigid_meshes` says so, `refresh` the proxies. All other meshes find their nodes
  on the card, but the viewport still has to draw: tell it that something moves.
- A part of a character, such as armor, gets an animator of its own with `Animator::following`, and `follow` after each `update` of its leader.
- What hangs on a node, such as a weapon, needs none: set `SourceLook::attach` to its offset times `node_world()[node]`.
- Without a graphics card, or for only the places of the nodes, pass no resources.
- `play_animation` takes the number of the animation in its package. `show_clip` is for clips from elsewhere, and doesn't play them yet.

## Different from the C#

- Freeing the matrices isn't put off: whoever draws them has them too, and the buffer is only written between frames.
- A clip whose length is negative or not a number stands still. In the C# going to a time of it throws.
- The settings of the root are one value, `RootPlacement`.

## Tests

`tests/animation.rs` plays 240 steps on four models, with others that follow them, and compares time, root and every node with the C# to the
bit (`parity-app/Generators/RendererAnimation.cs`). It also reads the matrices and the skin back from the card. That the shaders move vertices
with them as the C# does is checked in the tests of `mesh_proxies` and `flver_shaders`.
