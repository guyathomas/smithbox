# Animation viewport

`ed_animation::viewport` previews a character and skeleton, including a bind pose when the character has no selected clip. It can show bones, joints, motion paths and comparison poses. A shared clock supplies the timeline and scene with the selected frame, including the lead-in when previewing a transition.

The bone gizmo transforms from the viewport back into the animation's local coordinates. The drag holds the source pose for multi-bone edits, uses inverse kinematics when appropriate, and records the completed gesture with the key editor. Selection and document changes invalidate pending work. The model, equipment and animation resources are per scene.

## Checks

- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-animation --test viewport` checks a generated character, key edits, transition frames and a temporary capture.
- `cargo test --locked -p ed-animation --lib viewport::` exercises the pose and overlay logic.
- In `ui`, run `pnpm exec vitest run src/editors/animation/viewport` to check clock changes and ordering of opacity writes. The headless `havok-anim-viewport.spec.ts` follows the timeline, toggles drawing options and previews a transition.
