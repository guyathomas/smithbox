# Port: msb, Nightreign

The engine and the rules for every game are in `msb.md`. This covers the module `nr` of sb-msb, the C# class `MSB_NR`.

## Ported

- Every kind of model, event, region, route and part, with the kinds the C# declares but can't read
- The fields of team fights by the version of the events: 4 below 78, 5 from 78, 9 from 80
- Regions that can lack their type data: RollingObjectOverride, FastTravelOverride and MapPlaceNameOverride. As in the C#, they have it after saving
- The checks of the offsets in the type data of assets, and those of enemies, which also apply when asserts are ignored

## Not ported

None.

## C# bugs

- **Where:** Events.AutoDrawGroups, and the regions StaticWaypoints, MapGridLayerConnections, EnemySpawnPoints, SoundStates, MapVisibilityOverrides and OpenCharacterActivateLimits **Problem:** The C# has these lists, but refuses a map with such an entry, and leaves them out when it saves. The six region lists are null in a new map **Handled by:** Read, and written after all other kinds
- **Where:** Event.PatrolRoute and Event.BirdRoute, RegionNames **Problem:** Looked up without their owner: a name in other case isn't found, and the message doesn't say which event it is **Handled by:** Like all other names

- **Where:** The events MapOffset, PseudoMultiplayer, PatrolInfo, SignPuddle, RetryPoint and AutoDrawGroup **Problem:** The classes have no fields, so data they may have is lost **Handled by:** Its bytes are kept, but not shown

## Deliberate differences

- What "Handled by" says above

## Tests

- `cargo test -p sb-msb --test nr`. Fixtures are from `parity/Generators/MsbNrFixtures.cs`: an empty map, two of every kind, duplicate names, event versions 77, 78, 79, 80 and -2, and regions without type data, with what the C# makes of them
- Damage: 1,600 random changes, and 32 that aim at each check in the hooks. All have the result they have in C#, except that the kinds above can be read

## Unverified

- No real map was tested
- What the data of the events without fields is
