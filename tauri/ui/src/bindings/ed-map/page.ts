// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId, StepId } from '../contract'

export type ChosenMap = { name: string, alias: string, 
/**
 * Null when it isn't open.
 */
doc: DocId | null, isLoading: boolean, isPinned: boolean, };

/**
 * The maps that the menu of a row is about.
 */
export type ChosenMaps = { 
/**
 * In the order of the list.
 */
maps: Array<ChosenMap>, 
/**
 * Whether any view is loading a map.
 */
isLoading: boolean, 
/**
 * How many steps would leave the histories with the open ones.
 */
droppedSteps: number, 
/**
 * How many maps are pinned in all.
 */
pins: number, 
/**
 * Elden Ring: those that have others at the same place.
 */
related: Array<string>, 
/**
 * The tiles beside them that can be loaded, clockwise from the north. Null when none is a tile of the world.
 */
adjacent: Array<Array<string>> | null, };

export type CreatableType = { kind: EntityKind, 
/**
 * For `map/object/create`, and the name of its row.
 */
class: string, 
/**
 * Whether the map has objects of it.
 */
isThere: boolean, };

/**
 * What an object of a map is (`MsbEntityType`). The names are in links and settings.
 */
export type EntityKind = "MapRoot" | "Editor" | "Part" | "Region" | "Event" | "Models" | "Routes" | "Layers" | "Light" | "PartPose" | "DS2Generator" | "DS2GeneratorRegist" | "DS2Event" | "DS2EventLocation" | "DS2ObjectInstance" | "AutoInvadePoint" | "LightAtlas" | "LightProbeVolume" | "Navmesh" | "AssetConfiguration" | "MultiPlayerWall" | "MapLimitArea" | "MapLimitEdge" | "FogVolume";

/**
 * Opens or closes a row of the contents of a view.
 */
export type FoldMapContents = { row: number, open: boolean, view: number, text: string, exact: boolean, flat: boolean, };

/**
 * A file with lights of a map, for `map/object/duplicate` and `map/object/move`.
 */
export type LightFile = { node: number, name: string, };

export type LightFilesOf = { map: DocId, };

/**
 * How far the loads of a view are. Empty when nothing is loading.
 */
export type LoadProgress = { done: number, 
/**
 * With those that are done and those that wait.
 */
total: number, loading: Array<string>, queued: Array<string>, };

/**
 * The map that a view shows, for the menus and the line above its contents.
 */
export type MapContentsInfo = { map: DocId, name: string, alias: string, root: number, 
/**
 * The types that the user can add an object of.
 */
creatable: Array<CreatableType>, 
/**
 * Whether the game has light atlases, for their settings.
 */
hasLightAtlases: boolean, 
/**
 * The settings or the search ask how it differs from the game's, and `map/vanilla/read` wasn't called for it yet.
 */
needsVanilla: boolean, 
/**
 * Why parts of the search can't find anything.
 */
problems: Array<SearchProblem>, };

/**
 * The objects under a category, type or file, as far as the search found them.
 */
export type MapGroup = { objects: Array<number>, 
/**
 * Those that can be deleted.
 */
deletable: Array<number>, };

/**
 * The target of an explicit link, including a map root. Following the same link again creates a new request.
 */
export type MapJump = { request: number, object: number, };

/**
 * A filter for the list of maps.
 */
export type MapListFilter = { id: string, name: string, 
/**
 * Whether all patterns have to match. Otherwise one is enough.
 */
needsAll: boolean, patterns: Array<string>, };

/**
 * What is above and below the list of maps.
 */
export type MapListInfo = { 
/**
 * How many of the closed maps that aren't pinned are listed.
 */
shown: number, total: number, 
/**
 * Whether a search or a filter can leave some of them out.
 */
isNarrowed: boolean, 
/**
 * Those of the filter that are no regular expressions.
 */
badPatterns: Array<string>, special: SpecialMaps | null, 
/**
 * Of the maps that this view loads.
 */
progress: LoadProgress, 
/**
 * Another number once more is known of how the files compare with the game's.
 */
statusVersion: number, };

/**
 * The selected objects of a view, without maps and files: those that can be copied, moved and deleted.
 */
export type MapSelection = { objects: Array<number>, 
/**
 * Lights go into a file of the other map that the user has to choose.
 */
hasLights: boolean, 
/**
 * Whether some have an order that the user can change.
 */
hasOrder: boolean, jump?: MapJump, };

