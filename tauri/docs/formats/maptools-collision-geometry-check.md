# Check: maptools-collision-geometry

What the two agents that checked it reported, one for editing meshes, new shapes and fall walls, and one for cutting,
simplifying, planes, models and names. Everything marked as fixed is in the crate.

## Problems

No wrong output was found. The faults were in speed, comments and tests.

- **Where:** src/fall_walls.rs, `Ground` **Problem:** a ground triangle filled up to 65,536 cells of the search grid, as in C#. 2,000 triangles of 500 m took 13 seconds and 1.4 GB (42 seconds in C#). The limit is 4,096 cells now, which takes 0.8 seconds and gives the same walls. **Fixed:** true
- **Where:** src/subtract.rs **Problem:** every cut put all vertices of the mesh into a hash set. A small box in a mesh of 200,000 triangles or more took 45 to 190 ms, sometimes longer than C#. It takes 17 to 88 ms now. **Fixed:** true
- **Where:** tests/shapes.rs and fall_walls.rs **Problem:** nothing tested an hkp mesh that is moved but not painted, undoing, a shape on two bodies, or the exact limits that decide on fall walls. Of 48 deliberate faults, 27 passed the tests. 20 of those are caught now, and five can't change a result. **Fixed:** true
- **Where:** tests/collision_geometry.rs **Problem:** two more deliberate faults passed: counting ID 9000 as the highest used one, and not masking a vertex's node number to a byte. **Fixed:** true
- **Where:** comments in shapes.rs, flver.rs, naming.rs and fall_shapes.rs **Problem:** DS2S was named among the hknp games, and some comments left out what a caller needs to know. **Fixed:** true
- **Where:** missing **Problem:** the weld of a model's triangles, which both Create tabs do before they simplify, wasn't in any crate. It is `weld` now, and compared with the Model Editor's. This was added after the check. **Fixed:** true

## Found and left

- A C# bug in `subtract`: where an edge of a triangle passes through an edge of the box, or almost, the triangle can stay whole over the hole, with a part of it added a second time. It happened to 3 of 90,158 cut triangles in ordinary meshes, and is likeliest when box and mesh are on the same grid. It should be fixed on purpose later, once the port may differ from C#
- A cut also drops every triangle of at most 1e-8 square metres anywhere in the mesh, and doesn't count it, as in C#
- Simplifying an exactly flat mesh takes almost quadratic time: 28,800 triangles took 4 to 12 seconds, and 21 to 51 in C#. The app should do it in the background, with a way to cancel
- With locked borders, a mesh full of T-junctions can't get near its target, as in C#
- When one of two bodies that share a shape is edited in a DS1R file, the file gets 400 to 1,000 bytes larger than C#'s. See havok-geometry-build-check.md
- The graph never gets smaller. Every commit and every undone shape stays in it until the file is read again. Only what is used is saved
- `Body::shape` is a copy: after `set_shape`, a caller has to call `bodies` again
- `PortCollisionNr` puts a shape of ER into a file of NR. `hkp::copy_object` only copies within a game, so that port needs another way
- DB_NT's fall protection bodies have motion properties 0, those of the other games `NO_MOTION_PROPERTIES`. The caller has to pass the right one

## Checked and right

- Every C# member was read beside its Rust counterpart, and every live caller gets what it needs
- **Editing:** 3,300 random sessions of edits, commits, undo, new shapes, templates and saving in 12 games, with 4,609 shapes built. State and file were compared after each step. They only differ in NaN or infinite corners, and in the DS1R arrays above
- **Fall walls:** 15,000 cases with 161,473 wall bodies, and 840 files of ER, NR, DB_NT and AC6, are the same
- **Cutting and simplifying:** 90,700 cuts and 72,000 simplifications of small meshes, and 56 of meshes with 6,000 to 330,806 triangles, are the same
- **Models:** 2,073 models read the same, in all versions and containers but Oodle and Zstandard
- **Names and planes:** 855,000 names for 13 games and 361,200 planes are the same
- **Damaged input:** 57,450 models, 6,300 files and 7,200 graphs gave no panic and no hang

## Remaining risks

- No real game file was tested
- Tested on Linux x64 only. Rotated nodes use the C runtime's sine and cosine, which differ in the last bit on Windows, in C# too
- The tests in the repository have no files of NR and DB_NT. Those were only compared by scratch programs

## Tests

In tauri: cargo fmt --all --check and cargo clippy -p sb-collision --all-targets --locked -- -D warnings are clean, and all
tests of sb-collision pass. The comparisons above were made by scratch programs that aren't in the repository.
