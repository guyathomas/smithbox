# Port: msb, The Duskbloods (network test)

The engine and the rules for every game are in `msb.md`. This covers the module `db_nt` of sb-msb, the C# class `MSB_DB_NT`.

The C# is unfinished here: it can't save a map with assets that it has read. So this port does more than the C#, and that part has no reference.

## Ported

- Every kind of model, event, region, route and part, with the kinds the C# declares but can't read
- Saving maps with assets
- That nothing checks the offset after the last param

## Not ported

- **Item:** The names of the parts an asset refers to (PartName1 to PartName6) **Reason:** The C# has them, but doesn't fill or use them. The indices PartIndex1 to PartIndex6 are kept as numbers, so they are wrong once parts are added, removed or put in another order

## C# bugs

- **Where:** Part.Asset, ReadTypeData **Problem:** Skips the four structs InnerStruct68 to InnerStruct80, so a map with an asset fails to save **Handled by:** Read if the offsets are where the C# writer puts them (0xA0, 0xE0, 0x120, 0x160). Anything else is kept as it is, but can't be edited. Only if an offset leads out of the asset's data does saving fail, with a message
- **Where:** Part.SceneGparamStruct **Problem:** The reader leaves out Unk2C, the writer doesn't. Each save moves Unk30 to Unk5C on by one place and loses the last. All are hidden, and probably 0 **Handled by:** Unk2C is read, as in Nightreign
- **Where:** Model.PrefabAsset **Problem:** Has the number of Asset, 10, instead of its own, 11. The C# refuses a map with such a model, and writes a new one as an asset **Handled by:** It has 11
- **Where:** The regions EnemySpawnPoints, SoundStates and OpenCharacterActivateLimits **Problem:** The C# has these lists, but refuses a map with such an entry, and leaves them out when it saves **Handled by:** Read, and written after all other kinds
- **Where:** Parts whose data doesn't fit their kind **Problem:** The C# doesn't check. Without data the kind should have, saving fails. Data the kind shouldn't have is lost when saving, or can't be read **Handled by:** A part without a block stays without it until something is changed in it. A block that the C# can read but wouldn't write is kept (GparamData, Unk88Data, UnkA0Data and DisplayData of some kinds), and a new part has none. Any other is refused, unless asserts are ignored
- **Where:** Event.MapOffset **Problem:** Has no fields, so data it may have is lost **Handled by:** Its bytes are kept, but not shown
- **Where:** Region, struct 98 **Problem:** Its offset is ignored and written as 0 **Handled by:** An offset that isn't 0 is refused, unless asserts are ignored
- **Where:** New enemies and new MapConnection regions **Problem:** SceneGparamData and ConnectionMapID are null, so they can't be written **Handled by:** Always there
- **Where:** Event.PatrolRoute and Event.BirdRoute, RegionNames **Problem:** Looked up without their owner **Handled by:** Like all other names

## Deliberate differences

- What "Handled by" says above

## Tests

- `cargo test -p sb-msb --test db_nt`. Fixtures are from `parity/Generators/MsbDbNtFixtures.cs`: an empty map, two of every kind but assets and models of prefabs, duplicate names, other versions, and assets, which the C# writes once
- Damage: 1,200 random changes, and 14 that aim at the differences above. Where the C# moves the values after Unk2C, the test does the same before it compares

## Unverified

- No real map was tested. The first to try are maps with assets: whether they open, and whether saving one without a change gives the same bytes
- That the structs of assets are at 0xA0. The C# has its check of the offsets switched off because of "the issue here", but that check has the numbers of Nightreign, whose type data is 0x18 bytes shorter
