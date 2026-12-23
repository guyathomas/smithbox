# Timeline: `lib/timeline`

For the Time Act, Animation and Cutscene editors. The rest of the page is in [ui.md](ui.md).

The timeline is the time axis with rows of bars and marks that the Time Act, Animation and Cutscene editors
share: zoom, pan, playhead, selection, dragging, copying, scaling, ranges. It has no data of its own. It shows what comes from
Rust and says what the user wants; Rust resolves the selection and does the arithmetic. `timeline.html` shows it as each of the
three editors uses it, and `gallery/` is the place to copy from.

```svelte
<script lang="ts">
  // The commands are made up
  const project = useProject()
  const live = latest((drag: Drag, target: Target) => project.call('tae/drag-live', { target, drag }))
  // The same limit as in Rust, so that what is shown is what will be done
  const limit = (drag: Drag, { selected }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, selected, { start: 0, end: Infinity }) } : drag
</script>

<Timeline
  bind:this={timeline}
  {target} viewKey={animation} label={t('...')}
  rows={graph.rows} bars={graph.bars} extent={graph.extent}
  seekable={{ start: 0, end: graph.length }} playhead={player.frame} playing={player.playing}
  {limit}
  onpick={(pick, target) => project.call('tae/pick', { target, pick })}
  ondrag={live.call}
  oncommit={(drag, target) => (live.clear(), project.call('tae/drag', { target, drag }))}
  oncancel={() => (live.clear(), project.call('live/cancel'))}
  onseek={(frame, done) => player.seek(frame, done)}
  actions={{ play: player.toggle, step: player.step }}
  nudge={() => graph.primary}
  {menu} {tip}
/>
```

In Rust, `sb_contract::timeline` has the same types for the commands of each editor: `Picked`, `Drag`, `Span` and `Window` come from the
page, `Row`, `Bar` and `Mark` go to it. In TypeScript their names begin with `Timeline`, and the page's `Picked` and `Drag` are the same
types. What belongs to one editor, such as which animation is meant, is a field of its command beside them. A range is a `Span`,
and a pin that was dragged is its name and a frame.

Times are frames, as numbers that may have a fraction. `types.ts` says what each prop is for. What it doesn't say:

- **A drag is a request, not a result.** `Drag` has the kind, the item that was taken hold of and a distance in frames, and is meant
  for everything that is selected. The page never sends new times. `oncommit` comes once, at the release or when the last arrow
  key comes up, and not when the item is back where it began. It is one undo step. Rust makes none when nothing changes by it, such
  as a scale that rounds to the same frames or the end of a bar of one frame that is dragged to the left.
- **Rust must change nothing when it has the item `drag.id` and that isn't selected.** The press on it may have been refused, and only
  Rust knows that in time. The timeline breaks a drag off as soon as it sees that its item is gone or not selected any more.
- **Give back the promise of the command** from `onpick`, `oncommit` and `oncancel`. Until it settles and the items have come, what
  was asked for stays on the screen, so nothing jumps back and forth. Items that show nothing of it are waited for no longer than
  300 ms after the answer, but not given up during a drag. When it fails, they go back, and the error goes the usual way.
- **Two ways to show a drag.** Without `ondrag` the timeline moves the items itself. With it, it moves nothing: a command
  that uses `project.live` (§5.1) changes the data, and the items come moved from Rust. Wrap it in the kit's `latest`, and call `clear()`
  before the edit and before `live/cancel`, or a live call that waited comes after them. The items keep their ids during such a
  drag. Without `ondrag` an id may be made of row and frame, as for the keys of an animation. A second drag right after the first
  then names a place that is empty by now, which Rust has to accept.
- **`limit` is the place for the limits of the drag as a whole**, such as that nothing is moved below frame 0. It is asked during the
  drag and for the arrow keys. Measure by its second argument, which is how things were when the drag began, not by the items,
  which may have moved since. `clampGroup` keeps a group together. It never pushes: what is already outside may stay there. With
  `onwindow` that argument covers only what is loaded: take the first and last frame of the selection from Rust. What holds for
  each item by itself, such as how far each start may go, belongs in Rust. Rust checks all of it again.
