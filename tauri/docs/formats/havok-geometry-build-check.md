# Check: havok-geometry-build

What the agents that checked it reported: one each for the convex shapes, compressed meshes and the meshes of the older
games, and the one that checked sb-collision. Everything marked as fixed is in the crate.

## Problems

- **Where:** src/hull.rs, `Hull::from_polytope`, used by `set_mass_properties` **Problem:** a stored face without corners whose first index is past the end of the list was an error. C# reads no index of such a face and gives the shape its mass. Only damaged or hand-edited files have this. **Fixed:** true
- **Where:** src/builders/convex.rs **Problem:** two comments were wrong. Spheres of 2019 (AC6) get no mass properties, without a message, and files store the indices of vertices as bytes, not the vertices. **Fixed:** true
- **Where:** src/builders/mesh_shape.rs and compressed_mesh.rs **Problem:** comments said that DS2S has compressed meshes (it has hkp meshes), and that a triangle whose last two corners are the same is always read as a convex piece in a large mesh (it can be). **Fixed:** true
- **Where:** src/collision.rs, `submeshes` **Problem:** after a mesh of the older games was replaced, the old one was still shown beside the new one until the file was read again. Going by its code, C# only shows the old one then. Meshes that the file no longer uses are left out now. **Fixed:** true
- **Where:** tests/convex_build.rs and compressed_mesh_build.rs **Problem:** four deliberate faults passed the tests: another tolerance for opposite sides of a box, no least thickness of a fitted box, an unstable sort of points at the same distance, and sorting by Z when triangles spread as far along Y. Ten new cases catch them. **Fixed:** true
- **Where:** src/builders/hkp.rs, `copy_object` **Problem:** a shape couldn't be copied between DES files of Havok 5.5 and 5.1. C# has one set of classes for both. **Fixed:** true
- **Where:** src/builders/mopp.rs **Problem:** a mesh with a NaN vertex got a MOPP offset with other NaN bits than in C#. **Fixed:** true

## Found and left

- `collision::convex_hull`, which shows shapes, makes far too many faces for flattened shapes of many points, as C# does. 255 points gave up to 13,337 faces, and 1,000 points took up to 6 seconds. C# hadn't finished one shape of at most 1,500 points after 55 seconds. `Hull::build`, which makes the shapes that are stored, doesn't have this
- `Hull::build` compares every point with every other, as C# does: 50,000 points take 2.2 seconds. An editor should run it in the background
- Triangles whose last two corners are the same can become more triangles in a large mesh: 7,200 went in and 11,532 came out. The Collision Editor's Merge can pass such triangles, so the port of Merge has to drop them first
- A mesh with more than 65,536 vertices shared between sections is refused, as in C#. Large terrain fails that way: 319,200 triangles 0.9 m apart did, 79,800 worked. The editor should explain the error
- `circle` and `semi_circle` take hundreds of millions of segments, as in C#. The editor should set a maximum
- `build_convex` always takes USE_NORMAL_TO_FIND_SUPPORT_PLANE out of the flags it is given. C# does that for 2016 and 2018 only, but no caller gives flags for the others
- When two bodies of a DS1R file share a shape and one is edited, C# writes the arrays that both shapes still have once, and the Rust twice. The contents are equal. The arrays of sb-havok can't be shared
- `copy_object` copies again at every call. When two bodies get shapes from the same template mesh, whose convex shapes aren't in its `shapestorage`, C# writes those once and the Rust twice
- When one mesh has NaNs with different bits, the Rust may write another of them than C# does
- `mopp::query` and `mopp::all_terminals` are only used by the tests, as in C#
- The triangles that `hkp::read` gives may have indices past the vertices, or negative ones, if the file has them

## C# bugs

- `PackVector3` counts through two billion scales for vectors below about 1e-41, which takes minutes. The Rust starts at the smallest useful scale
- Rounding can make a hull fail or stay open. Of 180,000 rough point sets, 1 failed and 163 stayed open. The Rust gives an error and the same open hull

## Checked and right

- Every C# member was read beside its Rust counterpart, and every member with a live caller is ported
- **Convex shapes:** 12,200 point sets with their hulls, 20,800 hulls with their mass and boxes, and 13,600 whole files of DS3, BB, SDT, ER, NR, DB_NT and AC6 are the same. So are 5,500 files with damaged shapes, since the fix
- **Compressed meshes:** 7,500 meshes give the same build or are refused by both, and one of 2,785,600 triangles is the same. Of 63,135 files for 9 games, all 33,750 of ordinary meshes are equal. Of the rest, 873 with NaN vertices differ; in the five compared byte by byte, only the bits of the NaN did
- **Simple shapes and material names:** 6,000 shapes and 60,000 names are the same
- **MOPP code:** 11,000 meshes of up to 60,000 triangles give the same code. 400,000 random programs give the same answers
- **Older games:** 36,793 edits of 18,429 files of DES (5.5 and 5.1), DS1, DS2, DS2S and DS1R, with shared shapes and templates from other files. 17,340 files are equal, 996 differ only in the DS1R arrays above, and 93 can't be written by either side
- **Speed:** compressed meshes of 80,000 to 230,000 triangles take 0.2 to 1.3 seconds, and 0.9 to 4.6 in C#. A mesh of the older games takes 1.8 seconds for a million

## Remaining risks

- No real game file was tested, and no game has loaded a shape made by the Rust code
- Tested on Linux x64 only. Circles, half angles and packed mass properties use the C runtime's functions, so a last bit may differ on Windows, as it does in C#
- Files were written without a compendium. ER's and NR's own files use one, which is up to sb-havok

## Tests

In tauri: cargo fmt --all --check and cargo clippy -p sb-hkgeom --all-targets --locked -- -D warnings are clean, and all tests
of sb-hkgeom pass. The comparisons above were made by scratch programs that aren't in the repository.

For the convex shapes and compressed meshes, of 37 single changes to the Rust, the tests caught 27. Four more are caught by the new cases. The others have no effect in
practice, or only for rare counts of points and extremely small meshes.
