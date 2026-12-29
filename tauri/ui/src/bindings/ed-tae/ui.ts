// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, TimelineBar, TimelineDrag, TimelineEdit, TimelineEmpty, TimelineId, TimelinePicked, TimelineRow, TimelineSpan, TimelineTone } from '../contract'

/**
 * What the import of an animation asks about.
 */
export type AskedImport = "Replace" | "OtherTypes";

export type AskedTimeActImport = { 
/**
 * The time act that the file would replace.
 */
replaces: string, };

export type ChangeTracks = { view: number, change: TrackChange, };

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

export type CreateEvent = { view: number, eventType: number, frame: number, };

export type DragEvents = { view: number, 
/**
 * The animation that the drag began in.
 */
animation: number, drag: TimelineDrag, };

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

export type FilterTimeActProperties = { view: number, text: string, exact: boolean, };

export type ForcedChange = { 
/**
 * `+0C`
 */
offset: string, field: string, 
/**
 * Two digits, or `--` after the end.
 */
old: string, new: string, };

/**
 * What putting the layout on an event changes. That is given up when the time act is saved.
 */
export type ForcedLayout = { name: string, 
/**
 * Why it can't be: the layout can't read the event.
 */
error: string | null, count: number, 
/**
 * So many are where the layout always writes the same.
 */
fixed: number, 
/**
 * So many are after the end of the layout.
 */
dropped: number, 
/**
 * The first of them.
 */
changes: Array<ForcedChange>, };

export type IdenticalTo = { event: number, sameTimes: boolean, };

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

export type ImportedEvents = { 
/**
 * What the animation that is imported is called.
 */
name: string, 
/**
 * The one that has the events. Null when it isn't in the source.
 */
origin: number | null, originName: string | null, 
/**
 * The time act that it is in.
 */
originTimeAct: string | null, };

export type ImportersOf = { animation: number, };

export type NoLayout = { eventType: number, reason: string | null, isEmpty: boolean, 
/**
 * Its type has a layout, which can be put on it anyway.
 */
forced: ForcedLayout | null, };

export type OfGraph = { view: number, };

export type OneAnimation = { view: number, animation: number, };

export type PanelsOfView = { view: number, };

export type PasteAnimation = { view: number, timeAct: number, };

export type PasteEvents = { view: number, 
/**
 * Where the first of them begins.
 */
frame: number, };

export type PickEvents = { view: number, pick: TimelinePicked, };

export type PropertiesOfView = { view: number, };

export type PropertyLink = { label: string, timeActName: string, animation: number, event: number | null, };

/**
 * Where a change would be seen too.
 */
export type PropertyLinks = { 
/**
 * How many there are.
 */
text: string, links: Array<PropertyLink>, };

/**
 * An animation, or all of a time act.
 */
export type RegisterInBehavior = { timeAct: number, animation: number | null, };

/**
 * The tab of the source list that a source is in.
 */
export type SourceKind = "Character" | "Asset" | "Behavior";

/**
 * A type of event that can be added.
 */
export type TimeActEventType = { eventType: number, name: string, };

/**
 * What the graph of a view shows. It changes with every `view-changed` of the view, and with its `docs`.
 */
export type TimeActGraph = { 
/**
 * The one that is selected, also when the events are another's.
 */
animation: number | null, rows: Array<TimelineRow>, 
/**
 * What each row belongs to.
 */
tracks: Array<TimeActTrack>, bars: Array<TimelineBar>, 
/**
 * The first and the last frame that are shown.
 */
extent: [number, number], 
/**
 * How many frames are played.
 */
length: number, 
/**
 * The events are another animation's and can't be changed here.
 */
import: ImportedEvents | null, 
/**
 * The only type that is shown.
 */
only: number | null, hiddenTypes: number, 
/**
 * Those selected, in the order they were selected.
 */
selected: Array<number>, 
/**
 * How many of them the game has in another form.
 */
revertible: number, 
/**
 * How many events were copied.
 */
copied: number, eventFilter: string, docs: Array<DocId>, version: number, };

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
copied: string | null, docs: Array<DocId>, version: number, focusRequest?: number, readRequest?: number, };

