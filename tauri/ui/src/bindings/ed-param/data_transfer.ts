// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type AdjustNames = { adjust: NameAdjustment, view: number, rows: Array<number> | null, };

/**
 * Fields are given by their paths (`param/csv/panel`), and `Name` is the name of the row.
 */
export type CsvFields = { "kind": "All" } | { "kind": "Chosen", name: boolean, fields: Array<string>, } | { "kind": "One", field: string, };

export type CsvFrom = { "kind": "Text", text: string, } | { "kind": "File", path: string, };

/**
 * Where the values of a CSV go.
 */
export type CsvInto = { "kind": "All" } | { "kind": "One", 
/**
 * The path of a field, or `Name`.
 */
field: string, 
/**
 * Leave out lines whose row the param doesn't have, instead of failing.
 */
ignoreMissingRows: boolean, 
/**
 * For names: only of rows without one.
 */
onlyEmptyNames: boolean, 
/**
 * For names: only of rows that are called as in the game.
 */
onlyVanillaNames: boolean, 
/**
 * Leave out lines that aren't understood, instead of failing.
 */
skipInvalidLines: boolean, };

/**
 * For the export and import of CSV. It changes with every `view-changed` of the view, with its `docs` and with the
 * settings.
 */
export type CsvPanel = { 
/**
 * Null when no param is shown, or a stay param is, which has no rows.
 */
param: DocId | null, paramName: string, rows: number, 
/**
 * How many rows differ from the game's.
 */
modified: number, selected: number, 
/**
 * Those that this version of the param has, in their order. The name of the row is not among them.
 */
fields: Array<FieldChoice>, version: number, docs: Array<DocId>, };

export type CsvRows = { "kind": "All" } | { "kind": "Modified" } | { "kind": "Selected", view: number, };

/**
 * What to export.
 */
export type CsvSource = { param: DocId, rows: CsvRows, fields: CsvFields, };

export type CsvText = { 
/**
 * Null when it is longer than the limit. Then only a file or the clipboard can take it.
 */
text: string | null, 
/**
 * Such a long one, for `param/csv/copy-kept` and `param/csv/save-kept`. The project has it until there is another.
 */
kept: number | null, bytes: number, rows: number, notes: Array<string>, };

export type CsvToText = { source: CsvSource, 
/**
 * The most bytes that the page can show.
 */
limit: number, };

export type ExportNames = { 
/**
 * The files go into a new folder `Row Name Export` in it.
 */
folder: string, format: NamesFormat, 
/**
 * Null for every param.
 */
param: DocId | null, };

export type FieldChoice = { 
/**
 * What the commands take.
 */
path: string, 
/**
 * The name as the settings want it to be shown.
 */
label: string, };

export type FileProblem = { 
/**
 * The name of the file, or its path when it isn't in the folder that the user picked.
 */
file: string, kind: FileProblemKind, message: string, };

export type FileProblemKind = "NoParam" | "Failed";

export type ImportCsv = { param: DocId, from: CsvFrom, into: CsvInto, };

export type ImportCsvFolder = { 
/**
 * Has a file `<Param>.csv` for each param to change.
 */
folder: string, into: CsvInto, };

export type ImportNames = { 
/**
 * Null for every param.
 */
param: DocId | null, from: NamesFrom, };

export type KeptCsv = { kept: number, };

/**
 * What to do with a name. An empty text does nothing.
 */
export type NameAdjustment = { "kind": "Clear" } | { "kind": "Prepend", text: string, } | { "kind": "Append", text: string, } | { "kind": "Remove", text: string, } | { "kind": "Insert", text: string, at: number, };

/**
 * What the row name tool takes a name from.
 */
export type NameSource = "Rows" | "Texts" | "RowTexts" | "Aliases";

export type NamesFormat = "Json" | "Text";

export type NamesFrom = { "kind": "App", language: string, } | { "kind": "Json", folder: string, } | { "kind": "Csv", file: string, } | { "kind": "Text", folder: string, };

export type NamesFromAlias = { 
/**
 * The path of a field that has aliases (`param/names/panel`).
 */
field: string, 
/**
 * Put behind the name that is there, with `prefix` between them, instead of in its place.
 */
append: boolean, prefix: string, view: number, rows: Array<number> | null, };

