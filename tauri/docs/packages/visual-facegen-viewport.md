# FaceGen viewport

`ed_facegen::viewport` keeps a private model pool per view so edits to the head, hair and skin cannot deform or recolor a character shown elsewhere. Changes to sculpting controls update the mapped vertices and face seam. Texture work combines the complexion, generated color channels and decal settings. When no tint applies to a part, it keeps its original material.

The controls can frame the head, spin the character, switch body parts and toggle shaping. The rendering tool shares the map lighting preview, and the capture hooks can request a stationary pose.

## Checks

- `cargo test --locked -p ed-facegen --lib viewport::` covers shape weights, mapping and tinting.
- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-facegen --test facegen_core viewport::` exercises a generated head through loading, shaping, framing and cleanup.
- In `ui`, run `pnpm exec vitest run src/editors/facegen/viewport` for the controls. The headless `visual-facegen-viewport.spec.ts` checks the rendered image as well as changes to the controls.
