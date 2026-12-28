// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AnalyseTextMerge = { view: number, from: MergeFrom, 
/**
 * Doesn't count for a file, which says itself what it is for.
 */
languages: Array<TextContainerCategory>, conflicts: MergeConflicts, };

export type ApplyTextImport = { view: number, 
/**
 * Of the plan that the user saw. It is made again, so that nothing is done to entries that have changed since.
 */
id: number, };

export type CheckGameFiles = { view: number, source: GameFileSource, };

/**
 * `<editor>/merge/choose`
 */
export type ChooseMerge = { view: number, run: number, 
/**
 * Null for all conflicts.
 */
items: Array<number> | null, choice: MergeChoice, };

export type DumpTexts = { 
/**
 * The whole path of the folder to write to.
 */
folder: string, };

export type ExportModifier = number;

export type ExportTexts = { 
/**
 * Of the file, without a folder. Null for the name that `text/export/name` gives.
 */
name: string | null, 
/**
 * For an export without a question: the name gets what the settings have in front of it, and the time behind it.
 */
quick: boolean, 
/**
 * Whether a file with the name may be replaced.
 */
overwrite: boolean, view: number, 
/**
 * What of the selection: the container, the file or the entries.
 */
scope: ExportType, 
/**
 * Which of the entries.
 */
filter: ExportModifier, };

export type ExportType = number;

export type FmgImportType = number;

export type GameFileCheck = { 
/**
 * Game-facing name, or the file and its binder ID.
 */
name: string, 
/**
 * File in the game's virtual file system.
 */
path: string, modified: boolean, bytes: number | null, error: string | null, 
/**
 * Inclusive entry IDs of an FMG. An empty one has no range.
 */
range: [number, number] | null, };

export type GameFileChecks = { game: string, 
/**
 * Whether the C# source has a profile for this game.
 */
supported: boolean, files: Array<GameFileCheck>, };

export type GameFileSource = "Selected" | "Container" | "Modified" | "Vanilla";

export type ImportBehavior = number;

/**
 * `<editor>/merge/include`: ticks or unticks a file.
 */
export type IncludeMerge = { view: number, run: number, group: number, included: boolean, };

export type IncludeTexts = { view: number, run: number, 
/**
 * Null for all.
 */
entries: Array<number> | null, included: boolean, };

export type LoadTextImport = { view: number, from: TextImportFrom, 
/**
 * Into the container, the selected file, or that file and those that belong to it.
 */
scope: FmgImportType, 
/**
 * Whether entries that are there get the texts of the import, or only missing ones are added.
 */
mode: ImportBehavior, };

/**
 * What comes of an item. All but conflicts have a tick, which stands for `Theirs`.
 */
export type MergeChoice = "Unresolved" | "Mine" | "Theirs";

/**
 * What a conflict is at first. The settings `…_Merge_Conflict_Mode` have it as a number, in this order.
 */
export type MergeConflicts = "KeepMine" | "TakeTheirs" | "AskEach";

export type MergeCounts = { added: number, changed: number, conflicts: number, unresolved: number, removed: number, };

/**
 * Where the other side is read from.
 */
export type MergeFrom = { "kind": "Project", guid: string, } | { "kind": "Folder", path: string, } | { "kind": "File", path: string, };

export type MergeGroup = { id: number, label: string, included: boolean, counts: MergeCounts, };

/**
 * A line above the plan, with more about it when the mouse is there.
 */
export type MergeNotice = { text: string, details: string, };

/**
 * The answer of `<editor>/merge/state`.
 */
export type MergeState = { run: number, summary: string, notices: Array<MergeNotice>, groups: Array<MergeGroup>, 
/**
 * Conflicts in ticked files that nothing was chosen for. It can't be applied before that.
 */
unresolved: number, };

/**
 * What a merge did.
 */
export type MergedTexts = { 
/**
 * Entries that are new, for which `text/merge/gaps` looks at the other languages.
 */
added: number, 
/**
 * What to say about it.
 */
messages: Array<string>, };

/**
 * For `<editor>/merge/apply`: the analysis that is applied.
 */
export type OfMerge = { view: number, run: number, };

export type OfTextExport = { path: string, };

export type OfTextReplacement = { view: number, run: number, };

export type OfTextView = { view: number, };

export type PreviewTextReplacement = { view: number, replacement: TextReplacement, };

export type RenameTextExport = { path: string, name: string, };

export type RunTextSearch = { view: number, query: TextSearchQuery, };

export type StoredTexts = { 
/**
 * The whole path of the file.
 */
path: string, name: string, 
/**
 * `item_dlc02`. Older exports don't say it.
 */
container: string | null, 
/**
 * `English`
 */
language: string | null, files: number, entries: number, 
/**
 * When it was written: `2026-12-24 18:00`
 */
date: string, folder: string, 
/**
 * Whether that is the folder of the project.
 */
inProject: boolean, };

