# Projectile Editor

The project owns the selected bullet or spell, the editable Param rows and the simulation. `ed_projectile::viewport` builds the trajectory, trail, hit and attack overlays for the current frame, and obtains effect resources as needed. The timeline and viewport follow the same selected bullet and clock. Spell children can be shown separately.

Follow a bullet from the list to its spell and attack rows to edit the source data. The editor uses the same Param documents and undo history as the Param Editor. When a selected row disappears, the list picks a remaining row from the current filter.

The Param Editor offers **Jump → Open in Projectile Editor** on bullet and spell rows when the editor
is enabled. It recognizes the param type, including games with different table names. Opening a menu
item rechecks the exact row under the project lock, even if another row shares its ID. A link to the
playing row brings its table back into view after a manual switch without restarting playback.

## Checks

- `cargo test --locked -p ed-projectile --test projectile_sim` compares generated flights, ranges and spell children. The `viewport::` cases also cover filtering after deletion, Param edits and a scrubbed scene. Set `SMITHBOX_REQUIRE_GPU=1` for the image check.
- In `ui`, run `pnpm exec vitest run src/editors/projectile`. The headless `visual-projectile-ui.spec.ts` covers replay, framing, attack inspection and the visibility of individual spell bullets.
