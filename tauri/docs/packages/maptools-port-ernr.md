# Recent map conversion routes

[Map Port](maptools-port-core.md) converts Elden Ring and Nightreign layouts in either direction. The Duskbloods network test supplies an additional source for Elden Ring. These routes use target FLVER layouts and GX lists, adapt MATBIN samplers, transfer assets, remap collision materials and rebuild the target Havok containers. Sekiro uses a distinct material graph, vertex and texture conversion into Elden Ring.

Texture conversion handles compressed mip chains, high and low AET packages, PS4 data and Switch 2 arrays. Source model IDs and textures retain their manifest mappings across runs. Placement conversion uses target templates and scene references. Lighting options use the bounds of converted pieces for the environment region and optional fitted shell.

The linked fixtures exercise both layout directions, material texture selection, rigid and skinned meshes, Sekiro graph masks, tint and sampler conversion. The synthetic Nightreign to Elden Ring run reads back the MSB and model binder, checks an offset and retained user edits, restores cleared vanilla placements on a second run, and rejects a third run with the target loaded.
