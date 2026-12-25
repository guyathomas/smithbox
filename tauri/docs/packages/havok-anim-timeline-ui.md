# havok-anim-timeline-ui: the timeline, the curves and the Bones tool of the Animation Editor

The pages over the keys of [havok-anim-clip](havok-anim-clip.md), on the [timeline widget](../architecture/timeline.md). C#:
`Editors/Animation Editor/GUI` (`AnimationTimelineView`, `AnimationCurveView`, `AnimationBonesView`, `AnimationSelectionSets`,
`AnimationGravityWarning`).

## Where

- `ed-animation/src/keying/`: the bones that are worked on, the keys that are selected, what was copied, and every change of keys.
  - Bones are told by their place in the skeleton; -2 is the root motion (`ROOT`). The first one is the main one, which the fields, the
    curves and the first row of the timeline are about.
  - `edits.rs`: `animation/keys/edit` is one step, `animation/keys/live` shows the same while something is dragged. End a drag with the
    first, or with `live/cancel`.
  - `timeline.rs`: the rows, marks and bars. `drag.rs`: what a drag of marks does to the keys.
  - `sets.rs`: `.smithbox/Animations/<set>/Selections.json`, as the C# program writes it. Changing a set isn't an undo step.
  - Changes of the selected bones and keys are sent as events of **view 1** (`VIEW`), so that the lists of clips don't ask again.
- `keying::{selected_bones, hidden_bones, bone_sets}` are for the viewport and the Layers tool, `clipboard::paste_offsets` for the Batch tool.
- `ui/src/editors/animation/ui`: `player.svelte.ts` is the clock, `keys.svelte.ts` what the windows and the shortcuts share,
  `Timeline.svelte` and `Curves.svelte` the windows.
- `ui/src/editors/animation/tools`: `Bones.svelte` with `Keyed.svelte` (fields and keys), `Limb.svelte` (planting and contacts),
  `BoneSets.svelte`, `Gravity.svelte`. `Slider.svelte` and `Vector.svelte` can be used by other tools.
- `sb_scripts::tae::event_color`: the colors of the events, shared with the Time Act Editor.

The clock (`shared.clock`) counts frames, runs while the Timeline is shown, and belongs to a project. A viewport should show
`clock.at` and also call `useClock` when it is shown without the Timeline: only one of them may run it.

## Different on purpose

- The keys of the Clip tool's selected bones, the timeline, the curves and the Bones tool come from Rust, so they agree in every window.
- Typed offsets stay in the fields until another bone or frame is shown or something changes the clip. C# keeps them after its own key.
- The trash of a key is an icon, and "Rename" of a set opens the name dialog of the other editors.
- The tree folds and searches in Rust, as other lists. A search has the option for whole names.
- A drag that would put two keys of a bone on one frame is refused with the message of the C# program.
- The speed of playback is kept until the program ends, not in the settings (as C#).

## Left for others

- The buttons "Move" and "Rotate", "Reach with IK" and "Keep turned as it is" act on the gizmo, and clips begin to play by themselves only
  with a picture: havok-anim-viewport.
- The preview of a transition in the timeline: havok-anim-tools-ui.

## To verify by hand

G79 in [the list](../PROGRESS/to-verify.md).
