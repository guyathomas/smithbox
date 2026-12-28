// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AskViewLight = { 
/**
 * Of the Map Editor. `null` for the light that the other editors borrow from a map.
 */
view: number | null, 
/**
 * With what the files say, which takes longer
 */
withValues: boolean, };

export type BakedVolume = { id: number, bakes: number, 
/**
 * The mean of its light
 */
light: number, };

/**
 * The light of a map for editors without maps
 */
export type BorrowedLight = { map: string | null, defaultMap: string | null, 
/**
 * Those with volumes
 */
maps: Array<string>, volumes: Array<BakedVolume>, 
/**
 * The one that is taken without a choice
 */
usual: number | null, 
/**
 * What is around the models now, and for which bake
 */
volume: number | null, bake: number | null, };

export type DrawBank = { 
/**
 * `LightBank`, `ToneMapBank`, `ShadowBank`, `ToneCorrectBank` or `FogBank`
 */
name: string, 
/**
 * `m02_LightBank`
 */
param: string, 
/**
 * The row that most map pieces have
 */
usual: number, 
/**
 * `null` if the project doesn't have the param
 */
rows: Array<DrawRow> | null, };

/**
 * The light of Demon's Souls
 */
export type DrawParamChoice = { 
/**
 * The one of the maps that lights the view. `null` if none has draw params.
 */
map: string | null, banks: Array<DrawBank>, selected: PartDrawRows | null, 
/**
 * How many parts have a light of their own, and how many such lights there are
 */
litParts: number, lights: number, };

export type DrawRow = { id: number, name: string, };

export type EffectValue = { name: string, value: string, 
/**
 * Where it is said. `null`: nowhere, so this is the default.
 */
source: string | null, };

/**
 * From one bake to the next
 */
export type Follows = { from: number, to: number, 
/**
 * How far it is, from 0 to 1
 */
amount: number, };

export type GparamChoice = { 
/**
 * Of the areas of the maps, the plain ones first
 */
files: Array<string>, 
/**
 * All others
 */
others: Array<string>, weathers: Array<Weather>, 
/**
 * What the collision that is selected asks for, as in the game when the player stands on it
 */
ofCollision: string | null, };

export type LightValue = { name: string, scene: string, 
/**
 * What characters are lit with
 */
models: string, 
/**
 * Where it is said. `null`: nowhere, so this is the default.
 */
source: string | null, };

/**
 * All texts are for the user, in their language
 */
export type LightValues = { map: string, 
/**
 * The GPARAM or the rows of the draw params that it is from
 */
file: string, lights: Array<LightValue>, 
/**
 * Empty for Demon's Souls, which says more in `notes`
 */
effects: Array<EffectValue>, notes: Array<string>, };

export type LightmapSource = "Files" | "Materials";

/**
 * The rows of the part that is selected, in the order of the banks
 */
export type PartDrawRows = { name: string, rows: [number, number, number, number, number], };

export type TimeOfDay = { hours: number, name: string, };

/**
 * What lights a viewport in Game mode, and what there is to choose
 */
export type ViewLight = { 
/**
 * Of the view, or the borrowed one
 */
maps: Array<string>, gparams: GparamChoice | null, drawParams: DrawParamChoice | null, volumes: VolumesInMaps | null, borrowed: BorrowedLight | null, 
/**
 * The hours that the game has light for
 */
times: Array<TimeOfDay>, 
/**
 * The volumes can follow the time of day
 */
canFollowTime: boolean, lightmaps: LightmapSource | null, 
/**
 * The ID of the light in GPARAMs that characters have
 */
modelSet: number, values: Array<LightValues>, };

export type VolumesInMap = { map: string, 
/**
 * How many are baked for the bake of the settings
 */
baked: number, boxes: number, 
/**
 * The boxes whose volume is there
 */
linked: number, };

export type VolumesInMaps = { 
/**
 * The times of day that are shown, when they follow that of the map
 */
follows: Follows | null, maps: Array<VolumesInMap>, 
/**
 * Boxes without a volume, and those of them that the game leaves out
 */
unlinked: number, skipped: number, };

export type Weather = { number: number, 
/**
 * `null` if the params have none for it
 */
name: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/rendering/light': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/rendering/light': { args: AskViewLight; result: ViewLight }
  }
}
