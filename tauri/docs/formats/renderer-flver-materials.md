# The materials of models (renderer-flver-materials)

`crates/sb-render/src/flver_materials` says how each material of a FLVER is drawn: with which shader, constants and blending, with which
textures, and what is in the record that the shader reads. `flver_model.rs` puts that and the geometry together into a model that is on
the graphics card. From C# this is `Structs/Material`, the part of `FlverResource.cs` about materials, and `MaterialRefresh.cs`.

## How it is used

1. `ModelLoader::new` gets the `SceneResources`, the viewport's settings and a function that finds the `MaterialDefinition` of an MTD or
   MATBIN by its short name. Its `load` is the loader of `Kind::Model` for the `Resources`:
   `Loaders::default().with(move |data, context| models.load(data, context))`.
2. A `ModelResource` has the materials, the meshes with their places in the vertex and index buffers, bounds, and the matrices of the nodes
   if a mesh needs them. With `AccessLevel::Full` it also keeps the file, for editors.
3. Whoever draws it (renderer-mesh-proxies) takes from `LoadedMaterial::material()` the shader, `constants`, `blending`, `depth_write` and
   `is_decal`, and from `LoadedMaterial::index()` the number for `InstanceData::material`.
4. When an MTD or MATBIN was edited, `reload_models_using` loads the models again that use it.

`FlverMaterial` needs no graphics card: `FlverMaterial::new` makes it of a `MaterialSource`, and `record` gives the bytes for the textures
that are there. `LoadedMaterial` has the record on the card and writes it again when a texture arrives, goes or is replaced, but only if
that changes a byte. It uses its textures, so they stay loaded while the model does. A texture can be put into a place at run time
(`set_texture`, `set_drawn_texture` for one that is drawn to, such as the face of the FaceGen Editor in `MaterialTexture::Face`). So can the
colours of a character (`set_customize`) and the time of an animation (`set_animation_time`).

The record is made of entries of 48 bytes, and `index()` counts in those. Its first part is the same for all materials. What follows
depends on the definition, and is found with the constants. The shaders that read it are renderer-shaders-flver-base and the packages
after it.

## Differences from the C#

- The C# reads the materials of a file in two ways, a full one and a fast one for maps. Here is one. Blends by an opacity and the intensity in
  the GX item `GX01` therefore work in both, which the C# only has in the full one.
- Which texture is an opacity is decided by what the material uses it for. The full way of the C# goes by the name `OpacityTexture1`, also when the
  material uses it for something else. Its fast way doesn't.
- The model without textures gets no room in its bounds for the movement of its vertices, as the simple shader doesn't move them.
- The record says from the start whether the material is lit. The C# sets that after the first upload.
- A texture that was put into a place at run time stays when the material's own arrives later.
- A cube or volume in a place for a flat texture isn't taken. Its number would be that of another texture.
- `has_only_placeholders` says that a material has only dummy textures. Hiding it is left to whoever draws the map.
- Damaged models are an error with a message, and the other files of the container are loaded.

Not here: `ModelInsightTool.UpdateEntry`, which belongs to the Model Editor; `Viewport_Enable_Rendering`, for whoever asks for the models; and
`RetainVerticesFor`, as a model with full access keeps its file for the face morphing.

## How it was compared

`parity-app/Generators/RendererFlverMaterials.cs` gives the C# the made-up MTDs and MATBINs of renderer-material-definitions, for all 13 games,
and models with random names, texture paths and scales. It writes down the shader, constants, blending and texture places, what the
vertices need, and the record without textures and with them. `tests/flver_materials.rs` makes the same. The fixtures have hashes, and the
whole form of a few. With `SMITHBOX_FULL_FORMS` set to a folder both work with the whole forms, which shows what differs. The generator is
compiled with `-p:Only=Renderer*Material*`.

`tests/flver_model.rs` loads whole models through the pools with a graphics card in software, and reads the records back: textures that are
there first, come later, are replaced and go; the changes at run time; textures of other models in Demon's Souls; damaged files; and
loading again after a material was changed.

Not compared: the fast way of the C# to read materials, and the record of the shader without textures, which reads only its first part.
`has_only_placeholders` has no counterpart in the results of the C#. Models of the games themselves were not tried.