export type SyncTexts = { view: number, source: TextContainerCategory, targets: Array<TextContainerCategory>, };

export type SyncTextsFrom = { view: number, 
/**
 * The container to bring texts into.
 */
target: number, 
/**
 * That to take them from.
 */
source: number, 
/**
 * Only for this file, and those that belong to it when entries are edited together.
 */
fmg: DocId | null, };

export type SyncedTexts = { added: number, changed: number, 
/**
 * What was done to each container, and what couldn't be.
 */
messages: Array<string>, };

export type TextContainerCategory = number;

/**
 * Of a language that the project has files for.
 */
export type TextCoverage = { 
/**
 * `French`
 */
language: string, 
/**
 * In the user's language.
 */
title: string, missing: number, identical: number, 
/**
 * Those with something missing or identical.
 */
files: Array<TextCoverageFile>, };

export type TextCoverageFile = { 
/**
 * `Item`, as the list has it.
 */
containerLabel: string, 
/**
 * `Weapons`
 */
fileLabel: string, 
/**
 * For `text/select/<language>/<container>/<file>/<ID>`. A missing entry is only there in the language of the source.
 */
container: string, name: string, 
/**
 * The IDs of entries without a text.
 */
missing: Array<number>, 
/**
 * Those with the text of the source.
 */
identical: Array<number>, };

export type TextCoverageOf = { source: TextContainerCategory, };

export type TextExportName = { 
/**
 * `item_dlc02-english-10-1000-modified`. Empty when there is a problem.
 */
name: string, 
/**
 * Why the selection can't be exported like this.
 */
problem: string | null, };

export type TextExportResult = { 
/**
 * The file.
 */
path: string, 
/**
 * Nothing was written, as the file is there already.
 */
exists: boolean, 
/**
 * What is in the file.
 */
text: string, 
/**
 * What to tell the user.
 */
message: string, };

export type TextImportFile = { 
/**
 * `WeaponName.fmg [11]`
 */
label: string, added: number, changed: number, kept: number, identical: number, 
/**
 * The first ones of those that aren't identical.
 */
rows: Array<TextImportRow>, };

export type TextImportFrom = { "kind": "Clipboard" } | { "kind": "File", path: string, };

export type TextImportKind = "Added" | "Changed" | "Kept";

/**
 * What an import would do.
 */
export type TextImportPlan = { 
/**
 * For `text/import/apply`.
 */
id: number, name: string, 
/**
 * The container that it goes to.
 */
target: string, scope: FmgImportType, mode: ImportBehavior, 
/**
 * The container that the texts are from, when that is another one. They can be imported all the same.
 */
otherSource: string | null, added: number, changed: number, 
/**
 * Entries with another text that are left as they are.
 */
kept: number, identical: number, files: Array<TextImportFile>, 
/**
 * Files of the import that have no place in the container or the selection.
 */
unmatched: Array<string>, };

export type TextImportRow = { kind: TextImportKind, id: number, old: string | null, new: string | null, };

/**
 * How much of what a merge added the other languages don't have.
 */
export type TextMergeGaps = { entries: number, gaps: number, };

/**
 * A language that the project has texts for.
 */
export type TextMergeLanguage = { category: TextContainerCategory, 
/**
 * How the setting `TextEditor_Merge_Languages` has it, separated by commas.
 */
key: string, name: string, 
/**
 * Whether it is merged, by the setting. Without one it is the primary language.
 */
chosen: boolean, primary: boolean, };

export type TextReplacement = { 
/**
 * A regular expression of .NET.
 */
pattern: string, 
/**
 * `$1`, `${name}`, `$&` and so on stand for what was found.
 */
with: string, within: TextSearchIn, 
/**
 * With `Id` the pattern is the ID of the entries to change, and is also looked for in their texts.
 */
by: TextSearchMatch, ignoreCase: boolean, 
/**
 * `^` and `$` are the ends of a line.
 */
multiLine: boolean, 
/**
 * `.` is also a line break.
 */
singleLine: boolean, 
/**
 * Spaces in the pattern don't count, and `#` begins a comment.
 */
ignoreSpace: boolean, };

/**
 * The preview of a view.
 */
export type TextReplacementState = { 
/**
 * For the list `text/replace`. Each preview has another.
 */
run: number, 
/**
 * What it was made with, and what is applied.
 */
replacement: TextReplacement, found: number, 
/**
 * How many of them are going to be changed.
 */
included: number, };

/**
 * `SearchFilterType`
 */
export type TextSearchIn = "PrimaryLanguage" | "AllLanguages";

