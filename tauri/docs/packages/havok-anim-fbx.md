# havok-anim-fbx: clips to FBX files and back

The FBX tool of the Animation Editor. It joins the clips of [havok-anim-clip](havok-anim-clip.md) with the file format of visual-fbx
(`sb-fbx`). C#: `AnimationFbxTool`, `HavokInterchange`, `FlverInterchange`, `AnimationMeshSource`.

## Where

- `ed-animation/src/fbx/`:
  - `interchange.rs`: a skeleton and a clip as an FBX file has them, and a take as a clip: onto the same skeleton by the names of the bones, or
    onto another one with the retargeting of `sb-clip`.
  - `mesh.rs`: the model of a character, skinned to its skeleton.
  - `export.rs` and `import.rs`: the commands. The file that was opened last stays a part of the project, with the last take that was read,
    as reading one is slow.
- `ui/src/editors/animation/tools/Fbx.svelte`: the page. `BoneMap.svelte` and `Fit.svelte` are shared with the Retarget tool, and so are the
  presets (`animation/retarget/preset` with the joints of the file).

## What to know

- A clip remembers its file and settings (`EditableClip::imported_from`), which the work files keep. "Reimport" reads the file and the
  preset as they are then.
- `tests/fixtures/fbx` compares skeletons, clips, imports, retargets and models with C#, number for number. The test exports and reads a file
  for each of them, so it also covers the way through `sb-fbx`.

## Different on purpose

- An export of several clips to a folder can be stopped, and so can the import of all takes.
- The file dialogs begin where they were left the last time, also after a restart.
- The option for root motion can be changed while several clips are picked, even if the selected one has none.


## To verify by hand

G81 in [the list](../PROGRESS/to-verify.md).