export type OfMapContents = { view: number, text: string, exact: boolean, flat: boolean, };

export type OfMapGroup = { row: number, view: number, text: string, exact: boolean, flat: boolean, };

export type OfMapListFilter = { id: string, };

export type OfMapRow = { 
/**
 * The row that was clicked.
 */
row: number | null, view: number, text: string, exact: boolean, 
/**
 * The ID of a filter that the user made.
 */
filter: string | null, 
/**
 * Nightreign: the variations of the world that aren't shown, by the tens digit of the last part of the ID.
 */
hiddenVariations: Array<number>, 
/**
 * Nightreign: only shows tiles of the world.
 */
onlyVariations: boolean, };

export type OfMapView = { view: number, };

/**
 * What the list of maps shows.
 */
export type OfMaps = { view: number, text: string, exact: boolean, 
/**
 * The ID of a filter that the user made.
 */
filter: string | null, 
/**
 * Nightreign: the variations of the world that aren't shown, by the tens digit of the last part of the ID.
 */
hiddenVariations: Array<number>, 
/**
 * Nightreign: only shows tiles of the world.
 */
onlyVariations: boolean, };

export type PinMaps = { maps: Array<string>, pinned: boolean, };

/**
 * Shows an object in the contents of a view.
 */
export type RevealMapObject = { 
/**
 * Null for the last one that is selected.
 */
object: number | null, request?: number, view: number, text: string, exact: boolean, flat: boolean, };

export type SaveMapListFilter = { 
/**
 * Null for a new one.
 */
id: string | null, name: string, needsAll: boolean, patterns: Array<string>, };

/**
 * Why a term can't match anything, for a warning beside the search.
 */
export type SearchProblem = { "Incomplete": string } | { "NoProperty": string } | { "NotANumber": { value: string, comparator: string, } };

/**
 * Shows or hides objects in the viewports. The files don't have this.
 */
export type SetMapObjectsVisible = { view: number, 
/**
 * Null for all of the map that the view shows.
 */
object: number | null, 
/**
 * All of the type of the object, in its map.
 */
sameType: boolean, visible: boolean, };

/**
 * Maps of one game that the user can leave out of the list.
 */
export type SpecialMaps = "ChaliceDungeons" | "AssetPrefabs" | "Variations";

/**
 * The maps that a step of a history changed, by name (`ViewportAction.TouchedScopes`).
 */
export type StepMaps = { step: StepId, maps: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/list/info': 'query',
  'map/list/chosen': 'query',
  'map/list/load': 'edit',
  'map/list/pin': 'edit',
  'map/list/clear-pins': 'edit',
  'map/list/filters': 'query',
  'map/list/save-filter': 'edit',
  'map/list/delete-filter': 'edit',
  'map/contents/info': 'query',
  'map/contents/group': 'query',
  'map/contents/fold': 'edit',
  'map/contents/reveal': 'edit',
  'map/contents/set-visible': 'edit',
  'map/to-save': 'query',
  'map/selection': 'query',
  'map/light-files': 'query',
  'map/history/maps': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/list/info': { args: OfMaps; result: MapListInfo }
    'map/list/chosen': { args: OfMapRow; result: ChosenMaps }
    'map/list/load': { args: OfMapRow; result: null }
    'map/list/pin': { args: PinMaps; result: null }
    'map/list/clear-pins': { args: null; result: null }
    'map/list/filters': { args: null; result: Array<MapListFilter> }
    'map/list/save-filter': { args: SaveMapListFilter; result: string }
    'map/list/delete-filter': { args: OfMapListFilter; result: null }
    'map/contents/info': { args: OfMapContents; result: MapContentsInfo | null }
    'map/contents/group': { args: OfMapGroup; result: MapGroup }
    'map/contents/fold': { args: FoldMapContents; result: null }
    'map/contents/reveal': { args: RevealMapObject; result: number | null }
    'map/contents/set-visible': { args: SetMapObjectsVisible; result: null }
    'map/to-save': { args: null; result: Array<string> }
    'map/selection': { args: OfMapView; result: MapSelection }
    'map/light-files': { args: LightFilesOf; result: Array<LightFile> }
    'map/history/maps': { args: OfMapView; result: Array<StepMaps> }
  }
}
