// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * What can be changed of an animation. Which of them it has is up to its mini header.
 */
export type AnimationField = "Id" | "FileName" | "MiniHeaderType" | "LoopByDefault" | "ImportsHkx" | "ImportHkxSource" | "AllowDelayLoad" | "ImportFrom" | "ImportUnknown";

/**
 * What a mass edit did.
 */
export type Applied = { action: AppliedAction, 
/**
 * How many events or animations were changed, deleted or added.
 */
count: number, 
/**
 * How many animations got new events.
 */
animations: number, 
/**
 * How many were left alone, because they were changed since.
 */
stale: number, };

export type AppliedAction = "Edited" | "DeletedEvents" | "DeletedAnimations" | "Created" | "Copied";

/**
 * How a value is compared with the one that is looked for.
 */
export type Comparison = "Contains" | "Equals" | "NotEquals" | "Less" | "LessOrEqual" | "Greater" | "GreaterOrEqual" | "Between";

/**
 * One field that an event or animation must have. Without a field, any field counts. With neither a field nor a value, it
 * asks nothing.
 */
export type Condition = { field: string, 
/**
 * The field was chosen from the list, and is that one alone. A typed one is looked for in the internal names and the
 * annotations, so it can fit fields of several event types.
 */
isPicked: boolean, comparison: Comparison, value: string, 
/**
 * The upper end of a range.
 */
value2: string, };

export type ConditionFields = { view: number, target: MassEditTarget, 
/**
 * The one that was chosen. Without it there are only the times.
 */
eventType: number | null, };

export type CreateEvents = { eventType: number, placement: Placement, 
/**
 * The times, or how far they are from those of the event that was found. Empty is 0.
 */
start: string, end: string, inFrames: boolean, 
/**
 * Leaves out the animations that have an event of the type, or one at the same times.
 */
skipExisting: boolean, 
/**
 * Change the parameters of the new events from their defaults.
 */
steps: Array<Step>, };

export type EventType = { eventType: number, 
/**
 * `[1] ChrActionFlag`
 */
label: string, };

/**
 * A value to choose from a list.
 */
export type FieldChoice = { label: string, 
/**
 * What to give for it.
 */
value: string, };

/**
 * What a field holds, which decides what can be done with it.
 */
export type FieldKind = "Time" | "Times" | "Number" | "NumberBool" | "Bool" | "Enum" | "Other" | "Text" | "Any";

export type FilterEvents = { view: number, text: string, };

/**
 * The matches are in the list `tae/found` of [`Finder::MassEdit`].
 */
export type FindArgs = { view: number, scope: FindScope, filter: MassEditFilter, };

/**
 * Where to look.
 */
export type FindScope = "SelectedEvents" | "CurrentAnimation" | "CurrentTimeAct" | "CurrentSource" | "AllSources";

/**
 * A tool of a view that finds things. Each has its own results.
 */
export type Finder = "Local" | "Global" | "MassEdit";

/**
 * A field to choose in the form of a mass edit.
 */
export type FormField = { 
/**
 * The internal name, which steps and conditions give.
 */
name: string, label: string, kind: FieldKind, 
/**
 * The type of a parameter, such as `s32`.
 */
valueType: string | null, 
/**
 * How many of the matches have it.
 */
count: number, 
/**
 * What a step can do with it. Empty for a condition.
 */
operators: Array<Operator>, 
/**
 * The values it can be set to or compared with, when they aren't typed.
 */
choices: Array<FieldChoice>, };

/**
 * What a search or a mass edit of a view has found.
 */
export type FoundState = { scope: FindScope, isRunning: boolean, 
/**
 * There is more than is kept.
 */
isTruncated: boolean, 
/**
 * The view has something else selected since.
 */
isStale: boolean, isAboutEvents: boolean, count: number, 
/**
 * In how many animations and sources the matches are.
 */
animations: number, sources: number, 
/**
 * How many events the animations have that were found. 0 when the matches are events.
 */
eventsInAnimations: number, plan: PlanState | null, 
/**
 * What was done to the matches. They have to be looked for again then.
 */
applied: Applied | null, };

/**
 * What to do with the matches.
 */
export type MassEdit = { "kind": "edit", steps: Array<Step>, } | { "kind": "create" } & CreateEvents | { "kind": "copy", 
/**
 * The ID of a copy is that of its animation plus this whole number.
 */
offset: string, 
/**
 * When an ID is taken, the copy gets the next free one. Without this it isn't made.
 */
takeNextFree: boolean, };

/**
 * What a mass edit looks for (`TimeActMassEditFilter`). What is empty isn't looked at, and the rest must all fit.
 */
export type MassEditFilter = { target: MassEditTarget, 
/**
 * The name, alias or a property of the animation.
 */
animation: string, 
/**
 * The type that was chosen, or else `event` is looked at. An animation must have an event that fits.
 */
eventType: number | null, 
/**
 * The name or type of the event.
 */
event: string, conditions: Array<Condition>, 
/**
 * The texts must be the whole name.
 */
exact: boolean, };

