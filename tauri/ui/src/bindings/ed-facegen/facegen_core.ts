// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * Gives characters a face.
 */
export type AssignFace = { 
/**
 * The ID of the face in the game.
 */
face: number, rows: Array<number>, };

/**
 * Makes a face that a character points at and that is missing.
 */
export type CreateFace = { 
/**
 * The face to copy.
 */
source: number, 
/**
 * The character, which the new face has the name of.
 */
character: number, };

export type FaceChoice = { value: number, label: string, };

/**
 * The values of a field that have a model.
 */
export type FaceChoices = { choices: Array<FaceChoice>, };

export type FaceFieldInfo = { kind: FaceFieldKind, 
/**
 * Of the field, or of the red, green and blue one of a color.
 */
names: Array<string>, 
/**
 * Whether [`FaceChoices`] has the models that it can choose.
 */
isPart: boolean, label: string, 
/**
 * The name in the character creator.
 */
caption: string | null, 
/**
 * What FaceGen calls it.
 */
control: string | null, description: string | null, 
/**
 * What the bytes 0 and 255 are in the game.
 */
range: [number, number] | null, 
/**
 * The byte in the middle, for a slider of the shape or the texture.
 */
neutral: number | null, };

/**
 * How a field is edited.
 */
export type FaceFieldKind = "Slider" | "Color" | "Other";

export type FaceFileInfo = { path: string, 
/**
 * Of the face, or of a file that can't be read.
 */
name: string, 
/**
 * Where the face is from. `None` for a file that can't be read.
 */
source: FaceSource | null, 
/**
 * Why it can't be read.
 */
error: string | null, };

export type FaceGroup = { title: string, fields: Array<FaceFieldInfo>, };

/**
 * What to take from a file.
 */
export type FaceImportOptions = { 
/**
 * Its sliders or coefficients, with those of the texture and the asymmetry.
 */
shape: boolean, 
/**
 * And amounts, such as gloss and makeup.
 */
colors: boolean, 
/**
 * Hair, beard, head and so on. Only from the same game.
 */
parts: boolean, 
/**
 * Everything else, such as flags and the scales of the body. Only from the same game and param.
 */
other: boolean, };

/**
 * What a face is made of and who has it. It changes with the `docs`.
 */
export type FaceInfo = { face: FaceRow, sex: FaceSex, parts: Array<FacePartInfo>, users: Array<FaceRow>, 
/**
 * The fields with another value than in the game's own row. Empty for a new face.
 */
modified: Array<string>, 
/**
 * Whether the game has the face.
 */
vanilla: boolean, version: number, docs: Array<DocId>, };

export type FaceIssue = { kind: FaceIssueKind, 
/**
 * The face, or the character whose face is missing.
 */
row: FaceRow, detail: string, 
/**
 * The ID of the missing face.
 */
face: number | null, };

export type FaceIssueKind = "MissingFace" | "UnknownPart" | "HiddenSlider";

/**
 * What is wrong with the faces. It changes with the `docs`.
 */
export type FaceIssues = { issues: Array<FaceIssue>, faces: number, 
/**
 * At how many of them no character points.
 */
unused: number, version: number, docs: Array<DocId>, };

/**
 * The groups of the fields of a param. They change with the param's `docs`, whose menu has the captions, and the texts with the
 * language and the settings.
 */
export type FaceLayout = { groups: Array<FaceGroup>, version: number, docs: Array<DocId>, };

/**
 * Where faces are kept.
 */
export type FaceLibrary = "Shared" | "Project";

export type FaceLibraryFiles = { folder: string, files: Array<FaceFileInfo>, };

export type FaceParam = { doc: DocId, name: string, };

/**
 * The params that the editor works with. Which these are changes with a `view-changed` of the editor `param`, when the params were
 * read again.
 */
export type FaceParamList = { 
/**
 * Those with faces. The one that characters point at comes first.
 */
faces: Array<FaceParam>, 
/**
 * Those whose rows can point at a face.
 */
characters: Array<FaceParam>, 
/**
 * The field that they do it with.
 */
field: string, version: number, };

export type FacePartInfo = { 
/**
 * Empty for a head that all faces share.
 */
field: string, value: number, 
/**
 * The model, with that of the body if the field chooses one too.
 */
label: string | null, 
/**
 * Whether the value has no model, so that another one is shown.
 */
isFallback: boolean, };

export type FaceRandomiseOptions = { 
/**
 * From 0 to 1.
 */
strength: number, 
/**
 * Sliders change from what they are, and not from the middle.
 */
aroundCurrent: boolean, 
/**
 * Whether hair, beard and so on can change.
 */
parts: boolean, colors: boolean, 
/**
 * The titles of the groups that stay as they are.
 */
lockedGroups: Array<string>, };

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

