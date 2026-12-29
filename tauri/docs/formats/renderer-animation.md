# Animated models

`crates/sb-render/src/animation` implements the playback in `Renderer/Animation/ModelAnimator.cs`.
The [animation data](renderer-animation-data.md) package supplies the rigs, clips, root motion and pose evaluation.

## From a clip to a draw

1. Use `ModelAnimator::with_package` and `play` for a numbered animation. For an external clip, use `show`
   and start playback with `set_playing`. An invalid package index leaves the current animation unchanged.
2. Supply layer times in seconds through `set_layers` or frames through `set_pose_layers`.
   `Movement` scales the root motion, turns around the current position and applies the previous clip's offset.
3. Call `update` with elapsed seconds. When it reports a changed pose, `nodes`, `node_delta` and `dummy`
   supply the transforms for markers and attachments. A clip with no usable duration stays still.
4. Call `Follower::follow` on each outfit part. A missing name follows the nearest mapped ancestor.
   Rebuild the mapping if the leader's rig changes.
5. For a rendered model, attach a `Skin` to its mesh source. Call `Skin::update` on the actor and
   `Skin::update_part` on the followers. Refresh proxies whose skin has rigid meshes. The pose can also be sampled
   without a GPU.

## Checks

`cargo test --locked -p sb-render --test animation_sessions` replays 240 changes across four models from
`parity-app/Generators/RendererAnimation.cs`. It compares the clock, root, node matrices and follower poses.
`cargo test --locked -p sb-render --test animation` checks playback boundaries, attachments and GPU skin ranges.
See [animation playback and skinning](../packages/renderer-animation.md) for adapter requirements.
