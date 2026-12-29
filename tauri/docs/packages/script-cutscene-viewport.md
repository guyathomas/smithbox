# script-cutscene-viewport

In the [Cutscene Editor](../../../Guides/Cutscene%20Editor.md), choose
a file in **Cutscenes**, then select one of its cuts. For an open-world
scene, use **Map** to pick the tile. Enable the FX and Sound Editors in the
project for effect and audio playback.
The timeline and viewport share one clock per view. Turn on **Look Through
Camera** to follow the active camera. With it off, move the free camera
and choose **Key From View** on an editable camera clip. Select a key,
actor or placement to translate or rotate it. A drag previews movements
locally and creates one undo step when released.

## What to look for

- **Filters** controls models, map pieces, assets, characters, draw groups,
  paths, markers, effects, captions, fades, voices and sounds. The player
  collision below the camera at frame zero supplies display groups. A
  manual choice applies across cuts of that file for this session.
- **Cut Placement** and **Actors** can pick a position from the loaded
  collision. A miss keeps picking active. Click the button again, hide
  the tool or press **Escape** to cancel. Each press of **Escape** steps
  back one level through the active pick, camera key and event or placement.
- **Character Preview** changes the player outfit in the selected view,
  even before opening a file. The outfit stays in that view across cuts.
  Scene characters honor masks and equipment. Actors in the cut replace
  matching character parts of the map.
- The overview shows model loading errors, mapped node counts and problems
  in the cut. Missing optional geometry leaves the markers available.
- Enable **Log Each Cut** to inspect placements, first-frame camera axes,
  actor tracks, map groups, equipment, effect anchors and voice matches.
  Use **Log This Cut** for a one-time description of the selected cut.
- Subtitles and voices resolve the editor's current TalkParam and FMGs.
  Sounds use the Sound Editor's event index and decoder. A late bank has
  1.5 seconds to supply a short cue, while a voice remains eligible for
  the duration of its line. There are twelve overlapping sound players
  and a separate voice player. Turning off both options skips bank reads.

## Implementation

`crates/ed-cutscene/src/ui/viewport` owns the viewport lease, snapshots,
the render clock and all writes. `snapshot` captures immutable inputs under
the project lock. `prepare` reads resources outside that lock, then
`sync` checks the view, document and dependencies before changing the
display. The shared map helpers live in `ed_map::scene::{backdrop,display}`.
A pending gizmo edit holds its original document and selection. Switching
files during a write cannot retarget the edit to the new file.

`actors` and `poses` drive skeletons, placement transforms and dummies.
`vertices` animates the per-instance position and normal textures of MQB
resources 189 and 190. `effects` samples the actor or dummy at the effect
simulation time. `cameras`, `overlay` and `fades` sample shot transforms,
key paths, actors, event intervals and layered fades. During an MCP still
the shot overrides the private capture camera only. A changed document,
model setting, map, draw group, effect library or outfit invalidates an
unfinished capture. Releasing the still returns the viewport to the timeline.

The Svelte controls live in `ui/src/editors/cutscene/viewport`. The timeline
drives play, stop, loop, next cut and seeks. Between clock corrections the
presenter advances in fractional frames and the UI samples what it drew.
Hidden panels stop sending playing poses. The timeline can continue to
advance independently.

## Checks

Run from `tauri/` with a Vulkan adapter, including a software adapter on
Linux. The browser tests use the headless application and generated project
fixtures.

```sh
SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-cutscene --test viewport
cargo test --locked -p ed-cutscene --lib ui::viewport
cd ui
pnpm exec vitest run src/editors/cutscene
pnpm build:e2e
pnpm exec playwright test script-cutscene-ui.spec.ts script-cutscene-viewport.spec.ts
```

`parity-app/Generators/ScriptCutsceneViewport.cs` links the editor's camera,
pose, event, vertex animation and fade logic. It generates
`tests/fixtures/viewport/samples.json` for all 36 camera axis combinations,
a skeleton walk and 21 sampled frames. The Vulkan test loads a generated
MQB and character binder, chooses an outfit before opening the file, seeks,
captures a shot, edits a camera key and checks undo, stale requests and release.
Browser tests cover a missed pick, cancelling it, switching tools and hiding
the owner. The viewport workflow tests **Escape** from the properties panel.

A native audio device and installed game data are still needed to judge
the mix and compare a full cut against game playback. The generated tests
do not verify the game's acceptance of edited files. Track that check under
[W32](../PROGRESS/to-verify.md).
