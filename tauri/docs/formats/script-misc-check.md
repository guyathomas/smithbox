# Check: script-misc

What the agent that checked it reported. All fixes are committed with the port.

## Found and fixed

- **Where:** sb-assets/src/tpf/headerizer.rs, headerize, for PC, PS3, PS4, Xbox 360 and PS5 **Problem:** A texture in a format of unknown size was refused when it had more images x mipmaps than bytes, and any texture when it had more images than bytes. C# returns a header with nothing behind it. Both limits are gone. The images are now joined as they are read, and a texture whose images are all empty returns at once, so damaged counts still can't take up memory or time. PS4 textures with more images than bytes still fail, as they do in C#: each image has a buffer of its own.
- **Where:** sb-assets/src/tpf/switch2.rs **Problem:** A texture was refused when less than half of its data was there, counted over all images. C# opens it and leaves the rest blank. If a cubemap's header says 6 images, C# counts 36 and still shows the first 6; Rust would have refused it. Whether real files have that isn't known. Now it only fails if the result would also be over 256 MB. The parity test no longer has an exception for this. In return a small damaged Switch 2 texture can take up to twice 256 MB of memory while it is converted, so the memory limits of both damaged-file tests are raised for that platform only.
- **Where:** sb-assets/src/tpf/switch2.rs **Problem:** A block height of 22 works in C# for a single image, but was refused. Results over 2 GB, which C# can't make, now fail before anything is allocated.
- **Where:** sb-assets/src/tpf/swizzle.rs, extract_tile **Problem:** A PS4 or PS5 texture with a negative width and a negative height could allocate up to 16 GB for a file of a few bytes, since the product is positive. The memory test missed it because it left out PS4. Such images now have at most 1 MB or the length of the data. The test has every platform but the Xbox One.
- **Where:** fixtures and tests **Problem:** Single changes to the Rust that passed every test. New cases: console_textures/every_platform.txt (odd textures of six platforms, and formats 1 to 131 on Xbox 360), mqb/edited.DarkSouls2Scholar_be (names that are too long or contain a null, point type 3), bhv/edited.6_base (version 7), bhv/edited.5_empty (struct D without a preamble), and tests of the MQB header checks, unused EDD descriptions, EDD version 3 without asserts, and Bhv::is.

No fault was found in the MQB, EDD, BHV or ASTC code itself.

## Found and left

- Textures whose bits per pixel x width x height reach 2^31 (such as BC7 of 16384 x 16384): C#'s number overflows, and it returns a tiny or wrong image. Rust reads the right size, or fails if the data isn't there. So Rust refuses some damaged textures of this size that C# "opens" as a header with a few bytes.
- Switch 2 textures over 256 MB with less than half of their data fail, and so do negative block heights, a few of which C# happens to calculate with.
- 64-bit offsets that don't fit in 32 bits fail in MQB (DarkSouls2Scholar) and long EDD files. C# cuts them. Only damaged files have them.
- An image of negative width and height over 1 MB fails. C# makes a blank one.
- The C# bugs in the author's report are as described there, and the output is kept.

## Checked and right

- Each C# class was read beside the Rust: MQB, EDD, BHV, AstcDecoder, Switch2Headerizer and Headerizer. DrSwizzler has no source here, so its part was only compared by results.
- Damaged files: 300,000 changed MQB, BHV and EDD files, half of them with asserts ignored, against C#: whether they can be read, the bytes written (for EDD, all the values), and for MQB and BHV also Is. All match but 2,372 with 64-bit offsets as above.
- Textures: 60,000 random ones of PC, PS3, PS4, Xbox 360, PS5 and Switch 2, with every DXGI format number and arbitrary sizes and counts, by the hash of the whole DDS file. All match but 49 of the overflow above, 3 Switch 2 textures over 256 MB, and 9 where the C# process ran out of memory. A further Switch 2 run stopped early when C# ran out of memory; of its 283 results, one was over 256 MB and 4 were C#'s memory.
- Nothing panicked with overflow checks on, and no texture took over 1.5 seconds.
- 31 single changes to the Rust were tried. Those that passed the tests and matter are now caught, but for two in BHV that only crafted files show: the transition params as an end of the state data, and the end of an empty struct D as the start of the strings. The comparison with C# above catches both.
- Regenerating left the existing fixtures byte-identical. sb-assets now has 2.34 MB of them (28 KB more) and sb-scripts 1.87 MB.

## Not verified

- No real game file was read. Whether the console textures look right is as unknown as for C#.
- EDD fixtures are made by hand in the layout C# reads.
- The real values of the image count for Switch 2 cubemaps.
- NaN floats become null in JSON, as in the other formats.
- Tested on Linux only.
