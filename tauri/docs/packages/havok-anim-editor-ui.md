# havok-anim-editor-ui: the lists and the Clip tool of the Animation Editor

The page over [havok-anim-session](havok-anim-session.md) and havok-anim-bank. C#: `Editors/Animation Editor/GUI`
(`AnimationCharacterListView`, `AnimationClipListView`, `AnimationClipView`, `AnimationExportCheck`) and the menus of
`AnimationEditorScreen`.

## Where

- `ed-animation/src/page/lists.rs`: the lists of models and clips. A click on a model only notes it (`wanted` in `animation/state`), as
  a link from another editor does; the page opens it after it has asked about unsaved work.
- `page/operations.rs`: `animation/clip/operate`, one step for each operation, and `animation/clip/details`, which is what the Clip tool
  shows and warns about.
- `page/retime.rs`: a change of the timing that the clip's time act doesn't know of. Later steps are put on top of it. It is gone once the
  clip isn't what it was after the step.
- `page/links.rs`, `page/export_check.rs`: the way to the Behavior and Time Act Editors, and what is checked before an export.
- `ui/src/editors/animation/ui`: the Models and Clips windows, "Bake Animations" in the File menu. `shared.svelte.ts` keeps what belongs
  to a project and not to a file: the playhead (`frame`), the range of the timeline, the bones that are worked on, and what is typed in
  the Clip tool.
- `ui/src/editors/animation/tools`: the tools, for now the Clip tool.

The batch of the Batch tool is `page::batch`. Undo doesn't change it, but clips that are gone are left out.

## Different on purpose

- The tool has no list of the first 200 clips to append: all are in it, and typing finds one.
- The arrow keys go through the models and open them, as in the other editors. While one is being read, the last one chosen is
  remembered and opened next.
- F2 in the Clips window renames.
- The name dialog says while typing what is wrong with a name, and applies by its button.
- When no selected bone has a track in the clip, smoothing says so instead of making a step that changes nothing.
- Going to a clip from another editor clears a search that hides it. C# searches for its name instead.

## Left for others

- The timeline and playback: havok-anim-timeline-ui. Until then "Hold Frame" holds frame 0.
- The other tools: havok-anim-tools-ui, havok-anim-fbx. Bones are selected there, so "Selected bones only" has none yet.
- The viewport with "Show Skeleton" and the Configuration tool: havok-anim-viewport.

## To verify by hand

G78 in [the list](../PROGRESS/to-verify.md).
