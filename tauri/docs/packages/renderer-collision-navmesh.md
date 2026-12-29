# Collision and navigation geometry for the viewport

`sb-render/src/collision` provides mesh resources for NVM, Havok navigation meshes and volumes, and collision documents. The editor can pass live Havok documents, including edits that have yet to be saved. The file loaders use the same builders. Mesh positions stay in local space, with a world transform supplied to the proxy and to ray tests. AC6 flying navigation volumes keep the cell planes needed to cut a slice, excluding shared faces from the outside shell.

The settings lookup separates the game and layer colour from per-instance hit filters. This lets two MSB parts share a collision mesh with different attributes. The map scene requests a refresh when layer, colour or transparency settings change.

## Checks

Run `cargo test --locked -p sb-render --test collision` to check the NVM gate flags, file-order normals, colour and transparency rules, and adjacent flying volume cells. The integration review checked the C# providers and resource readers. The renderer has also been exercised with the live map and model viewport fixtures.

Run `cargo test --locked -p sb-render --lib collision::parity_tests` for the C# reference cases from `parity-app/Generators/RendererCollision.cs`. The tests read the same Havok and NVM files as the generator and compare the viewport's packed vertex and index buffers byte for byte. They cover 17 collision files, 10 Havok navigation files, three NVM files and four cost graphs. Where a cost graph is present the C# bounds describe the graph alone. The hit-filter cases compare 312 colour lookups across 24 settings combinations and check the opacity decision for each combination.
