# havok-anim-tools-ui: the other tools of the Animation Editor

Layers, constraints, root motion, batches, the pose library, transitions and retargeting. They work on the keys of
[havok-anim-clip](havok-anim-clip.md) and beside the windows of [havok-anim-timeline-ui](havok-anim-timeline-ui.md). C#:
`Editors/Animation Editor/Tools` (`AnimationLayersTool`, `AnimationConstraintsTool`, `AnimationRootMotionTool`, `AnimationBatchTool`,
`AnimationPoseLibraryTool`, `AnimationTransitionTool`, `AnimationRetargetTool`).

## Where

- `ed-animation/src/tools/`: a file for each tool.
  - `layers.rs`: `animation/layers/edit` is one step, `animation/layers/live` shows a weight while it is dragged. End a drag with the first, or
    with `live/cancel`.
  - `batch.rs`: one step for all clips that are picked together.
  - `poses.rs`: `.smithbox/Animations/<set>/Poses.json`, as the C# program writes it. Changing the library isn't an undo step.
  - `transition.rs`: `compose` puts the end of one clip before another. A viewport can draw its poses.
- `ed-animation/src/retarget/`: `run.rs` has the map of the bones and the run, `commands.rs` the sources and the presets.
- `ui/src/editors/animation/tools`: a page for each tool. `forms.svelte.ts` keeps what is typed and picked while no window shows it,
  `Page.svelte` is the frame that all share, `BoneMap.svelte` the table of the Retarget tool.
- `ui/src/editors/animation/ui/player.svelte.ts`: `clock.begin(preview)` plays a transition. `played` then counts from the start of the other
  clip, and `frame` stays a frame of the selected one.

## Different on purpose

- The sources are one list with the open project, the games and the projects. C# has a menu with two groups.
- The search of the pose library has the option for whole names, as other lists.
- The Transition tool names the frames in which the two clips do go over into each other. C# names those before them, too, and counts below 0
  with a short clip.
- While a transition is played, the range of the timeline shows the other clip's part, and no range can be picked.

## Left for others

- Aiming and following are seen in the picture, and a pose or a transition, too: havok-anim-viewport.
- The menu "Retarget" of other editors' characters and FBX files as a source: havok-anim-fbx.

## To verify by hand

G80 in [the list](../PROGRESS/to-verify.md).
