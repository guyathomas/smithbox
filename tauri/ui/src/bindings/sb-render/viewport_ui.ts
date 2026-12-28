// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * What a resource keeps besides what is drawn. More serves whoever needs less.
 */
export type AccessLevel = "Drawing" | "Full";

export type CameraChange = { "kind": "mode", mode: ViewMode, } | { "kind": "view", view: PresetView, } | { "kind": "snapToAxis" } | { "kind": "oblique", preset: ObliquePreset, } | { "kind": "slice", on: boolean, } | { "kind": "value", value: CameraValue, to: number, } | { "kind": "reset" };

/**
 * What can be set of the camera of one viewport. The rest of the camera's settings are the same for all. A
 * `viewport-changed` event of `Camera` says that something here is different.
 */
export type CameraState = { mode: ViewMode, speedSlow: number, speedNormal: number, speedFast: number, 
/**
 * The speeds are multiplied by it, because of the size of what is shown
 */
speedFactor: number, panSensitivity: number, 
/**
 * The height of the view in metres
 */
orthographicSize: number, 
/**
 * In degrees
 */
obliqueAngle: number, obliqueScaling: number, 
/**
 * Whether the slice is switched on. It is only there in the orthographic and oblique modes.
 */
slice: boolean, sliceThickness: number, 
/**
 * From the camera to the middle of the slice
 */
sliceDistance: number, };

export type CameraValue = "speedSlow" | "speedNormal" | "speedFast" | "panSensitivity" | "orthographicSize" | "obliqueAngle" | "obliqueScaling" | "sliceThickness" | "sliceDistance";

/**
 * All loads with the same [`LoadOptions::job`](super::LoadOptions::job)
 */
export type Category = { name: string, state: CategoryState, 
/**
 * Also counts what couldn't be loaded, since there is nothing left to wait for
 */
loaded: number, total: number, 
/**
 * Not all containers were read yet, so the total is a guess
 */
isEstimate: boolean, };

export type CategoryState = "waiting" | "loading" | "done";

/**
 * What the last picture took, in milliseconds of the processor, and how much is on the graphics card
 */
export type FrameNumbers = { 
/**
 * To find out what is in view
 */
cull: number, 
/**
 * To make draws of it
 */
build: number, 
/**
 * All of it
 */
total: number, visible: number, 
/**
 * In whole megabytes, for all viewports together
 */
vertices: number, indices: number, };

export type GridChange = { "kind": "select" } | { "kind": "visible", on: boolean, } | { "kind": "toggleMoving" } | { "kind": "moveToSelection" } | { "kind": "alignToSelection" } | { "kind": "resetPosition" } | { "kind": "resetRotation" } | { "kind": "color", color: [number, number, number], } | { "kind": "squareSize", size: number, } | { "kind": "squares", count: number, } | { "kind": "followsCamera", on: boolean, };

/**
 * C#: `ViewportGridType`
 */
export type GridKind = "Primary" | "Secondary" | "Tertiary";

export type GridState = { grid: GridKind, visible: boolean, position: [number, number, number], 
/**
 * In degrees
 */
rotation: [number, number, number], 
/**
 * Red, green and blue from 0 to 1
 */
color: [number, number, number], squareSize: number, 
/**
 * On each side of the middle
 */
squares: number, 
/**
 * From side to side
 */
width: number, followsCamera: boolean, };

/**
 * The grids of a viewport's editor. What all grids share is in the settings. After a `viewport-changed` event of `Grids`
 * and after `settings-changed` it can be different.
 */
export type GridsState = { 
/**
 * The one that is edited, and that a drag with Ctrl snaps to
 */
current: GridKind, 
/**
 * The handles move the current one instead of the selection
 */
moving: boolean, grids: Array<GridState>, };

/**
 * The kinds of resources. Each is one Rust type, so that a [`Pool`](super::Pool) can hold them by kind and name.
 */
export type Kind = "Texture" | "Model" | "Collision" | "HavokNavmesh" | "Navmesh";

export type ListResources = { viewport: ViewportId, tab: MonitorTab, 
/**
 * As the box over other lists
 */
filter: string, exact: boolean, };

/**
 * In stops: 1 is twice the light
 */
export type MeasuredExposure = { 
/**
 * The mean of the light in the units of the game, as a power of 2
 */
mean: number, now: number, target: number, };

export type ModelPreviewEntry = { id: string, kind: ModelPreviewKind, mapId: string | null, };

export type ModelPreviewKind = "Character" | "Asset" | "MapPiece";

export type MonitorTab = "Resources" | "Meshes";

/**
 * The usual oblique projections. C#: `ViewportCamera.ObliquePreset`.
 */
export type ObliquePreset = "Cabinet" | "Cavalier" | "Plan";

