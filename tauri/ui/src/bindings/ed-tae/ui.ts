// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * What the import of an animation asks about.
 */
export type AskedImport = "Replace" | "OtherTypes";

export type AskedTimeActImport = { 
/**
 * The time act that the file would replace.
 */
replaces: string, };

export type CheckAnimationId = { animation: number, text: string, };

export type CheckTimeActName = { timeAct: number, name: string, };

export type CheckedAnimationId = { 
/**
 * The ID that it has.
 */
current: string, 
/**
 * Why it can't be used.
 */
refusal: string | null, 
/**
 * The name of the animation with this ID.
 */
name: string | null, 
/**
 * It is the one that it has.
 */
isSame: boolean, };

export type CreateAnimation = { view: number, timeAct: number, 
/**
 * It gets the first free ID after that of this one, or after all without one.
 */
after: number | null, };

export type DuplicateTimeAct = { view: number, timeAct: number, };

/**
 * What to do when the source has a time act with the name of the file.
 */
export type ExistingTimeAct = "Replace" | "Keep";

export type ExportAnimations = { view: number, 
/**
 * Null: all of the view's time act that the filter leaves.
 */
animation: number | null, filter: string, exact: boolean, overwrite: boolean, };

export type ExportTimeAct = { timeAct: number, overwrite: boolean, };

/**
 * What came of an export.
 */
export type Exported = { "kind": "NoFolder" } | { "kind": "Exists", count: number, path: string, } | { "kind": "Done", count: number, };

export type ImportAnimation = { view: number, animation: number, 
/**
 * A `.hkx` file.
 */
path: string, 
/**
 * What the user said yes to.
 */
confirmed: Array<AskedImport>, };

export type ImportTimeAct = { view: number, 
/**
 * One of the source. The new one gets its folder, flags and compression.
 */
timeAct: number, 
/**
 * A `.tae` file. One that is named like a time act gets that name.
 */
path: string, 
/**
 * Null: it asks.
 */
existing: ExistingTimeAct | null, };

export type OneAnimation = { view: number, animation: number, };

export type PanelsOfView = { view: number, };

export type PasteAnimation = { view: number, timeAct: number, };

/**
 * An animation, or all of a time act.
 */
export type RegisterInBehavior = { timeAct: number, animation: number | null, };

/**
 * The tab of the source list that a source is in.
 */
export type SourceKind = "Character" | "Asset" | "Behavior";

/**
 * What a view shows, for the panels with the lists.
 */
export type TimeActPanels = { 
/**
 * How many of the files that may have time acts were looked into.
 */
scanned: number, toScan: number, 
/**
 * Behavior files have time acts in this game.
 */
hasBehaviors: boolean, 
/**
 * What other games call objects are assets in this one.
 */
hasAssets: boolean, 
/**
 * The setting `TimeActEditor_Save_Krak_As_Deflate` is for this game.
 */
canSaveDeflate: boolean, source: number | null, sourceName: string | null, kind: SourceKind | null, 
/**
 * Call `tae/view/read`: the source isn't read yet, or a link waits to be followed.
 */
isWaiting: boolean, timeAct: number | null, timeActName: string | null, 
/**
 * The time act could be read.
 */
isReadable: boolean, 
/**
 * The names that time acts of the source have: `aXXX`.
 */
nameMask: string, 
/**
 * Why the game doesn't use the time act.
 */
warning: string | null, animation: number | null, animationName: string | null, 
/**
 * Why the source can't be in the Behavior Editor.
 */
whyNotRegister: string | null, 
/**
 * The name of the animation that was copied.
 */
copied: string | null, docs: Array<DocId>, version: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'tae/animation/create': 'edit',
  'tae/animation/duplicate': 'edit',
  'tae/animation/copy': 'edit',
  'tae/animation/paste': 'edit',
  'tae/time-act/duplicate': 'task',
  'tae/time-act/import': 'task',
  'tae/time-act/export': 'task',
  'tae/animation/import': 'task',
  'tae/animation/export': 'task',
  'tae/view/panels': 'query',
  'tae/time-act/check-name': 'query',
  'tae/animation/check-id': 'query',
  'tae/registration': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'tae/animation/create': { args: CreateAnimation; result: Changes }
    'tae/animation/duplicate': { args: OneAnimation; result: Changes }
    'tae/animation/copy': { args: OneAnimation; result: null }
    'tae/animation/paste': { args: PasteAnimation; result: Changes | null }
    'tae/view/panels': { args: PanelsOfView; result: TimeActPanels }
    'tae/time-act/check-name': { args: CheckTimeActName; result: string | null }
    'tae/animation/check-id': { args: CheckAnimationId; result: CheckedAnimationId }
    'tae/registration': { args: RegisterInBehavior; result: string | null }
  }
  interface ProjectTasks {
    'tae/time-act/duplicate': { args: DuplicateTimeAct; result: null }
    'tae/time-act/import': { args: ImportTimeAct; result: AskedTimeActImport | null }
    'tae/time-act/export': { args: ExportTimeAct; result: Exported }
    'tae/animation/import': { args: ImportAnimation; result: AskedImport | null }
    'tae/animation/export': { args: ExportAnimations; result: Exported }
  }
}