/**
 * What a mass edit changes.
 */
export type MassEditTarget = "Events" | "Animations";

export type NewEventFields = { view: number, eventType: number, };

export type OfAnimation = { view: number, animation: number, };

export type OfEvent = { view: number, event: number, };

/**
 * These events, or without them those that the view has selected.
 */
export type OfEvents = { view: number, events: Array<number> | null, };

export type OfFinder = { view: number, finder: Finder, };

/**
 * What a save of one view's source would write, or of all of them without a view.
 */
export type OfSave = { view: number | null, };

export type OfTimeAct = { view: number, timeAct: number, };

export type OfView = { view: number, };

/**
 * What a step does to its field.
 */
export type Operator = "Set" | "Add" | "Subtract" | "MultiplyBy" | "DivideBy" | "AtLeast" | "AtMost" | "ResetToDefault" | "Toggle" | "Shift" | "Scale" | "SetLength";

/**
 * Where new events go.
 */
export type Placement = "InEachAnimation" | "AlongsideEachEvent";

export type PlanArgs = { view: number, edit: MassEdit, };

/**
 * What a mass edit will do. Its lines are in the list `tae/mass-edit/plan`.
 */
export type PlanState = { 
/**
 * How many events or animations are changed or added.
 */
count: number, lines: number, animations: number, 
/**
 * How many have the new values already.
 */
unchanged: number, skipped: number, };

export type RenameArgs = { view: number, timeAct: number, 
/**
 * `a` and three digits.
 */
name: string, };

/**
 * The problems with it.
 */
export type SaveProblems = { count: number, 
/**
 * How many of them can be fixed here.
 */
fixable: number, 
/**
 * The first ones, and how many more there are.
 */
lines: Array<string>, };

/**
 * In all sources, or in what the view shows. The results are in the list `tae/found`, and grow while the task runs.
 */
export type SearchArgs = { view: number, scope: FindScope, query: SearchQuery, };

/**
 * What the search tool looks for. What is empty isn't looked at, and the rest must all fit.
 */
export type SearchQuery = { 
/**
 * The name, alias or a property of the animation.
 */
animation: string, 
/**
 * The name or type of the event.
 */
event: string, 
/**
 * The internal name or the annotation of a field. Without an event, those of the animation count too.
 */
field: string, 
/**
 * The value, in the field if there is one.
 */
value: string, comparison: Comparison, 
/**
 * The upper end of a range.
 */
value2: string, 
/**
 * The texts must be the whole name or value. Numbers are compared as numbers then.
 */
exact: boolean, };

export type SelectAnimation = { view: number, animation: number | null, };

export type SelectEvents = { view: number, 
/**
 * Of the animation that the view shows.
 */
events: Array<number>, mode: SelectMode, };

export type SelectMode = "Replace" | "Add" | "Toggle";

export type SelectSource = { view: number, source: number, };

export type SelectTimeAct = { view: number, timeAct: number | null, };

export type SetAnimation = { view: number, animation: number, field: AnimationField, text: string, };

export type SetTimeAct = { view: number, timeAct: number, field: TimeActField, text: string, };

export type ShowFound = { view: number, finder: Finder, 
/**
 * The id of the row in `tae/found` or `tae/mass-edit/plan`.
 */
found: number, };

/**
 * What was gone to.
 */
export type Shown = { 
/**
 * The source can be open in another view.
 */
view: number, 
/**
 * The start of the event, for the playback.
 */
time: number | null, };

/**
 * The matches that a mass edit leaves out for one reason.
 */
export type SkipGroup = { 
/**
 * Empty for the last group when there are too many reasons to give them all.
 */
reason: string, count: number, 
/**
 * The first of them.
 */
first: Array<SkippedMatch>, };

export type SkippedMatch = { 
/**
 * The id of the row in `tae/found`.
 */
found: number, label: string, };

/**
 * One step of an edit. Without a field it does nothing.
 */
export type Step = { 
/**
 * The internal name, or `Times` for the start and end together.
 */
field: string, operator: Operator, value: string, 
/**
 * A time is in frames rather than seconds.
 */
inFrames: boolean, };

/**
 * What can be changed of a time act itself.
 */
export type TimeActField = "Id" | "Flags" | "EventBank" | "SkeletonName" | "SibName";

/**
 * An open view.
 */
export type TimeActViewInfo = { view: number, 
/**
 * The one that links use.
 */
active: boolean, 
/**
 * The name of the source it shows.
 */
shown: string | null, };

/**
 * What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
 */
