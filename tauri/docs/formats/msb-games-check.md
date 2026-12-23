# Check: msb, the nine other games

What the agent that checked them reported: Sekiro, Dark Souls III, Nightreign, The Duskbloods, Armored Core VI, Dark Souls II, Bloodborne, Demon's Souls and Dark Souls. The authors' reports are `msb-<game>.md`. Elden Ring and the engine were checked before: `msb-check.md`.

## Found and fixed

Maps that were refused or couldn't be saved:

- **Where:** Armored Core VI, events without the data of their kind **Problem:** The map was refused. C# opens and saves it, though with zeros that refer to the first part and region **Fixed:** It opens, and the event stays without. Something set in it, or another kind, brings the data back. Test: `keeps_that_events_and_parts_lack_data`
- **Where:** Armored Core VI and The Duskbloods, parts that lack a block their kind has **Problem:** The map was refused. C# opens it, but can't save it **Fixed:** The same. Tests: `keeps_that_events_and_parts_lack_data`, `keeps_which_blocks_parts_have`
- **Where:** The Duskbloods, parts with a block their kind shouldn't have **Problem:** The map was refused. C# opens it and drops the block when it saves **Fixed:** The nine that C# can read are kept: GparamData and Unk88Data of map pieces, UnkA0Data of collisions, DisplayData, GparamData and Unk88Data of dummy assets, DisplayData and GparamData of dummy enemies, Unk88Data of assets. A new part has None there, where C# shows values that it doesn't save. Test: `keeps_which_blocks_parts_have`
- **Where:** The Duskbloods, assets whose inner offsets aren't those the C# writer uses **Problem:** The map opened, but couldn't be saved. Real maps may well be like this, as C# has its check switched off **Fixed:** The bytes are kept with their offsets, also if the asset moves. They can't be edited. With the known offsets but more data than is known they are kept too, where the rest was lost. Saving fails only if an offset leads out of the data. Test: `keeps_unknown_asset_data`
- **Where:** Bloodborne, the patrol of an enemy **Problem:** An index below -1 was refused. C# finds none there **Fixed:** The same. Test: `reads_a_negative_index_of_a_patrol`

Data that was lost:

- **Where:** Nightreign, events of kind AutoDrawGroup **Problem:** C# opens no such map. The Rust did, and would have dropped whatever data the event has, without a message **Fixed:** The bytes are kept. Also for the other five kinds without fields and MapOffset of The Duskbloods, where C# loses them. Test: `keeps_the_data_of_unknown_events`

Data that was wrong:

- **Where:** Armored Core VI, a region that becomes a kind without data **Problem:** It got an offset to nothing, where the maps of the game have 0 **Fixed:** 0. Test: `gives_no_data_to_a_region_that_becomes_a_kind_without_any`
- **Where:** `msb.md` **Problem:** It said that a reference such as `path {2}` is missing if its event is gone. It is counted again when saving, so it can also mean another event **Fixed:** The text. See below for what the editor has to do

The tables were changed through the generator `parity/MsbTables`. Only the events and parts of Armored Core VI and The Duskbloods and the events of Nightreign are different.

## Found and left

- Numbered references (`path {2}`, in Sekiro, Dark Souls III, Bloodborne and Dark Souls) go by position. If an earlier event with the same name is added, removed, moved or renamed, they silently mean another one. C# is worse: it always means the first. The Map Editor has to change them along with the event.
- PartIndex1 to PartIndex6 of assets in The Duskbloods, and SourceRegionIndex in Nightreign, are plain numbers, as in C#. They are wrong once entries are added, removed or moved.
- Type data of a kind that has none, struct 98 of The Duskbloods, and blocks of parts that C# can't read: the map is refused, unless asserts are ignored. C# opens some of these and loses the data. Its comments say that real maps have none.
- Bytes that follow the known fields of some kinds are lost, as in C#. An example is Unknown28 of The Duskbloods, where C# has a note about 128 more.
- Nightreign's RollingObjectOverride, FastTravelOverride and MapPlaceNameOverride get data when saved even if they had none. That is what C# does.
- A composite shape without its data gets eight empty references. C# makes them refer to the first region.

A way to notice all of these: compare a map with what it is saved as right after opening it, and warn if they differ.

## Checked and right

- Every `mod.rs` and `hooks.rs`, line by line against the C#, reading and writing apart.
- The generator gives the committed tables again for all ten games, so none was edited by hand. It gives the same files for the seven games that these fixes don't concern.
- A sample of the tables by hand: all events, routes, layers and most structs of parts in Armored Core VI; the common parts of events, regions and parts in The Duskbloods and Nightreign; regions and poses of Dark Souls III; poses, parts and an event of Dark Souls II; parts of Bloodborne; trees of Demon's Souls; an event each of Sekiro and Dark Souls. The tests compare every property and byte of the rest.
- Names: which lists get unique names, repeated event names, unused bone names (last, and stable when saved again).
- About 390,000 changed maps of the ten games against C#, a fifth with asserts ignored. Apart from the deliberate differences, both failed or both wrote the same bytes. Of the maps that differ, two are not excused by a test: in Dark Souls III an event without a name is still referred to, where C# loses that. The lists aren't in the repository.
- The fixtures of all games are byte for byte the same after generating them again.
- What the tests excuse. Those for missing blocks were too wide, and only cover what is kept on purpose now.

## Not verified

- No real map of any game. For The Duskbloods and Nightreign that matters most, as their C# is unfinished.
- Whether the games accept what is kept beyond C#. A saved map has what the original had, so nothing speaks against it.
- What the kept bytes mean.
- Only run on Linux x64.