/**
 * `SearchMatchType`
 */
export type TextSearchMatch = "All" | "Id" | "Text";

export type TextSearchQuery = { 
/**
 * A text, not a pattern.
 */
term: string, within: TextSearchIn, by: TextSearchMatch, ignoreCase: boolean, };

/**
 * The last search of a view.
 */
export type TextSearchState = { 
/**
 * For the list `text/search`. Each search has another.
 */
run: number, query: TextSearchQuery, found: number, };

/**
 * The same container in another language.
 */
export type TextSyncSource = { container: number, 
/**
 * The name of the language.
 */
language: string, 
/**
 * That of the container.
 */
name: string, };

/**
 * Where a container can take texts from.
 */
export type TextSyncSources = { container: number, sources: Array<TextSyncSource>, };

export type TextsToExport = { view: number, 
/**
 * What of the selection: the container, the file or the entries.
 */
scope: ExportType, 
/**
 * Which of the entries.
 */
filter: ExportModifier, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'text/search/run': 'task',
  'text/search/state': 'query',
  'text/search/clear': 'edit',
  'text/search/copy': 'task',
  'text/replace/preview': 'task',
  'text/replace/state': 'query',
  'text/replace/include': 'edit',
  'text/replace/clear': 'edit',
  'text/replace/apply': 'edit',
  'text/export/name': 'query',
  'text/export/folder': 'query',
  'text/export/run': 'task',
  'text/exports': 'task',
  'text/exports/rename': 'task',
  'text/exports/archive': 'task',
  'text/import/load': 'task',
  'text/import/plan': 'query',
  'text/import/apply': 'edit',
  'text/import/clear': 'edit',
  'text/primary-language': 'query',
  'text/sync/sources': 'query',
  'text/sync/run': 'task',
  'text/sync/from': 'task',
  'text/merge/languages': 'query',
  'text/merge/analyse': 'task',
  'text/merge/state': 'query',
  'text/merge/choose': 'edit',
  'text/merge/include': 'edit',
  'text/merge/clear': 'edit',
  'text/merge/apply': 'edit',
  'text/merge/gaps': 'task',
  'text/merge/fill': 'task',
  'text/coverage': 'task',
  'text/dump': 'task',
  'text/reload/check': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'text/search/state': { args: OfTextView; result: TextSearchState | null }
    'text/search/clear': { args: OfTextView; result: null }
    'text/replace/state': { args: OfTextView; result: TextReplacementState | null }
    'text/replace/include': { args: IncludeTexts; result: TextReplacementState }
    'text/replace/clear': { args: OfTextView; result: null }
    'text/replace/apply': { args: OfTextReplacement; result: number }
    'text/export/name': { args: TextsToExport; result: TextExportName }
    'text/export/folder': { args: null; result: string }
    'text/import/plan': { args: OfTextView; result: TextImportPlan | null }
    'text/import/apply': { args: ApplyTextImport; result: string }
    'text/import/clear': { args: OfTextView; result: null }
    'text/primary-language': { args: null; result: TextContainerCategory }
    'text/sync/sources': { args: null; result: Array<TextSyncSources> }
    'text/merge/languages': { args: null; result: Array<TextMergeLanguage> }
    'text/merge/state': { args: OfTextView; result: MergeState | null }
    'text/merge/choose': { args: ChooseMerge; result: null }
    'text/merge/include': { args: IncludeMerge; result: null }
    'text/merge/clear': { args: OfTextView; result: null }
    'text/merge/apply': { args: OfMerge; result: MergedTexts }
  }
  interface ProjectTasks {
    'text/search/run': { args: RunTextSearch; result: TextSearchState | null }
    'text/search/copy': { args: OfTextView; result: number }
    'text/replace/preview': { args: PreviewTextReplacement; result: TextReplacementState | null }
    'text/export/run': { args: ExportTexts; result: TextExportResult }
    'text/exports': { args: null; result: Array<StoredTexts> }
    'text/exports/rename': { args: RenameTextExport; result: string }
    'text/exports/archive': { args: OfTextExport; result: null }
    'text/import/load': { args: LoadTextImport; result: TextImportPlan }
    'text/sync/run': { args: SyncTexts; result: SyncedTexts }
    'text/sync/from': { args: SyncTextsFrom; result: SyncedTexts }
    'text/merge/analyse': { args: AnalyseTextMerge; result: null }
    'text/merge/gaps': { args: OfTextView; result: TextMergeGaps | null }
    'text/merge/fill': { args: OfTextView; result: string }
    'text/coverage': { args: TextCoverageOf; result: Array<TextCoverage> }
    'text/dump': { args: DumpTexts; result: number }
    'text/reload/check': { args: CheckGameFiles; result: GameFileChecks }
  }
}
