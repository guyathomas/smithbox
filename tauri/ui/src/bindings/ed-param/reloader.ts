// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { Choice, DocId } from '../contract'

export type ChosenValue = { field: string, 
/**
 * -1 leaves the slot empty.
 */
value: number, };

export type GiveDesigner = { 
/**
 * The params it needs that the project doesn't have.
 */
missing: string | null, slots: Array<GiveSlot>, };

export type GiveItems = { 
/**
 * The params whose rows are items.
 */
params: Array<string>, 
/**
 * Whether the view shows one of them.
 */
hasParam: boolean, row: GiveRow | null, 
/**
 * How many rows are selected, where all of them are given.
 */
selected: number, 
/**
 * How far this weapon can be upgraded, 0 for not at all.
 */
upgrades: number, hasGem: boolean, hasDurability: boolean, designer: GiveDesigner | null, };

/**
 * What can be given of the row that a view shows. Null for what the game can't be given at all.
 */
export type GivePanel = { 
/**
 * Why nothing can be sent to a game here.
 */
unavailable: string | null, items: GiveItems | null, spEffects: GiveSpEffects | null, version: number, docs: Array<DocId>, };

/**
 * The row whose fields are shown.
 */
export type GiveRow = { row: number, 
/**
 * Its ID and name.
 */
label: string, };

export type GiveSlot = { field: string, name: string, 
/**
 * The table with what the game can roll for it.
 */
pool: number, };

export type GiveSpEffects = { param: string, hasParam: boolean, row: GiveRow | null, };

/**
 * What is out of range is moved into it, and what the item doesn't have is ignored.
 */
export type ItemsToGive = { view: number, quantity: number, upgrade: number, 
/**
 * The ID of an Ash of War, or -1.
 */
gem: number, 
/**
 * -1 for all of it.
 */
durability: number, slots: Array<ChosenValue>, };

export type OfView = { view: number, };

export type ReloadParams = { view: number, 
/**
 * Every param that the program can find in the game, and not only the one that the view shows.
 */
all: boolean, };

/**
 * What was written into the game.
 */
export type ReloadedParams = { params: number, 
/**
 * The fields that had another value in the game.
 */
fields: number, 
/**
 * What wasn't written, and why.
 */
problems: Array<string>, };

export type ReloaderPanel = { 
/**
 * Whether the program knows where this game has its params.
 */
isSupported: boolean, 
/**
 * Why nothing can be sent to a game here.
 */
unavailable: string | null, 
/**
 * The param that the view shows.
 */
param: string | null, version: number, docs: Array<DocId>, };

export type ValuesOfSlot = { view: number, field: string, 
/**
 * All there are, and not only those that the game can roll for the slot.
 */
any: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/reloader/panel': 'query',
  'param/reloader/reload': 'task',
  'param/give/panel': 'query',
  'param/give/values': 'query',
  'param/give/gems': 'query',
  'param/give/items': 'task',
  'param/give/sp-effect': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/reloader/panel': { args: OfView; result: ReloaderPanel }
    'param/give/panel': { args: OfView; result: GivePanel }
    'param/give/values': { args: ValuesOfSlot; result: Array<Choice> }
    'param/give/gems': { args: null; result: Array<Choice> }
  }
  interface ProjectTasks {
    'param/reloader/reload': { args: ReloadParams; result: ReloadedParams }
    'param/give/items': { args: ItemsToGive; result: number }
    'param/give/sp-effect': { args: OfView; result: string }
  }
}
