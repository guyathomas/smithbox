# Check: recast

What the agents that checked it reported. Four looked at it separately: one at the first half of the steps, one at the
second half, one at the API, the report and the repository's rules, and one from outside with its own fuzzer. The last one was
stopped before it wrote its report. Its cases had shown no difference, and its deliberate mistakes are among those below. Everything
marked as fixed is in the crate.

## Problems

For the settings that `NavigationGenerator` can give (no border, 3 to 6 corners per polygon, a positive cell size), no
difference was found in any mesh. The faults were at other settings, in memory use, in the report and in the tests.

- **Where:** contours.rs, build_contours **Problem:** With a border below zero all corners were moved. The C# moves them only if the border is above zero. **Fixed:** true
- **Where:** contours.rs, build_contours **Problem:** A border of 2^30 or more panicked where overflow is checked. The C# wraps. **Fixed:** true
- **Where:** heightfield.rs, Heightfield::new **Problem:** A grid with a negative side was an error. The C# goes on when the product of the sides isn't negative, and ends with an empty mesh. **Fixed:** true
- **Where:** heightfield.rs, Heightfield::new **Problem:** A grid just below 2^31 columns was made, with 8 GB of memory. .NET has no list that long, so the C# throws. **Fixed:** true
- **Where:** heightfield.rs and compact.rs **Problem:** Every column of a grid was written to at once, so a large and nearly empty grid used 12 bytes for each cell, and Linux could end the program. The C# leaves its arrays untouched. The memory now comes zeroed from the system. **Fixed:** true
- **Where:** mesh.rs, build_poly_mesh **Problem:** A huge number of corners per polygon ended the program for lack of memory. It is an error now. **Fixed:** true
- **Where:** regions.rs, merge_and_filter_regions **Problem:** The list of regions ended the program when memory ran out, instead of giving an error. **Fixed:** true
- **Where:** heightfield.rs, compact.rs, contours.rs **Problem:** Sizes could be changed after the lists were made, and then almost every step panicked. A heightfield's are now read with functions. **Fixed:** for heightfields; see below for the others
- **Where:** mesh.rs, PolyMesh::poly **Problem:** The comment called the order of corners clockwise, the opposite of what the generator calls it. Whoever trusted both would have turned every polygon over. **Fixed:** true
- **Where:** lib.rs **Problem:** The generator needs the C#'s rule for bounds with coordinates that aren't numbers, and the crate had it only for itself. `bounds` is public now. **Fixed:** true
- **Where:** lib.rs **Problem:** The licence of DotRecast was named but not included. It is in the crate's folder and in the notices now. **Fixed:** true
- **Where:** recast.md **Problem:** The list of failures lacked the one a large real map is most likely to hit (65,534 corners), and said 62 layers for 63. Two sentences about `build` and the tests were inexact, C# bugs weren't listed, and polygons of 1 or 2 corners weren't named as a difference. **Fixed:** true
- **Where:** tests/fixtures **Problem:** The files lay outside a folder of their own. **Fixed:** true
- **Where:** tests/fixtures **Problem:** 157 deliberate mistakes were made in the code, one at a time, and many passed all tests, though the code was right in each place. New cases were added for them: larger maps with storeys, corridors, volumes and many small areas, and more settings and shapes at the edge of a rule. **Fixed:** see "Tests"

## Found and left

- Hand-made contours and compact heightfields with wrong indices panic. The C# throws. The crate's own functions never make such data.
- Linux can still end the program when a grid needs more memory than there is, since it promises memory that it doesn't have. Windows refuses it.
- The errors for too many holes in a region, and for too many corners in the hole around a removed vertex, were never reached by any input, so these were compared by reading only.

## Checked and right

- Every C# function was read beside its Rust counterpart, in both directions.
- .NET's sort: 40,500 lists in the same order, among them ones made to reach its heap sort.
- 3,000,000 random settings give the same whole numbers, and 4,000,000 slopes the same cosine.
- More than 32,767 regions, more than 65,535 edges, corridors of more than 40,000 steps, and exactly 65,533 and 65,534 corners.
- About 370,000 cases compared by the checkers' own programs, apart from sorting and settings.
- Regenerating the fixtures gives the same bytes.

## Remaining risks

- No real collision was tested. That needs maptools-nav-generate and game files.
- Tested on Linux x64 only. On Windows the cosine of the greatest slope could differ in its last bit, which matters only for a triangle with exactly that slope.
