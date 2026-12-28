# renderer-viewport-ui

What is around the picture of a viewport: the bar with its menus, the text over the picture, what is being loaded, and the sections for the
camera, the grids and the loaded resources in an editor's tools. The page is `ui/src/lib/viewport/panels`, its commands are the module
`viewport_ui` of `sb-render`.

| Here | C# |
|---|---|
| `Viewport.svelte` | `VulkanViewport.OnGui` |
| `ViewportMenu.svelte` | `ViewportMenu`, `GizmoState.OnMenu` |
| `Overlay.svelte`, `scale.ts` | `ViewportOverlay`, without what belongs to an editor |
| `LoadPanel.svelte` | `ResourceLoadWindow` |
| `CameraPanel.svelte` | `ViewportCameraTool` |
| `GridPanel.svelte` | `ViewportGridTool` |
| `ResourceMonitor.svelte` | `ResourceListTool`, `ListenerTab`, `MeshProviderTab`, `MeshProviderInspector` |

## Use

An editor opens its viewport in Rust ([renderer-viewport-host.md](renderer-viewport-host.md)) and puts `<Viewport viewport={id}>` on its page. It gives
what is its own:

- `menus`: entries before all others (`first`), before Rendering (`filters`) and in Settings (`settings`). They are asked again whenever something they read
  changes.
- `quick`: its buttons in the bar.
- `lines`: its lines of text over the picture, each a `p`.
- `children`: what lies over the picture and has to fit it, such as labels. It gets the picture with its camera.

`CameraPanel`, `GridPanel` and `ResourceMonitor` take the same id and go into the editor's tools. Their headings that open and close are
the editor's.

In Rust an editor does three things for them:

- `ViewportOptions::lights` says whether Game mode has light volumes and map lighting, so that the menu offers them.
- `ViewportOwner::selection` gives the place of the selection, for "Move Grid to Selection". It is asked on the viewport's thread.
- `Stage::show_resources` names what the viewport loads with. Without it there is no load panel, and the monitor is empty.

## Commands

All take the id of an open viewport. What is a setting goes through `settings/set`, so these are for the rest: `viewport/camera` and
`viewport/set-camera` for what each camera has of its own, `viewport/grids` and `viewport/set-grid`, `viewport/loads`, `viewport/frame-times`,
`viewport/resources` and `viewport/unload-resource`, and `viewport/info` for what never changes.

The event `viewport-changed` says that the camera, the grids or the loads are different. That of the camera leaves out its place, which each
picture has. The limits of the camera's and the grids' numbers are checked in Rust. Those of the settings are only in the page, as in the C#.

A change of the camera is an order to the viewport's thread, so the answer of `viewport/camera` is a picture late. The fields show what was
typed or dragged until then.

## In the kit

- `RangeField` is the number field of the preferences, moved. It can change its value while it is dragged (`live`), and step by a hundredth
  of the number (`relative`), which stands for the logarithmic sliders of the C#.
- A menu can have fields between its entries (`{ fields: Snippet }`). Tab goes into them and, after the last, out of the menu.
- `$lib/settings` has the settings to show and change. The preferences use it too.

## Different from the C#

- Sliders are fields with a grip. A number can be typed without holding Ctrl, and one out of range becomes the nearest that is allowed.
- The current one of a few choices has a tick, also for the mode, space and origin of the handles.
- An editor without entries in Settings has no empty Settings menu.
- The numbers over the picture are read four times a second. In the C# they change with every frame.
- Narrow or short docks keep the centre clear by placing frame timings at the bottom. Use the question mark
  to read the camera controls in these docks. Escape closes the help. Expanding the dock restores the overlay.
- "Unload" of a resource that isn't loaded can't be pressed. The access level of one is empty.
- "Mesh Providers" are the models, collision and navmeshes that are in use. The C# has a list of its own for them, with the same names.
- A grid can't be moved while it is hidden, so that warning is left out: moving shows the grid, and hiding it
  ends the moving.

## Left to others

- See the [rendering tool](../packages/renderer-rendering-tool.md) for its settings.
- The compass itself: maptools-visibility-overlays. Its switch and its settings are here.
- The hints for the increments, the active map, the quick view and the labels of dummies and nodes: the map and model editors, with `lines`,
  `menus` and `children`. The switches are here.
- The Model Editor rebuilds its dummy and node markers on `settings-changed`. [Time Act](../packages/script-tae-playback.md) scales the markers in the current pose. Both editors use the full label scale range from 0.25 to 5.
- The keys for the views and the handles are read by the viewport itself, see renderer-viewport-host.

## Checked

The command tests use an open viewport with a software graphics card. Chromium tests use a mock backend. The Time Act viewport test opens the Display Nodes menu, changes both marker sizes, and measures the displayed label at both ends of the scale.
