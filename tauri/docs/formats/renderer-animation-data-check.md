# Check: renderer-animation-data

What the agent that checked it reported.

## Found and fixed

- **Where:** animation_data/reader.rs, `scene` **Problem:** A small file could take all of the memory. Only clips bound to several skeletons were counted, but a quantized clip has what doesn't move only once: 5 clips in a file of a few kilobytes decoded to 1.1 GB, and nothing limited their number. Before the fix, the new test was killed for lack of memory. All clips of a scene are now counted before any is decoded, and may take 1 GB.
- **Where:** animation_data/package.rs, `find_character_binders` **Problem:** Binders whose names have a ß, ı or ſ were in another order than in C#, and the first binder gives the skeleton. .NET leaves these letters as they are when it ignores case. In 3,000 random folders with such names 1,261 still differed when only ß and ı were taken care of, now none.
- **Where:** animation_data/sibcam.rs, `interpolate` **Problem:** Just after a key, where the way to the next one rounds to 0, the turn of the camera was taken apart and put together again and differed in its last bits. C# returns the key.
- **Where:** animation_data/clip.rs, `block_of` **Problem:** A spline clip with -2147483648 frames per block had another block than in C#. Only at a frame of infinity, and only in a damaged file. No test shows it: the blocks of the fixtures give the same there.
- **Where:** animation_data/anibnd.rs **Problem:** `AnimationPackage.ListsAnimations`, by which the Animation Editor finds the assets with clips, was missing. It is `GameBinder::has_animations` now.
- **Where:** animation_data/rig.rs **Problem:** It had its own copy of `Node::compute_local_transform`, which sb-assets has in the exact form since #42. The copy is gone.
- **Where:** the models of the generator **Problem:** The tests would have failed on Windows, whose sines are rounded differently: some nodes could only just be inverted, or had a scale near 0, so that their inverses were quite other numbers. The nodes are now either plainly invertible or not at all.
- **Where:** the report **Problem:** .NET's sort can also swap equal entries if there are exactly 3, not only beyond 16.
- **Where:** the tests **Problem:** Changing the Rust on purpose showed what no test noticed: weights and frames that aren't finite, retargeting that rounds, skin weights that add up to nothing, spline clips with fewer blocks than their float slots, the axis of a root motion, two clips for one skeleton, names that are missing, tagfiles of no known format, the first of several skeletons of a model's own, two files with one ID, a damaged binder of a model that plays the animations of another, rumble keys out of order, negative IDs of dummies. Each has a test now. The generator makes the ones it can.

## Found and left

- sb-havok refuses some damaged files that C# reads (item numbers beyond 32 bits, arrays that end outside of the file, a tagfile cut within its last section), and in 4 of 29,900 files reads one that C# refuses. A clip in such a file plays in only one of the two.
- C# can't sample a clip whose spline data is damaged. Rust gives no movement or the reference pose there.
- The size of a quantized clip is estimated from the number of tracks in its object. A made-up file whose data has another number can still take 256 MB for each clip. That isn't refused, because C# doesn't either and sb-anim keeps the number to itself.
- A package keeps every clip that was asked for, as in C#. There is no limit for all of them together.
- `f32::mul_add` is slow in every crate, since the build doesn't count on the FMA instruction. pose.rs has its own product for that. One in sb-io would serve all.

## Checked and right

- Each C# class was read beside its Rust counterpart: order, types, conditions, defaults, messages and their priorities. The C# faults and differences in the report hold against the source.
- Scratch comparison with C#, bit for bit, with Rust built with overflow checks: 4,300 models with 34,400 poses of up to 12 layers (all kinds, odd weights, masks and frames, loops, parents outside and after their children, names twice or in other case, retargeting), 4,300 root motions, 4,300 FLVER0 and FLVER2 models (one with 32,767 nodes, indices outside of every table, weights that are NaN), 4,300 slerps, decompositions and inversions: no difference. 8,300 rumble cameras, a quarter of them damaged: only the order of keys on one frame.
- 3,600 random packages: which binders, which skeleton, which order, what is logged and every clip. The only differences are the cut tagfiles above.
- 29,900 Havok files with damaged objects or bytes, each read as skeleton, clip, ragdoll and scene and then sampled. Nothing panicked, and the slowest reading took 54 ms. C# hung on 4 files. Rust read these in under 1 ms. C# also overflowed its stack on a tagfile with a type that inherits from itself, which ends the program. sb-havok has an error for that.
- 99 changes to the Rust, none of them among those of the porter. 34 passed all tests at first. 20 of these have a test now. The others have no effect that can be seen, but for two that move a limit, one that needs a parent 200 bones away, and one that lists float tracks without data.
- Threads that ask for one clip get the same one, and it is decoded once. Clips and packages are `Send` and `Sync`.
- `Cargo.lock` has only new entries. No package was added that the notices would need.

## Not verified

- Files of the games, and Oodle. There are none on this machine.
- Windows. Instead the tests ran with every sine and cosine moved to the next number up, down, or either, and with the tolerance they have there. They pass.
- The speeds in the report weren't measured again.
