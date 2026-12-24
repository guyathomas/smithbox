// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * Who starts the event of a view. There are no `docs`, as names come from many editors.
 */
export type EmevdCallers = { version: number, 
/**
 * `10002000 name`
 */
event: string, id: number, file: string, 
/**
 * Other files start it too, so `emevd/callers/find` has to look through them.
 */
shared: boolean, 
/**
 * For the list `emevd/callers`. Null for one that isn't shared.
 */
run: number | null, 
/**
 * Null when nobody has looked yet.
 */
found: number | null, };

export type EmevdEntityFilter = { field: string, map: string, 
/**
 * Null while the map isn't open.
 */
kinds: Array<string> | null, };

/**
 * What a field is filled with, as it was typed.
 */
export type EmevdFill = { mode: EmevdFillMode, value: string, from: string, to: string, step: string, list: string, };

export type EmevdFillMode = "Value" | "Range" | "List" | "Counter";

export type EmevdMassEdit = { from: number, 
/**
 * Null for one value.
 */
to: number | null, 
/**
 * Null for any argument, `None` for those without a known role.
 */
role: "None" | "Entity" | "EventFlag" | "Param" | "Text" | "MapId" | "MapPart" | null, 
/**
 * Only rows of this param. Empty for any.
 */
param: string, 
/**
 * The key of an instruction, or a part of its name. Empty for any.
 */
instruction: string, 
/**
 * Also the events that an Initialize Event starts.
 */
callTargets: boolean, 
/**
 * Adds the number to each value, instead of putting it there.
 */
add: boolean, number: number, scope: EmevdScope, };

/**
 * The preview of a view.
 */
export type EmevdMassEditState = { 
/**
 * For the list `emevd/mass-edit`. Each preview has another.
 */
run: number, 
/**
 * What it was made with, and what is applied.
 */
edit: EmevdMassEdit, 
/**
 * `100-199 plus 1000`
 */
subject: string, found: number, files: number, 
/**
 * Those whose argument can't hold the new value. They are never changed.
 */
misfits: number, 
/**
 * How many are going to be changed.
 */
included: number, };

export type EmevdMassEdited = { changed: number, files: number, 
/**
 * Those that were edited since the preview, and left alone.
 */
stale: number, };

export type EmevdProblemKind = "SkipPastEnd" | "GotoNoLabel" | "ParamNoInstruction" | "ParamNotOnArg" | "Undecoded" | "CallTooFewArgs" | "UnallocatedFlag" | "OwnFlagUnallocated" | "OwnFlagShared";

/**
 * The problems of the file that a view shows. There are no `docs`: a line can start an event of another file.
 */
export type EmevdProblems = { version: number, file: string, count: number, 
/**
 * How many there are of each kind.
 */
kinds: Array<[EmevdProblemKind, number]>, };

/**
 * Why copies don't work one after the other in one event.
 */
export type EmevdRepeatHazard = "Labels" | "Ends" | "Waits";

/**
 * Where to look.
 */
export type EmevdScope = "Event" | "File" | "AllFiles";

export type EmevdSearchQuery = { 
/**
 * Null finds every line of the instruction.
 */
value: number | null, 
/**
 * Its key, such as `2003[66]`, or a part of its name. Empty for any.
 */
instruction: string, 
/**
 * Also decimals that are equal to the value.
 */
matchFloats: boolean, scope: EmevdScope, };

/**
 * What a view found last.
 */
export type EmevdSearchState = { 
/**
 * For the list `emevd/search`. Each search has another.
 */
run: number, 
/**
 * `value 71 in 'Set Event Flag'`
 */
subject: string, found: number, };

export type EmevdTemplateField = { name: string, role: "None" | "Entity" | "EventFlag" | "Param" | "Text" | "MapId" | "MapPart", roleType: string | null, 
/**
 * How it starts.
 */
fill: EmevdFill, 
/**
 * How many arguments it is written to, and in which lines.
 */
uses: number, lines: Array<number>, };

export type EmevdTemplateIds = { file: number, 
/**
 * Of the first event.
 */
first: number, count: number, };

export type EmevdTemplateInfo = { id: number, name: string, category: string, description: string, 
/**
 * It is one of the project's own.
 */
own: boolean, 
/**
 * `m10_00_00_00 10002800`
 */
source: string, 
/**
 * The link to the source, when its file is here.
 */
link: string | null, lines: number, params: number, fields: Array<EmevdTemplateField>, };

/**
 * Whether a template can be saved with a name.
 */
export type EmevdTemplateName = "Free" | "Taken" | "Empty";

/**
 * Those of the project first.
 */
export type EmevdTemplates = { templates: Array<EmevdTemplateInfo>, };

export type FillEmevdTemplate = { view: number, template: number, 
/**
 * One for each field.
 */
fills: Array<EmevdFill>, 
/**
 * Null for any value. Otherwise values that aren't the ID of something in the map of the file are left out. It counts when the
 * map is open and an entity is filled with a range or a list.
 */
only: OnlyEmevdEntities | null, };

