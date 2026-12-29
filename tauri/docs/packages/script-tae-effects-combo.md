# Time Act media and combos

The Time Act viewport supplies positions for effect cues and projectile launches using the current pose and attached weapons. Sound, camera shake, floor effects and transient markers follow event timing. Stopping playback clears active media. Seeking or looping rebuilds the active intervals so a previous frame cannot keep emitting.

The Combo Builder stores an ordered list of steps. Reusing a clip is allowed. During playback each step starts from the movement of the preceding step and can blend its starting pose. Baking samples the resulting motion, trims and shifts the event intervals, and adds the animation and Time Act as one undoable change. The target animation must round-trip through the game's file numbering rules. Overwriting a clip requires confirmation against the current animation bank.

## Checks

- `cargo test --locked -p ed-tae --lib viewport::` includes C# comparisons of baked clips and regression tests for the 100-second event sentinel and wrapped IDs.
- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-tae --test viewport` checks repeated steps and a single undo after baking.
- In `ui`, run `pnpm exec vitest run src/editors/tae/viewport`. The headless `script-tae-playback.spec.ts` also builds, loops, stops, bakes and undoes a combo.
