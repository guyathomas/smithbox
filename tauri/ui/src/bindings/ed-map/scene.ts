// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * For these objects, or without them those that the view has selected
 */
export type FrameMapObjects = { viewport: ViewportId, objects?: Array<number> | null, };

/**
 * Moves the camera to all that is seen of the map that the view shows. An empty map is framed at its place.
 */
export type FrameWholeMap = { viewport: ViewportId, };

/**
 * Gives a viewport the camera of another one of its view, seen along an axis. For the three viewports that C# adds at once
 * (`AddAxisViews`).
 */
export type LookAsViewport = { viewport: ViewportId, other: ViewportId, view: PresetView, };

/**
 * Where new objects are put: in front of the camera, as far away as the settings say
 */
export type MapPlacementPoint = { position: [number, number, number], };

export type OfMapViewport = { viewport: ViewportId, };

export type OpenMapViewport = { 
/**
 * Of the Map Editor
 */
view: number, };

/**
 * A view along an axis of the world. C#: `ViewportPresetView`.
 */
export type PresetView = "Top" | "Bottom" | "Front" | "Back" | "Right" | "Left";

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/viewport/open': 'task',
  'map/viewport/close': 'task',
  'map/viewport/frame': 'query',
  'map/viewport/frame-map': 'query',
  'map/viewport/placement': 'query',
  'map/viewport/look-as': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/viewport/frame': { args: FrameMapObjects; result: null }
    'map/viewport/frame-map': { args: FrameWholeMap; result: null }
    'map/viewport/placement': { args: OfMapViewport; result: MapPlacementPoint }
    'map/viewport/look-as': { args: LookAsViewport; result: null }
  }
  interface ProjectTasks {
    'map/viewport/open': { args: OpenMapViewport; result: ViewportId }
    'map/viewport/close': { args: OfMapViewport; result: null }
  }
}
