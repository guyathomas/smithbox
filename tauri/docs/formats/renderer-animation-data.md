# Port: renderer-animation-data

The skeletons, clips, rigs and poses of animated models, and the cameras of rumbles: what `ModelAnimator` needs before anything is
drawn. Module `animation_data` of the crate `sb-resources`. No GPU, no commands. Reference data:
`parity-app/Generators/RendererAnimationData.cs`, tests in `tests/animation_data/`.

## Ported

| C# | Rust |
|---|---|
| `HavokSkeletonData`, `HavokClip` and its two classes, `HavokRootMotion` | `SkeletonData`, `Clip`, `RootMotion` |
| `HavokAnimationReader` | `AnimationReader` |
| `AnimationPackage.cs` | `AnimationPackage`, `GameBinder` and the functions for names and IDs |
| `ModelRig.cs`, all types | the same names; `Model` is the FLVER of a binder |
| `SibcamData.cs` | `Sibcam` |
| `GetRigidVertexNode`, `ComputeLocalTransform`, `GetBoneWorldMatrix` | `rigid_vertex_node`, `Node::compute_local_transform` of `sb-assets`, `RigNode::reference_world` |

## API

```rust
// The animations of a model. Reads the binders; each clip is decoded when it is first asked for, from any thread.
AnimationPackage::load(files, game, &options, &AnimatedModel { kind, name, container, animation_source })? -> Option<..>
package.{skeleton, retarget_skeleton, source_model, animations}(), .find_animation(id) -> Option<usize>
package.clip(index) -> Option<Arc<Clip>>, .file(index)?, .compendium(index)   // the last two to edit the clip's file

// Any binder. The anibnd inside that of an asset (C#'s ReadNestedAnibnd), and whether it has clips (ListsAnimations).
let binder = GameBinder::open(game, data, &options)?;
binder.nested_anibnd(model) -> Option<&BinderFileHeader>, .has_animations(game), .read_file(file)?

// Single Havok files. Err(ReadError::UnsupportedVersion | Failed), Ok(None) if the file has no such thing.
let reader = AnimationReader::new(game, options)?;
reader.skeleton(&hkx, compendium)?, .finest_skeleton(&hkx)?, .clip(&hkx, compendium, &skeleton)?, .scene(&hkx, compendium)?

// Clips. Sampling neither allocates nor locks.
clip.track_of(bone), .sample(track, frame) -> QsTransform, .sample_slot(&skeleton, slot, frame) -> f32, .root_motion
Clip::from_frames(Frames { .. }, duration, &TrackBinding { .. }, &skeleton) -> Option<Clip>
RootMotion::new(samples, duration, up), .sample(time, scale) -> Matrix4x4, .path(scale)

// Models
let rig = Arc::new(ModelRig::read(game, chrbnd, name, &options)?..);   // or from_flver0, from_flver2
let mut pose = ModelPose::new(rig, package.skeleton(), package.retarget_skeleton().map(|s| &**s));
pose.apply(Some(&clip), frame, &[PoseLayer { .. }]);
pose.node_world() -> &[Matrix4x4]
Sibcam::read(&data)? -> Option<Sibcam>, .sample(time) -> Matrix4x4
```

- **renderer-animation**: loading a package reads files and unpacks them, and the first `clip(index)` decodes, so both belong in a
  task. `apply` needs `&mut ModelPose`; rig, clips and package are shared. `SkinVertex` has the layout that the shader reads. Matrices
  are .NET's: rows are vectors, so convert them at the edge. `RigNode::inverse_reference_world` is all NaN if there is none.
- **havok-anim-clip**: the `HavokInterleavedClip` that `EditableClip` makes for playing is a clip from `from_frames`. Its public fields can
  be changed afterwards. When the frames change, it has to be made again.
- **core-composition**: skeletons and clips are matched by name and index, not by address. `PoseLayer` compares clips and masks by
  address, as in C#.
- **script-cutscene**: `scene` pairs each skeleton with its clip. A camera's floats are its float slots.
- **rumble preview**: `Sibcam` has only the movement, no field of view.

## Three outcomes

As in C#, what can't be read is one of three things. *Nothing there* (`None`) isn't logged. *An unsupported Havok version* is logged
low: the test characters of Demon's Souls have Havok 4 clips. *Damaged* is logged high, with the reason in `details`.
`AnimationPackage::load` fails if a binder or skeleton is damaged. A clip that can't be read is `None` and logged once.

## C# bugs

- **Bindings with more tracks than the clip has**: the C# fails, or plays the tracks of the next frame if the clip is interleaved. Here
  those bones keep the reference pose.
- **Loops of parents**: `GetBoneWorldMatrix` never returns, so a damaged model hangs the program. An error here. In a Havok skeleton the
  C# poses such a bone from what the last pose left behind. Here the first bone of a loop counts as a root.
- **Deep chains of bones**: `SortParentsFirst` calls itself for each parent, which can overflow the stack. A loop here, with the same
  order.
- **Retargeting with two bones of one name** in the model's own skeleton: the second one starts from what the first one changed. Kept.

## Deliberate differences

- Files with the same ID, and keys of a camera on the same frame, stay in their order. .NET's sort can swap them if there are 3 or
  more than 16 in all.
- Limits, each with an error: the clips of a scene may take 1 GB in all, which is estimated before any is decoded, and a rumble camera
  has at most as many keys as would fit into its file. World matrices of nodes more than 256 levels deep are rounded differently.
- What `sb-havok` and `sb-containers` refuse in damaged files, the C# reads now and then.

## Verified

- Bit for bit against the C# in the fixtures: clips of every kind for nine SDKs, with and without bindings; root motions; models of six
  FLVER versions with every kind of skin; 60 poses with layers of every kind, some with weights and frames that aren't finite; 20
  packages of six games with what they log; cameras.
- The same once with many more, random and damaged ones. See `renderer-animation-data-check.md`.
- Speed for 150 bones, best of 400 runs in release builds:

| | C# | Rust |
|---|---|---|
| Sampling all tracks, spline / interleaved | 38 / 13 µs | 11 / 0.9 µs |
| `ModelPose::apply`, spline / interleaved | 59 / 36 µs | 19 / 10 µs |
| the same with a crossfade | 118 / 65 µs | 32 / 19 µs |
| the same with a masked additive layer | 128 / 73 µs | 38 / 23 µs |
| Reading a clip of 120 frames (311 KB) | 25 ms | 1.5 ms |

- Decoded, that clip takes 0.8 MB, and a pose 35 KB. A package keeps the clips that were asked for, as in C#.

## Not verified

- Files of the games: there are none on the machine this was written on. Worth a look: an Elden Ring player with its hundreds of
  binders, a variant such as c2041, c3290 of Dark Souls Remastered, a Demon's Souls test character, an asset with several models and a
  cutscene.
- Windows. Sines come from the system there, so angles can differ in the last bit, in C# as well. The tests allow for it.
- Oodle: the test files are packed with Deflate.