/**
 * What a view has selected, for the tabs of the properties. It changes with every `view-changed` of the view, and with its
 * `docs`.
 */
export type TimeActProperties = { timeAct: number | null, timeActName: string, animation: number | null, animationName: string, 
/**
 * The events that are edited: those selected when all are of one type, or else the first.
 */
events: Array<number>, 
/**
 * How many are selected.
 */
selected: number, 
/**
 * All that are selected are of one type.
 */
sameType: boolean, 
/**
 * The event has no layout that fits. Its parameters are bytes.
 */
noLayout: NoLayout | null, filter: string, exact: boolean, docs: Array<DocId>, version: number, };

export type TimeActTrack = { eventType: number, name: string, 
/**
 * How many events there are of the type.
 */
count: number, collapsed: boolean, };

/**
 * What the menu of a track does. All but the first holds for every animation.
 */
export type TrackChange = { "kind": "Select", eventType: number, } | { "kind": "Collapse", eventType: number, collapsed: boolean, } | { "kind": "Hide", eventType: number, } | { "kind": "Only", eventType: number | null, } | { "kind": "ShowAll" };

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
  'tae/graph': 'query',
  'tae/graph/event-types': 'query',
  'tae/graph/pick': 'edit',
  'tae/graph/select-all': 'edit',
  'tae/graph/tracks': 'edit',
  'tae/graph/drag': 'edit',
  'tae/graph/create': 'edit',
  'tae/graph/duplicate': 'edit',
  'tae/graph/copy': 'edit',
  'tae/graph/paste': 'edit',
  'tae/view/panels': 'query',
  'tae/time-act/check-name': 'query',
  'tae/animation/check-id': 'query',
  'tae/registration': 'query',
  'tae/properties': 'query',
  'tae/properties/imported-by': 'query',
  'tae/properties/identical-events': 'query',
  'tae/properties/filter': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'tae/animation/create': { args: CreateAnimation; result: Changes }
    'tae/animation/duplicate': { args: OneAnimation; result: Changes }
    'tae/animation/copy': { args: OneAnimation; result: null }
    'tae/animation/paste': { args: PasteAnimation; result: Changes | null }
    'tae/graph': { args: OfGraph; result: TimeActGraph }
    'tae/graph/event-types': { args: OfGraph; result: Array<TimeActEventType> }
    'tae/graph/pick': { args: PickEvents; result: null }
    'tae/graph/select-all': { args: OfGraph; result: null }
    'tae/graph/tracks': { args: ChangeTracks; result: null }
    'tae/graph/drag': { args: DragEvents; result: Changes | null }
    'tae/graph/create': { args: CreateEvent; result: Changes | null }
    'tae/graph/duplicate': { args: OfGraph; result: Changes | null }
    'tae/graph/copy': { args: OfGraph; result: null }
    'tae/graph/paste': { args: PasteEvents; result: Changes | null }
    'tae/view/panels': { args: PanelsOfView; result: TimeActPanels }
    'tae/time-act/check-name': { args: CheckTimeActName; result: string | null }
    'tae/animation/check-id': { args: CheckAnimationId; result: CheckedAnimationId }
    'tae/registration': { args: RegisterInBehavior; result: string | null }
    'tae/properties': { args: PropertiesOfView; result: TimeActProperties }
    'tae/properties/imported-by': { args: ImportersOf; result: PropertyLinks }
    'tae/properties/identical-events': { args: IdenticalTo; result: PropertyLinks }
    'tae/properties/filter': { args: FilterTimeActProperties; result: null }
  }
  interface ProjectTasks {
    'tae/time-act/duplicate': { args: DuplicateTimeAct; result: null }
    'tae/time-act/import': { args: ImportTimeAct; result: AskedTimeActImport | null }
    'tae/time-act/export': { args: ExportTimeAct; result: Exported }
    'tae/animation/import': { args: ImportAnimation; result: AskedImport | null }
    'tae/animation/export': { args: ExportAnimations; result: Exported }
  }
}