- **`target`, `viewKey` and the items change together**, in one assignment. A new target or key breaks off what is going on and
  forgets what was asked for. Callbacks get the target from when the gesture began, so an edit never lands in the next animation.
- **A box has rows and a time span and no ids**, because with `onwindow` not everything is loaded. Rust has to choose with
  `Span::takes_bar` and `takes_mark`, or the selection changes at the release. `boxBy` is no part of it: it only decides which rows are sent.
- **`gesture` maps the modifiers**, since the editors differ: Alt means exact times in one and a copy in another. Shift adds to the
  selection unless it scales. Where only one item can be selected, as in the Cutscene Editor, say `single`; don't leave out modifiers in
  `onpick`. Everything else (4 px until a press is a drag, Escape, what a click on a selected item does) is the same in all
  editors, on purpose.
- **Keys.** The timeline takes only the keys that `actions` and `nudge` have something for, and only while it has the focus; during
  a drag with the mouse no shortcut acts. Delete, copy, undo and the like are the editor's shortcuts. The arrows move the selection
  when `nudge` gives an item, and step otherwise. A held arrow is one edit, which ends when it comes up, when another key or
  a mouse button goes down (which acts after it), or when something else gets the keyboard or is shown. Only Escape takes it back.
- **The view belongs to the timeline**: each `viewKey` has its own zoom and place for as long as the component is there. It follows
  the playhead only while `playing`. When the user goes elsewhere it stops following until the playhead is in sight again or
  plays anew. After going to something from elsewhere (a search hit, a seek while paused) call `reveal({ row, from, to })`. During a
  drag that waits for its end. `frameWidth` is the width before any zoom, so a setting for it acts at once.
- **What is outside of `extent` isn't shown** and can't be pressed. An editor that wants to show that there is something, as the Animation
  Editor does for events after the last frame, gives it a start just before the end.
- **Tens of thousands of keys**: use `onwindow`. It says which rows and frames to load, with half a screen more on each side, and
  how many frames are in a pixel, so that Rust can join keys that nobody could tell apart. A joined mark needs an id of its own,
  and `selected: 'some'` when only some of its keys are selected. What couldn't be loaded is asked for again when the view changes.
  With fewer, give it everything: only what is in sight is drawn.
- **Change the array, not an item in it.** Bars and marks are drawn on a canvas when `bars` or `marks` is a new array. In
  playback only the playhead moves and nothing is drawn, while the view stands still and those arrays stay the same.
- **Colours** are CSS, also `var(--ImGui_...)`, and follow the theme. The timeline's own are the `--timeline-*` in `timeline.css`. The
  playhead is red as in the Time Act Editor; the other two set `--timeline-playhead="var(--ImGui_Input_CheckMark)"` on `<Timeline>`.
- **A right click** on an item that isn't selected picks it first. On an empty place it leaves the selection alone; an editor that
  wants it cleared does so in `oncontext`. The menu's entries should act on the selection in Rust, not on ids from before.
- **A pane under the rows**, such as a curve, goes in the snippet `below`. It gets the axis, for `toX` and `toTime`, and where the
  track begins.

It has no transport bar and no texts, and doesn't play: who runs the clock hands in `playhead`. It has no curve view, no
clipboard and no event templates. It doesn't make the rows (`packLanes` finds the lanes for bars that overlap) and doesn't fold
them (`onfold` asks for it). Items can't be selected by keyboard alone, as in the C# program.

**Known and left**

- No Rust command uses it yet. The gallery has a made-up Rust (`gallery/rust.svelte.ts`) that keeps the rules above and answers after 30 ms.
- Keys that a drag would replace aren't marked beforehand, and the arrow keys show no `readout`.
- The view doesn't go to the playhead by itself after a seek while paused: call `reveal`.
- Drawing was only measured in software: 2,000 bars and 60,000 marks with 12,000 of them in sight take 18 to 39 ms for a step of panning, zooming or
  dragging. The playhead alone takes 1 to 3 ms.
- Never tried: WebView2, WebKit, a graphics card, a trackpad or touch, windows between screens of different scaling, real animations.

`tests/asked.random.svelte.test.ts` and `held.random.test.ts` run random orders of edits and answers against a simple model. Change
`asked.svelte.ts` or the keys only with them.