export type FaceSex = "Male" | "Female";

export type FaceSource = { 
/**
 * `ER`
 */
game: string, isSameGame: boolean, param: string, id: number, 
/**
 * ISO 8601.
 */
saved: string, };

/**
 * How many characters have each face, by the ID of the face. It changes with the `docs`.
 */
export type FaceUsage = { counts: Array<[number, number]>, version: number, docs: Array<DocId>, };

export type ImportFace = { path: string, 
/**
 * The face that gets the values, or that is copied.
 */
row: number, options: FaceImportOptions, 
/**
 * Whether to make a copy of the row and change that.
 */
asNew: boolean, };

export type ImportedFace = { 
/**
 * The face with the values.
 */
row: number, 
/**
 * What was done and what wasn't.
 */
notes: Array<string>, };

/**
 * Makes copies of a face, each changed at random from what it is.
 */
export type MakeVariations = { row: number, sex: FaceSex | null, options: FaceRandomiseOptions, seed: number, 
/**
 * From 1 to 100.
 */
count: number, };

export type OfFace = { row: number, 
/**
 * That of the first character with the face, if there is none.
 */
sex: FaceSex | null, };

export type OfFaceFile = { path: string, };

export type OfFaceParam = { doc: DocId, };

export type OfLibrary = { library: FaceLibrary, };

export type OfPartField = { field: string, sex: FaceSex, };

export type RandomiseFaces = { rows: Array<number>, sex: FaceSex | null, options: FaceRandomiseOptions, 
/**
 * The same seed gives the same values.
 */
seed: number, };

/**
 * Gives fields the values that they have in the game.
 */
export type RevertFace = { row: number, fields: Array<string>, 
/**
 * The title of the group that these are, if it is one.
 */
group: string | null, };

/**
 * Saves a face to a library, or to a path that the user chose.
 */
export type SaveFace = { row: number, name: string, to: SaveFaceTo, };

export type SaveFaceTo = { "kind": "Library", library: FaceLibrary, } | { "kind": "File", path: string, };

/**
 * Shows a face, or without one nothing.
 */
export type SelectFace = { row: number | null, };

/**
 * Gives all of these rows the same values. Those that a row has no field for, or that don't fit, are left out.
 */
export type SetFace = { rows: Array<number>, values: Array<[string, number]>, kind: SetFaceKind, };

/**
 * What the history calls the edit.
 */
export type SetFaceKind = { "kind": "Field" } | { "kind": "Color" } | { "kind": "Group", title: string, };

/**
 * The face that the editor shows. It changes with every `view-changed` of the editor, with one of the editor `param` (the params
 * were read again), and when its row is deleted, with its `docs`.
 */
export type ShownFaceRow = { face: FaceRow | null, version: number, docs: Array<DocId>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'facegen/params': 'query',
  'facegen/shown': 'query',
  'facegen/select': 'edit',
  'facegen/layout': 'query',
  'facegen/usage': 'query',
  'facegen/face': 'query',
  'facegen/choices': 'query',
  'facegen/check': 'query',
  'facegen/set': 'edit',
  'facegen/revert': 'edit',
  'facegen/assign': 'edit',
  'facegen/create': 'edit',
  'facegen/randomise': 'edit',
  'facegen/variations': 'edit',
  'facegen/library': 'task',
  'facegen/library/folder': 'task',
  'facegen/file': 'task',
  'facegen/save': 'task',
  'facegen/import': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'facegen/params': { args: null; result: FaceParamList }
    'facegen/shown': { args: null; result: ShownFaceRow }
    'facegen/select': { args: SelectFace; result: null }
    'facegen/layout': { args: OfFaceParam; result: FaceLayout }
    'facegen/usage': { args: null; result: FaceUsage }
    'facegen/face': { args: OfFace; result: FaceInfo }
    'facegen/choices': { args: OfPartField; result: FaceChoices }
    'facegen/check': { args: null; result: FaceIssues }
    'facegen/set': { args: SetFace; result: Changes | null }
    'facegen/revert': { args: RevertFace; result: Changes | null }
    'facegen/assign': { args: AssignFace; result: Changes | null }
    'facegen/create': { args: CreateFace; result: number }
    'facegen/randomise': { args: RandomiseFaces; result: Changes | null }
    'facegen/variations': { args: MakeVariations; result: Array<number> }
  }
  interface ProjectTasks {
    'facegen/library': { args: OfLibrary; result: FaceLibraryFiles }
    'facegen/library/folder': { args: OfLibrary; result: string }
    'facegen/file': { args: OfFaceFile; result: FaceFileInfo }
    'facegen/save': { args: SaveFace; result: string }
    'facegen/import': { args: ImportFace; result: ImportedFace }
  }
}
