# Map scene dressing

Grass uses the model's GRASS sidecar and six MSB slots. The live GrassTypeParam supplies the mesh, scales, angles and spacing. A separate seeded stream per slot keeps the placement repeatable. A density, model, name or regulation edit rebuilds the scatter. Placement, group and selection changes reuse the instance buffers. Invalid patches are logged and skipped. A slot exceeding 8,388,608 sample attempts or 64 MiB of transforms is rejected to bound work on corrupt input.

AEP placements in DB and DB_NT resolve members and local transforms from the prefab map. The viewport keeps a selectable box for the root. Member meshes and available collisions select the root and follow its placement. The SpeedTree list gates placeholders for games whose vertex layout is unsupported.

Sekiro EDGE points, pull lines and segments share placement helpers with the Model Editor. WALL and NOJUMPWALL use the low collision's shape keys in body space. Only leaf cells are filled. Wall triangles and no-jump triangles use different offsets. Selection highlights apply to all placements of one collision EDGE file, while object EDGEs stay read-only. The wall and EDGE settings in the viewport filters apply independently.

## Checks

- The `MapSceneDressing` parity generator writes a tilted GRASS fixture with a shared edge and 24 randomized patches. The tests compare every transform in order, including degenerate faces, sloped terrain, variable density and spacing, and fixed and random orientation.
- `cargo test -p ed-map --lib scene::` covers scatter bounds, cell splitting, barycentrics, ray direction and nearest triangle selection, and low collision naming.
- `cargo test -p ed-preview --lib edges::` checks cylinder endpoints, pull points and selected markers.
- `cargo test -p ed-map --test scene` checks the view lifecycle and filter masks with Vulkan. The synthetic maps do not cover an installed game's AEP or Sekiro assets.

For checks with game assets, see G97 and G116 in [the verification list](../PROGRESS/to-verify.md).