export type FilledEmevdField = { name: string, 
/**
 * `1000, 1001, 1002, 1003 … 1010`
 */
text: string, };

/**
 * What inserting a template would do. There are no `docs`: it changes with the view, the files and the map.
 */
export type FilledEmevdTemplate = { version: number, 
/**
 * Why it can't be inserted.
 */
problem: string | null, copies: number, lines: number, 
/**
 * How many copies were left out, as nothing in the map has their ID.
 */
skipped: number, 
/**
 * The fields that aren't the same in every copy, with their values.
 */
values: Array<FilledEmevdField>, 
/**
 * Why several copies don't work in one event.
 */
hazards: Array<EmevdRepeatHazard>, 
/**
 * What can be left out. Null when no entity has a range or a list, or the file is of no map.
 */
filter: EmevdEntityFilter | null, };

export type IncludeEmevdChanges = { view: number, run: number, 
/**
 * The ids of rows. Null for all.
 */
changes: Array<number> | null, included: boolean, };

export type InsertEmevdTemplate = { 
/**
 * Of the first event. The others get the next ones that are free.
 */
id: number, 
/**
 * An event for each copy, instead of one with all of them.
 */
perCopy: boolean, view: number, template: number, 
/**
 * One for each field.
 */
fills: Array<EmevdFill>, 
/**
 * Null for any value. Otherwise values that aren't the ID of something in the map of the file are left out. It counts when the
 * map is open and an entity is filled with a range or a list.
 */
only: OnlyEmevdEntities | null, };

export type LastEmevdTemplateId = { id: number, };

export type OfEmevdMassEdit = { view: number, run: number, };

export type OfEmevdTemplate = { template: number, };

export type OfEmevdView = { view: number, };

export type OnlyEmevdEntities = "All" | "Enemies" | { "Kind": string };

export type PreviewEmevdMassEdit = { view: number, edit: EmevdMassEdit, };

export type RunEmevdSearch = { view: number, query: EmevdSearchQuery, };

export type SaveEmevdTemplate = { view: number, name: string, 
/**
 * The selected lines, instead of the whole event.
 */
selected: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'emevd/search/run': 'task',
  'emevd/search/state': 'query',
  'emevd/search/clear': 'edit',
  'emevd/search/asked': 'query',
  'emevd/search/take': 'edit',
  'emevd/callers': 'query',
  'emevd/callers/find': 'task',
  'emevd/mass-edit/preview': 'task',
  'emevd/mass-edit/state': 'query',
  'emevd/mass-edit/include': 'edit',
  'emevd/mass-edit/clear': 'edit',
  'emevd/mass-edit/apply': 'edit',
  'emevd/problems': 'query',
  'emevd/templates/load': 'task',
  'emevd/templates': 'query',
  'emevd/templates/filled': 'query',
  'emevd/templates/insert-lines': 'edit',
  'emevd/templates/insert-events': 'edit',
  'emevd/templates/last-id': 'query',
  'emevd/templates/check-name': 'query',
  'emevd/templates/save': 'task',
  'emevd/templates/archive': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'emevd/search/state': { args: OfEmevdView; result: EmevdSearchState | null }
    'emevd/search/clear': { args: OfEmevdView; result: null }
    'emevd/search/asked': { args: null; result: string | null }
    'emevd/search/take': { args: null; result: string | null }
    'emevd/callers': { args: OfEmevdView; result: EmevdCallers | null }
    'emevd/mass-edit/state': { args: OfEmevdView; result: EmevdMassEditState | null }
    'emevd/mass-edit/include': { args: IncludeEmevdChanges; result: EmevdMassEditState }
    'emevd/mass-edit/clear': { args: OfEmevdView; result: null }
    'emevd/mass-edit/apply': { args: OfEmevdMassEdit; result: EmevdMassEdited }
    'emevd/problems': { args: OfEmevdView; result: EmevdProblems | null }
    'emevd/templates': { args: null; result: EmevdTemplates | null }
    'emevd/templates/filled': { args: FillEmevdTemplate; result: FilledEmevdTemplate }
    'emevd/templates/insert-lines': { args: FillEmevdTemplate; result: Changes | null }
    'emevd/templates/insert-events': { args: InsertEmevdTemplate; result: Changes | null }
    'emevd/templates/last-id': { args: EmevdTemplateIds; result: LastEmevdTemplateId }
    'emevd/templates/check-name': { args: string; result: EmevdTemplateName }
  }
  interface ProjectTasks {
    'emevd/search/run': { args: RunEmevdSearch; result: EmevdSearchState | null }
    'emevd/callers/find': { args: OfEmevdView; result: number }
    'emevd/mass-edit/preview': { args: PreviewEmevdMassEdit; result: EmevdMassEditState }
    'emevd/templates/load': { args: null; result: null }
    'emevd/templates/save': { args: SaveEmevdTemplate; result: number }
    'emevd/templates/archive': { args: OfEmevdTemplate; result: null }
  }
}
