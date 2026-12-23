# Port: sound (script-sound-formats)

What the agent that wrote it reported. The C# is `src/Smithbox.Program/Editors/Sound Editor/Formats`.

## Crate

sb-sound, in tauri/crates. Knows nothing of projects, archives or playback.

## Ported

- FSB (`FsbFile`): FSB5 and FSB4 with full and basic headers, sample names, and decryption of the DS3 and SDT music banks
- FEV (`FevFile`): RIFF FEV and FEV1; banks, sound definitions, events with their layers, events of a shared project's bank,
  the bank a language's bank belongs to
- BNK (`WwiseBank`, `WwiseHirc`): v135 and v150 (and up to v122, as in C#); media, sound objects, bank names, and the way
  from an event to its wems
- Writing a bank with replaced wems (`write_bank`), byte for byte as C#
- WEM (`WemHeader`): codec, rate, channels, length, plug-in ID
- soundbanksinfo.mobnkinfo (`SoundBanksInfo`)
- The naming rules (`parse_sound_id`, `event_name`, `bank_alias`, `match_event_names`)
- Generator: parity-app/Generators/ScriptSoundFormats.cs, the first of parity-app. C# has no writer for most of these files,
  so the generator puts them together field by field, and C# says what is in them

## Not ported

- **Item:** `WemWriter` but `PluginIdFor` **Reason:** only reached when a sound is replaced by one's own, which is switched off
  (map-script-2.md §16). `PluginIdFor` is `WemHeader::plugin_id`.
- **Item:** `WwiseBankWriter.PrefetchPrefix` **Reason:** nothing uses it.
- **Item:** fields for C#'s survey tool only: `Node.ParentRead`, `BaseParamsPos` and `End`, `WemHeader.FmtBody` and `FmtSize`
  **Reason:** the program doesn't use them.
- **Item:** `Sample.Index`, `SoundDef.Index`, `Event.FirstDefIndex`, `Waveform.Type`, `Event.Type` **Reason:** the place in
  the list, the first of `def_indices`, and constants.

## C# bugs

- **Where:** FsbFile.cs, ReadFsb4 **Problem:** A sample with a size of 0 in a damaged bank is read again as often as the sample
  count says, until memory runs out. **Handled by:** Rust returns an error.
- **Where:** FevFile.cs, Read and SoundBanksInfo.cs, FevStrings **Problem:** Lists nested in lists are read recursively without
  a limit. From reading the code, not run. **Handled by:** Rust doesn't recurse; 200,000 deep is tested.
- **Where:** WwiseBank.cs, WwiseHirc.cs, WwiseBankWriter.cs **Problem:** A negative object size leads back to earlier objects,
  which are read again as often as the count says. **Handled by:** Rust returns an error once the objects have four times the
  file's size.
- **Where:** FevFile.cs, ReadLegacySoundDefs **Problem:** The search for the table ends when a wrong one breaks off in the last
  three bytes of the file (ArgumentException isn't caught there, other errors are). **Handled by:** Rust goes on searching.
- **Where:** FevFile.cs, ReadSoundDefs and ReadLegacySoundDefs **Problem:** The table of definitions is searched for byte by
  byte. In a damaged one every definition can look like the start of another table, and each is read to the place where they
  break off. A file of 512 KB made for it takes about 25 seconds, and one of twice the size four times that. **Handled by:**
  Rust remembers how many definitions can be read from a place, and finds the same table or none.
- **Where:** WwiseBank.cs, WwiseBankWriter.cs, SoundBanksInfo.cs **Problem:** Chunks, objects, wems and lists of a damaged file
  can be in the same place, so that half a megabyte takes gigabytes or minutes. **Handled by:** Rust returns an error once they
  have more than four times the file's size (sections that share their banks 16 times), or more events than there is room for.
- **Where:** WwiseHirc.cs, EventMedia **Problem:** A node is followed again for every action of an event that starts it.
  **Handled by:** Rust follows it once, with the same wems in the same order.
- **Where:** WwiseBankWriter.cs **Problem:** A chunk ID with bytes above 0x7F is written with question marks. **Handled by:**
  Rust writes the ID as it was.

## Deliberate differences

- "None" is an `Option`, not -1 (`loop_start`, `loop_end`, `data_size`, `sample_count`, `hirc_body`).
- A sound ID is a letter and a number (`SoundId`), not two strings. Displaying it gives the number as params have it.
- `match_event_names` returns both results, `events_for_bank` an iterator, and names that several things share are `Arc<str>`.
- Names, samples, objects, wems and lists that overlap in a damaged file are an error past a limit, so that a small file can't
  take all memory (`Budget` in data.rs). A good file has nothing that overlaps, and can't get near the limits.
- An object of a Wwise bank is left out, and counted in `parse_errors`, if what its counts say doesn't fit between its start
  and its end. C# keeps a few damaged music tracks whose sizes lead backwards, with a parent that is garbage.
- A size of -1 that is worked out for a sample of a damaged FSB5 is `Some(-1)`. In C# it is the same as none.
- Error texts that are .NET's own are worded differently.

## Api

```
FsbFile<'a> { version, codec, was_encrypted, samples: Vec<Sample>, bytes: Cow<'a, [u8]> }   // bytes: for vgmstream
  ::read(&[u8]) ::looks_like_fsb(&[u8]) ::try_decrypt(&[u8])
Sample { name, sample_rate, channels, sample_count, loop_start, loop_end, codec, data_size } .has_data() .seconds()
  // vgmstream's subsong is the place in the list + 1

FevFile { strings, sound_defs: Vec<SoundDef>, events: Vec<FevEvent>, error, legacy, bank_names }
  ::read(&[u8]) ::read_bank_names(&[u8]) ::read_strings(&[u8])   // the last is SoundBanksInfo.FevStrings
  ::language_base(&str) ::is_event_name(&str) .events_for_bank(&str)
SoundDef { name, property_index, waveforms: Vec<Waveform> }
Waveform { weight, path, bank, bank_name, index, length_ms } .file_stem()
FevEvent { name, offset, layer_count, first_layer_instances, def_indices, layers_found, partial } .complete()

WwiseBank { version, bank_id, in_bank_media: Vec<Media>, sounds: Vec<Sound>, event_ids, bank_names, hirc_body }
  ::read(&[u8]) ::plugin_name(u32) ::hash(&str)
Media { id, offset, size } .data(&bank)   Sound { id, plugin_id, stream_type, source_id, .. } .is_streamed() .is_generated()
WwiseHirc { version, nodes, actions, events: Vec<HircEvent>, parse_errors } ::read(&bank, hirc_body, version) .event_media(&event)
write_bank(&bank, &HashMap<u32, WwiseMediaReplacement { wem: &[u8], plugin_id, old_streamed_size }>)
  -> WwiseBankWriteResult { bytes, media_replaced, prefixes_replaced, sources_patched } .changed()

WemHeader::read(&[u8]) -> Option<..>   // the first 512 bytes are enough
SoundBanksInfo { event_banks: IndexMap<u32, Vec<u32>>, .. } ::read(&[u8])

parse_sound_id(&str) -> Option<SoundId { kind, number }>   .name(), such as c107001001   event_name("Play", id) -> String
file_stem(&str) -> &str   // samples and what refers to them are compared by it
bank_alias(&str) -> Option<BankAlias>   match_event_names(&unnamed, &sounds, bank) -> EventNameMatches { names, guessed }
```

## For the later packages

- `WemHeader::plugin_id` is `None` where C# has 0, for codecs a bank can't have. Refuse such a wem before replacing.
- Empty `def_indices` in an event mean that its layers couldn't be read (C# `FirstDefIndex < 0`), not that it has no sounds.
- Renaming the banks of a copied character (CharacterCopy.cs, RenameSoundBank) belongs to visual-character-scale. For a BNK it
  changes only the ID at byte 12, to `WwiseBank::hash("cs_<ID>")`, so that package needs this crate, which its row in
  packages.tsv doesn't say. In .fev and .itl it replaces names at equal length. A .fsb is copied unchanged, unlike what
  map-visual-2.md says.

## Changed existing

- tauri/Cargo.lock: the entry of the new crate (written by cargo)

## New dependencies

- None. regex and indexmap are those sb-fx uses.

## Unverified

- No real game file was available. The files are made after C#'s comments and code, so a mistake in what C# expects of real
  files isn't seen here. The C# comments say that a survey of all the games' files supports them.
- `file_stem` follows C# on Windows but for paths without a folder that start with a drive (`c:name.wav`).