export type NamesFromReference = { field: string, 
/**
 * Null sends the selected names to the referenced rows.
 */
from: NameSource | null, append: string | null, view: number, rows: Array<number> | null, };

/**
 * For the names of rows. It changes like [`CsvPanel`].
 */
export type NamesPanel = { 
/**
 * Null when no param is shown, or a stay param is, which has no rows.
 */
param: DocId | null, paramName: string, selected: number, 
/**
 * The languages that the program has names in, for this game. Empty when it has none.
 */
languages: Array<RowNameLanguage>, 
/**
 * The fields whose values have names in a list of aliases.
 */
aliasFields: Array<FieldChoice>, 
/**
 * Fields that reference other rows, directly or through a group.
 */
rowFields: Array<FieldChoice>, 
/**
 * Fields with a link to an FMG entry.
 */
textFields: Array<FieldChoice>, 
/**
 * Whether the list can show texts of the rows themselves.
 */
rowTexts: boolean, version: number, docs: Array<DocId>, };

/**
 * The rows an edit is for: these, or without them those that the view has selected.
 */
export type OfRows = { view: number, rows: Array<number> | null, };

export type ReplaceInNames = { 
/**
 * Each is replaced everywhere in the name, one after the other. Empty ones are left out.
 */
texts: Array<string>, by: string, view: number, rows: Array<number> | null, };

export type RowNameLanguage = { 
/**
 * What the import takes.
 */
name: string, label: string, };

export type SaveAllCsv = { folder: string, 
/**
 * Only the params that differ from the game's. Whole ones, not only the rows that do.
 */
modified: boolean, };

export type SaveCsv = { source: CsvSource, folder: string, 
/**
 * The name of the file, with or without `.csv`. Null or blank for the name of the param.
 */
file: string | null, };

export type SaveKeptCsv = { kept: number, 
/**
 * The file in it is called like the param.
 */
folder: string, };

export type TransferOf = { view: number, };

/**
 * What an import or export did, in the user's language.
 */
export type TransferReport = { message: string, 
/**
 * What there is to know beside it, a sentence each, such as that lines were left out.
 */
notes: Array<string>, 
/**
 * The files that were left out.
 */
files: Array<FileProblem>, 
/**
 * How many cells or names changed. 0 for an export.
 */
changed: number, 
/**
 * How many rows are new.
 */
added: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/csv/panel': 'query',
  'param/names/panel': 'query',
  'param/csv/text': 'task',
  'param/csv/copy': 'task',
  'param/csv/copy-kept': 'task',
  'param/csv/save': 'task',
  'param/csv/save-kept': 'task',
  'param/csv/save-all': 'task',
  'param/csv/import': 'task',
  'param/csv/import-folder': 'task',
  'param/names/import': 'task',
  'param/names/export': 'task',
  'param/names/adjust': 'edit',
  'param/names/replace': 'edit',
  'param/names/from-alias': 'edit',
  'param/names/from-reference': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/csv/panel': { args: TransferOf; result: CsvPanel }
    'param/names/panel': { args: OfRows; result: NamesPanel }
    'param/names/adjust': { args: AdjustNames; result: Changes | null }
    'param/names/replace': { args: ReplaceInNames; result: Changes | null }
    'param/names/from-alias': { args: NamesFromAlias; result: TransferReport }
    'param/names/from-reference': { args: NamesFromReference; result: TransferReport }
  }
  interface ProjectTasks {
    'param/csv/text': { args: CsvToText; result: CsvText }
    'param/csv/copy': { args: CsvSource; result: TransferReport }
    'param/csv/copy-kept': { args: KeptCsv; result: TransferReport }
    'param/csv/save': { args: SaveCsv; result: TransferReport }
    'param/csv/save-kept': { args: SaveKeptCsv; result: TransferReport }
    'param/csv/save-all': { args: SaveAllCsv; result: TransferReport }
    'param/csv/import': { args: ImportCsv; result: TransferReport }
    'param/csv/import-folder': { args: ImportCsvFolder; result: TransferReport }
    'param/names/import': { args: ImportNames; result: TransferReport }
    'param/names/export': { args: ExportNames; result: TransferReport }
  }
}
