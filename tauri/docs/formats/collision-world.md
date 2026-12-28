# First-person collision

Package `maptools-collision-world` uses `sb_collision::world` for geometry and movement. A collision set contains world-space triangle trees for the map parts and assets. A hit carries a shared reference to its mesh, including the map, placing entity ID, part name and source. An excluded prefab ID excludes all its members.

- `reader` resolves loose collision, paired HKXBHD and HKXBDT files, and object binders nested up to two levels. Map entries are tried in the requested order. Object archives use the first matching HKX in file order or a lone HKX. Missing data and malformed data are reported separately.
- The reader uses the shape key of each compressed triangle to retrieve its material. Other shapes and unlabelled materials use `u32::MAX`. A hundreds digit of 4 or 5 marks a slide surface.
- `TriangleTree` builds a twelve-bin surface-area hierarchy with up to six triangles per regular leaf. Non-finite and degenerate triangles are discarded. The returned triangle index refers to the tree order. The tree and its material array use the same order.
- `Capsule` tests an upright player against nearby triangles. `Controller` walks at 60 Hz with up to five substeps per frame, buffered jumps, air control, slope and step checks, and noclip. Use the interpolated feet for the camera and the actual feet for contact queries.

## Verification

Run `cargo test --locked -p sb-collision --test collision_world`. The reader tests reuse existing synthetic HKX fixtures from ten games. Other tests build nested BND3 and BND4 archives and BXF3 and BXF4 pairs. The reference program links the C# First Person reader, tree, capsule and controller. It checks the tree order and materials, hits and contacts, and five walks totalling 1,500 frames on a synthetic floor with a ramp, wall and stairs. Each trajectory checksum includes the exact float bits of the position, velocity, normal and interpolated feet on every frame.

Regenerate with `dotnet run --project parity -c Release-linux -p:Only=MaptoolsCollisionWorld -- MaptoolsCollisionWorld`. Retail collision data, controller feel and memory use on large loaded worlds still need in-game fixture or manual testing.

## View cache

The `ed_maptools::collision_world` module publishes the collision set for each Map Editor view. Tools that can wait call `build(cx, view, force)`. A camera hook calls `current(project, view)` and gets no set when the maps, their placement, collision documents or first-person settings have changed. A rebuild reuses unchanged trees and respects removals in the live collision bank. Forcing a build also rereads the on-disk sources. The worker publishes only when the captured view and documents are still current.

`map/collision-world/status` reports build progress, skipped parts, fallbacks, assets, memory and read errors. `map/collision-world/build` starts the same worker used by Rust callers. Run `cargo test --locked -p ed-maptools --test collision_world` for synthetic asset, split binder, transform, edit, undo and cache invalidation cases.
