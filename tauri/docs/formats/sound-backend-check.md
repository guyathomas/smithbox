# Check of the backend of the Sound Editor (script-sound-backend)

Two other agents checked `ed-sound` before it was merged. One compared it with the C# code, the other one tried to break playing,
decoding, exporting, saving and the locks. This is what they found and what came of it.

## Fixed

| Found | How bad | Now |
|---|---|---|
| The player held its lock while it closed the audio device. cpal waits there for its thread, which waited for the lock. 28 of 1000 stopped sounds hung, and with them every later call for the project | critical | The device is closed after the lock is released. 0 of 1000 hang with the real cpal, and `a_device_that_waits_when_it_is_closed` fails with the old code |
| A temporary file that was pushed out while it was in use was deleted under the next user of the same bank | low | Each file has a name of its own |
| Two exports of one bank to one folder at once took each other's unfinished files | low | The same |
| An edit whose sound another program had taken out of the bank stayed unsaved for good | low | The save drops it, as C# does |
| A save didn't tell the document of the bank | low | It does |
| `sound/stop` didn't end a `sound/play-number` that was still looking for its sound | low | Whoever starts or stops a sound later wins |
| On 24-bit devices a loud sound crackled when its rate was converted | low | Samples are limited |
| A mono sound was only on the left on devices with more than eight channels | low | On both sides |
| On Windows cpal's thread ends after any error, and the player took some for harmless: it would have said "playing" without a sound (from reading cpal) | low | It counts as a lost device there |
| Events with a capital letter, such as `C100000001`, were found, but no bank lists them | low | They aren't found |
| Events of shared projects came in another order than in C#, so that the play button could take another bank's sound | low | The order of C# |
| "Played by" had another order, a shared project was named with the file's own spelling, and the length of a replaced PCM sound was marked as approximate | cosmetic | As in C# |

What stays open is in [sound-backend.md](sound-backend.md) under "Known gaps".

## Compared and right

- 480 random projects of all ten games, some with damaged files, with edits and up to three saves: about 88,000 comparisons.
  Every saved file is the same byte for byte. 12 projects differ. 11 of them do in ways that are "different on purpose": sounds
  without a colour when the game's file is damaged, and Dark Souls II binders with two files of one name. In the last one two
  banks with the same name have another order, probably that of C#'s list of the folder.
- The real vgmstream r2168 for Linux: PCM16 with 1 to 8 channels, float, PCM8 and Xbox IMA, with and without loops. What is
  played is what the C# program would play, and exported files are the same byte for byte.
- The real cpal on an ALSA device without a sound card: seven sample formats, four pairs of rates, 1 and 2 channels on devices
  with 1 to 16, a device that is unplugged.
- 12 threads with over 100,000 calls in 30 seconds, and the project closed meanwhile: no hang, no panic, no file or process left.

## Not checked

- Real game files, and codecs of real games in the player (Vorbis, Opus, MPEG).
- Real audio on any system. The Windows and macOS code was only read and type-checked.
- Naming a sound was only read, as C# can't do it without the program.

## Tests that are still missing

Of 108 faults put in on purpose, the tests at that time missed 49, a few of which change nothing. Tests were added for the most
important. These are some that would still go unnoticed:

- **Player:** only the first 65,536 samples of a sound are played; it begins without waiting for enough; the end is cut off; an
  older session's device still gets samples.
- **Decoder:** its error output isn't read while it runs, which blocks it when there is much of it.
- **Export:** a cancelled one goes on inside a file, or leaves its unfinished file.
- **Loading:** a bank is read by two tasks at once; what was read before a save is put in after it.
- **Saving:** the size of the streamed file before the first save isn't remembered for a second try
  (`a_save_that_failed_in_part_is_done_later` passes without it); the warning names banks of other languages; a sound that is
  brought back gets its codec from the project's bank instead of the game's.
- **Listing and finding:** the limit of 500 matches; a sound without a type; Scholar of the First Sin's binders beside its shared
  projects; the order of banks whose names have `_`.
