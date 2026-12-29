// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * What the list `facegen/characters` shows. Its cells are the ID, the name and the ID of the face, which is empty for none.
 */
export type CharactersShown = { param: DocId, 
/**
 * A part of the ID or the name.
 */
text: string, onlyWithFace: boolean, };

export type CopiedInfo = { title: string, param: string, };

/**
 * Copies the values of a group, with those that the search hides.
 */
export type CopyFaceGroup = { row: number, 
/**
 * The path that the group has in the property grid.
 */
path: string, };

/**
 * What the editor shows. It changes with every `view-changed` of the editor, with one of the editor `param` (the params were read
 * again), and with its `docs`.
 */
export type FacePanel = { 
/**
 * Null when the game has no param with faces.
 */
param: DocId | null, paramName: string, 
/**
 * Whether it is the one that characters point at.
 */
isReferenced: boolean, 
/**
 * Whether its fields are the coefficients of the model and not the sliders of the character creator.
 */
storesModes: boolean, total: number, face: ShownFaceInfo | null, 
/**
 * In the order of the param. The shown one when no others are.
 */
selected: Array<number>, search: string, exact: boolean, 
/**
 * The group of fields that was copied last.
 */
copied: CopiedInfo | null, version: number, docs: Array<DocId>, };

/**
 * Who has the shown face, and who points at one that isn't there. It changes with every `view-changed` of the editor and of the
 * editor `param`, and with its `docs`.
 */
export type FaceReferences = { 
/**
 * The param that characters point at, when the one that is shown is another.
 */
other: string | null, 
/**
 * Null when no face is shown.
 */
users: Array<FaceRow> | null, missing: Array<MissingFace>, 
/**
 * Currently previewed CharaInitParam ID. A manual loadout has no selected row.
 */
dressed: number | null, version: number, docs: Array<DocId>, };

/**
 * A row of any param.
 */
export type FaceRow = { doc: DocId, param: string, row: number, 
/**
 * In the game.
 */
id: number, 
/**
 * The ID and the name.
 */
label: string, };

export type FaceUsageFilter = "All" | "Used" | "Unused";

/**
 * What the list `facegen/faces` shows.
 */
export type FacesShown = { param: DocId, text: string, 
/**
 * Whether a term has to be the whole ID or name.
 */
exact: boolean, 
/**
 * It counts only for the param that characters point at.
 */
usage: FaceUsageFilter, };

/**
 * A character whose face isn't there.
 */
export type MissingFace = { row: FaceRow, 
/**
 * The ID that it points at.
 */
face: number, };

/**
 * Gives faces the group that was copied last. Only the fields that their param has, so a group of the other face param pastes what
 * the two share.
 */
export type PasteFaceGroup = { rows: Array<number>, };

/**
 * Pastes the rows that the Param Editor or this one copied into the listed param.
 */
export type PasteFaces = { place: PastePlace, 
/**
 * Whether the new rows are selected then.
 */
select: boolean, };

export type PastePlace = { "kind": "Offset", offset: string, } | { "kind": "AfterSelection" };

export type RowText = "Ids" | "Names" | "IdsAndNames";

/**
 * Narrows the fields that `facegen/face` gives for view 0.
 */
export type SearchFaceFields = { text: string, exact: boolean, };

/**
 * Lists the faces of a param.
 */
export type ShowFaceParam = { doc: DocId, };

export type ShownFaceInfo = { row: number, 
/**
 * In the game.
 */
id: number, name: string, 
/**
 * The ID and the name.
 */
label: string, 
/**
 * Whether the game doesn't have it.
 */
isNew: boolean, };

/**
 * The selected faces as text, one in each line.
 */
export type TextOfFaces = { text: RowText, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'facegen/panel': 'query',
  'facegen/param': 'edit',
  'facegen/search': 'edit',
  'facegen/references': 'query',
  'facegen/references/dress': 'edit',
  'facegen/rows/select-all': 'edit',
  'facegen/rows/new': 'edit',
  'facegen/rows/duplicate': 'edit',
  'facegen/rows/delete': 'edit',
  'facegen/rows/paste': 'edit',
  'facegen/rows/text': 'query',
  'facegen/characters/shown': 'query',
  'facegen/group/copy': 'edit',
  'facegen/group/paste': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'facegen/panel': { args: null; result: FacePanel }
    'facegen/param': { args: ShowFaceParam; result: null }
    'facegen/search': { args: SearchFaceFields; result: null }
    'facegen/references': { args: null; result: FaceReferences }
    'facegen/references/dress': { args: number | null; result: null }
    'facegen/rows/select-all': { args: FacesShown; result: null }
    'facegen/rows/new': { args: null; result: Changes | null }
    'facegen/rows/duplicate': { args: null; result: Changes | null }
    'facegen/rows/delete': { args: FacesShown; result: Changes | null }
    'facegen/rows/paste': { args: PasteFaces; result: Changes | null }
    'facegen/rows/text': { args: TextOfFaces; result: string }
    'facegen/characters/shown': { args: CharactersShown; result: Array<number> }
    'facegen/group/copy': { args: CopyFaceGroup; result: null }
    'facegen/group/paste': { args: PasteFaceGroup; result: Changes | null }
  }
}
