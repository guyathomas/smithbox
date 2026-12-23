# Check: sound

What the agents that checked it reported: one each for Wwise, FMOD and the tests, and one more for each that tried to refute the
findings.

## Found and fixed

- **Where:** crates/sb-sound/src/bank.rs, bank_writer.rs **Problem:** The limit on overlapping objects was for each HIRC chunk,
  and bank names and the places of media IDs had none, so a small damaged bank took gigabytes or minutes. One limit now
  counts for the whole file (`Budget`).
- **Where:** src/bank_writer.rs, write_bank **Problem:** Up to 2 GB were written before it noticed that the media overlap or don't
  fit. The size is now worked out before anything is written.
- **Where:** src/hirc.rs, read **Problem:** A music track whose clip count leads backwards was read again for every clip. Such an
  object is now left out and counted as an error.
- **Where:** src/hirc.rs, event_media **Problem:** An event that repeats an action, or nodes in a circle, had the same tree walked
  again each time. The new test took 61 seconds before. Each target is now followed once.
- **Where:** src/banks_info.rs, read **Problem:** 5 MB with lists that share their entries took 647 MB. The pairs of event and
  bank are now limited by the file's size.
- **Where:** src/fev.rs, both readers of definitions **Problem:** Every false start of a table was read to its end, so a damaged
  project of 512 KB took half a minute, in C# too, and four times that for twice the size. What can be read from a place is now
  remembered.
- **Where:** tests **Problem:** About 1,900 changes to the Rust, made on purpose, showed what no test noticed: most limits in
  fev.rs, codec names, and parts of the bank writer and of the layout of objects. Files from C# for them were added, and
  `changed.txt`, for which C# read six small files with every value in every place. None of it hid an error.
- **Where:** tests/fixtures/fev/riff_waveform_type **Problem:** The table it was made for was never read, as a good one came first.
- **Where:** tests/parity.rs, compare **Problem:** The order of the keys in JSON objects wasn't compared, and with it that of
  nodes, actions and found names. It is now, and was right. Other crates leave the order out on purpose.
- **Where:** parity-app/Generators/ScriptSoundFormats.cs **Problem:** A damaged bank could by chance have a chunk ID that C#
  writes with question marks (a known difference). Those are left out now.

## Found and left

- Many events that each start the whole tree still take long, because what they return is that long. As in C#.
- A few damaged music tracks that C# reads with a garbage parent are left out in Rust.
- Near 2 GB sizes wrap in C#. Rust returns an error, or a bank in which the objects after that place are unchanged; the bank
  can't be read by either, so the program never gets that far.
- A sound project of 512 KB in which tables seem to start inside of sounds takes 3.4 s, in C# 1 to 1.4 s. The time grows with the
  size and not with its square, and no real file is like that.
- A bank named with digits above U+FFFF gets an alias in Rust and none in C#.

## Checked and right

- Wwise: 1,080,000 inputs (banks, wems, soundbanksinfo), most of them damaged, in C# and Rust. About 184,000 intact banks gave the
  same values and the same written bytes. About 220 inputs differed, all but one near 2 GB; that one is the damaged track above.
- FMOD: 577,000 files, 460 of them of several MB, and 3,465 made by hand on both sides of each limit. Everything that differed is
  in the list of deliberate differences in sound.md.
- Rust was built with overflow checks. Nothing panicked.
- Each C# class was read beside its Rust counterpart: order of reads, signs, early exits and defaults.
- The rules for names: 6,000,000 random names, 5,285,280 with nearly every character in 26 places, and the 894,528 that come from
  the name lists in Assets/SOUND/Wwise. Only the digits above and the Kelvin sign differ.
- An intact bank of 106 MB is read in 0.01 s, and written with 200 replaced sounds in 0.2 s, as in C#.

## Not verified

- No real game file was available. That intact files stay below the limits follows from their layout.
- About 150 of the changes on purpose still pass the tests. They were judged by reading: they have no effect, or only move a
  limit against damaged files.
- C# ran on Linux only. On Windows it also takes `:` for the end of a folder in the path of a sound (`c:name.wav`).
- The comparison programs are not in the repository. The crate's tests repeat a smaller version of them.
- Files near 2 GB.