export type TimeActViewState = { view: number, source: number | null, sourceName: string | null, 
/**
 * The one time act of a behavior file. It can't be renamed or deleted, and no other can be added.
 */
isActionSource: boolean, 
/**
 * Call `tae/view/read`: the source isn't read yet, or a link waits to be followed.
 */
isWaiting: boolean, timeAct: number | null, animation: number | null, 
/**
 * In the order they were selected. The first is the one whose values are shown.
 */
events: Array<number>, eventFilter: string, version: number, docs: Array<DocId>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'tae/views': 'query',
  'tae/view/state': 'query',
  'tae/view/open': 'edit',
  'tae/view/restore': 'edit',
  'tae/view/close': 'edit',
  'tae/view/activate': 'edit',
  'tae/view/select-source': 'edit',
  'tae/view/read': 'task',
  'tae/view/select-time-act': 'edit',
  'tae/view/select-animation': 'edit',
  'tae/view/select-events': 'edit',
  'tae/view/filter-events': 'edit',
  'tae/time-act/set': 'edit',
  'tae/time-act/rename': 'edit',
  'tae/time-act/delete': 'edit',
  'tae/time-act/revert': 'edit',
  'tae/time-act/sort-animations': 'edit',
  'tae/time-act/restore-animations': 'edit',
  'tae/animation/set': 'edit',
  'tae/animation/delete': 'edit',
  'tae/animation/revert': 'edit',
  'tae/animation/group-events': 'edit',
  'tae/event/delete': 'edit',
  'tae/event/revert': 'edit',
  'tae/event/force-layout': 'edit',
  'tae/save-check': 'query',
  'tae/save-check/fix': 'edit',
  'tae/search': 'task',
  'tae/found/clear': 'edit',
  'tae/found/state': 'query',
  'tae/found/show': 'task',
  'tae/mass-edit/find': 'task',
  'tae/mass-edit/plan': 'task',
  'tae/mass-edit/apply': 'task',
  'tae/mass-edit/delete': 'task',
  'tae/mass-edit/skips': 'query',
  'tae/mass-edit/event-types': 'query',
  'tae/mass-edit/condition-fields': 'query',
  'tae/mass-edit/step-fields': 'query',
  'tae/mass-edit/new-event-fields': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'tae/views': { args: null; result: Array<TimeActViewInfo> }
    'tae/view/state': { args: OfView; result: TimeActViewState }
    'tae/view/open': { args: null; result: number }
    'tae/view/restore': { args: null; result: number }
    'tae/view/close': { args: OfView; result: null }
    'tae/view/activate': { args: OfView; result: null }
    'tae/view/select-source': { args: SelectSource; result: number }
    'tae/view/select-time-act': { args: SelectTimeAct; result: null }
    'tae/view/select-animation': { args: SelectAnimation; result: null }
    'tae/view/select-events': { args: SelectEvents; result: null }
    'tae/view/filter-events': { args: FilterEvents; result: null }
    'tae/time-act/set': { args: SetTimeAct; result: Changes | null }
    'tae/time-act/rename': { args: RenameArgs; result: Changes | null }
    'tae/time-act/delete': { args: OfTimeAct; result: Changes | null }
    'tae/time-act/revert': { args: OfTimeAct; result: Changes | null }
    'tae/time-act/sort-animations': { args: OfTimeAct; result: Changes | null }
    'tae/time-act/restore-animations': { args: OfTimeAct; result: Changes | null }
    'tae/animation/set': { args: SetAnimation; result: Changes | null }
    'tae/animation/delete': { args: OfAnimation; result: Changes | null }
    'tae/animation/revert': { args: OfAnimation; result: Changes | null }
    'tae/animation/group-events': { args: OfAnimation; result: Changes | null }
    'tae/event/delete': { args: OfEvents; result: Changes | null }
    'tae/event/revert': { args: OfEvents; result: Changes | null }
    'tae/event/force-layout': { args: OfEvent; result: Changes | null }
    'tae/save-check': { args: OfSave; result: SaveProblems }
    'tae/save-check/fix': { args: OfSave; result: Changes | null }
    'tae/found/clear': { args: OfFinder; result: null }
    'tae/found/state': { args: OfFinder; result: FoundState | null }
    'tae/mass-edit/skips': { args: OfView; result: Array<SkipGroup> }
    'tae/mass-edit/event-types': { args: OfView; result: Array<EventType> }
    'tae/mass-edit/condition-fields': { args: ConditionFields; result: Array<FormField> }
    'tae/mass-edit/step-fields': { args: OfView; result: Array<FormField> }
    'tae/mass-edit/new-event-fields': { args: NewEventFields; result: Array<FormField> }
  }
  interface ProjectTasks {
    'tae/view/read': { args: OfView; result: null }
    'tae/search': { args: SearchArgs; result: null }
    'tae/found/show': { args: ShowFound; result: Shown }
    'tae/mass-edit/find': { args: FindArgs; result: null }
    'tae/mass-edit/plan': { args: PlanArgs; result: null }
    'tae/mass-edit/apply': { args: OfView; result: Applied }
    'tae/mass-edit/delete': { args: OfView; result: Applied }
  }
}