/**
 * A view along an axis of the world. C#: `ViewportPresetView`.
 */
export type PresetView = "Top" | "Bottom" | "Front" | "Back" | "Right" | "Left";

/**
 * What is shown of the loads that are running. All of it is empty while there is nothing to show.
 */
export type Progress = { 
/**
 * What is loaded as a whole, such as a map: the first [`Session`]
 */
session: string | null, 
/**
 * How many others are loaded besides
 */
otherSessions: number, 
/**
 * In the order in which they were first heard of
 */
categories: Array<Category>, 
/**
 * The container that was last opened, or the resource that was last loaded
 */
currentFile: string | null, };

/**
 * Where the rain is stopped by what is above
 */
export type RainArea = { x: number, z: number, 
/**
 * How many things can stop it
 */
drawn: number, };

export type ResourceRow = { 
/**
 * Two pools can have the same resource
 */
pool: string, kind: Kind, name: string, 
/**
 * null while it isn't loaded
 */
access: AccessLevel | null, uses: number, };

export type SetCamera = { viewport: ViewportId, change: CameraChange, };

export type SetGrid = { viewport: ViewportId, grid: GridKind, change: GridChange, };

export type UnloadResource = { viewport: ViewportId, pool: string, kind: Kind, name: string, };

/**
 * How the camera projects. C#: `ViewMode`.
 */
export type ViewMode = "Perspective" | "Orthographic" | "Oblique";

export type ViewportId = number;

/**
 * What decides which menus and tools a viewport has. It stays the same while it is open.
 */
export type ViewportInfo = { 
/**
 * The id of its editor, such as `map`
 */
editor: string, hasGrids: boolean, 
/**
 * Game mode has irradiance volumes
 */
lightVolumes: boolean, 
/**
 * Game mode has the lighting of a map
 */
mapLighting: boolean, 
/**
 * Game mode shows the lights of the map alone, so what is above and shadows are off
 */
mapLightsOnly: boolean, };

/**
 * How the last picture was lit, for the tool that sets it (`ViewportRenderingTool`)
 */
export type ViewportLook = { 
/**
 * By the files of a map, not by the light of the settings
 */
isLitByMap: boolean, 
/**
 * What makes colours of the light
 */
toneMap: string, 
/**
 * The light that becomes white
 */
whitePoint: number, 
/**
 * Where each part of the shadows ends, in metres from the camera. Empty without shadows.
 */
shadowEnds: Array<number>, 
/**
 * The names of the fog and of the effects over the picture, in the order they are drawn in
 */
effects: Array<string>, 
/**
 * Of the auto exposure, `null` while it is off. What it measures comes a little after the picture.
 */
exposure: MeasuredExposure | null, rain: RainArea | null, 
/**
 * How many volumes light the scene
 */
volumes: number, 
/**
 * What brings the light of the volumes to that of the view, without the exposure of a map
 */
volumeExposure: number, 
/**
 * How many lights of maps are near the camera
 */
lights: number, };

export type ViewportPicture = { viewport: ViewportId, size: [number, number], hideHelpers: boolean, stable: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'viewport/capture': 'task',
  'viewport/model-thumbnail': 'task',
  'viewport/clear-thumbnails': 'edit',
  'viewport/release': 'edit',
  'viewport/info': 'query',
  'viewport/frame-times': 'query',
  'viewport/loads': 'query',
  'viewport/camera': 'query',
  'viewport/set-camera': 'edit',
  'viewport/grids': 'query',
  'viewport/set-grid': 'edit',
  'viewport/look': 'query',
  'viewport/resources': 'query',
  'viewport/unload-resource': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'viewport/clear-thumbnails': { args: null; result: null }
    'viewport/release': { args: ViewportId; result: null }
  }
  interface ProjectTasks {
    'viewport/capture': { args: ViewportPicture; result: ArrayBuffer }
    'viewport/model-thumbnail': { args: ModelPreviewEntry; result: ArrayBuffer }
  }
  interface AppCommands {
    'viewport/info': { args: ViewportId; result: ViewportInfo }
    'viewport/frame-times': { args: ViewportId; result: FrameNumbers }
    'viewport/loads': { args: ViewportId; result: Progress }
    'viewport/camera': { args: ViewportId; result: CameraState }
    'viewport/set-camera': { args: SetCamera; result: null }
    'viewport/grids': { args: ViewportId; result: GridsState }
    'viewport/set-grid': { args: SetGrid; result: null }
    'viewport/look': { args: ViewportId; result: ViewportLook }
    'viewport/resources': { args: ListResources; result: Array<ResourceRow> }
    'viewport/unload-resource': { args: UnloadResource; result: null }
  }
}
