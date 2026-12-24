// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, VanillaStatus } from '../contract'

/**
 * An entry without a text counts as an empty one.
 */
export type BulkTextEdit = { "kind": "Set", text: string, } | { "kind": "Prefix", text: string, } | { "kind": "Suffix", text: string, } | { "kind": "Replace", find: string, with: string, ignore_case: boolean, };

export type CopiedTexts = { count: number, 
/**
 * For the clipboard of the system.
 */
text: string, };

export type CreateTexts = { view: number, 
/**
 * The ID of the first entry, normally that of the active one, which is left out then.
 */
first: number, 
/**
 * How many come behind the first one.
 */
amount: number, 
/**
 * From one ID to the next.
 */
spacing: number, 
/**
 * For each slot. Null makes no entry there.
 */
texts: Array<string | null>, 
/**
 * What each one gets, the first one included. Those behind the last one of it get nothing.
 */
template: Array<string>, 
/**
 * In front of the text instead of behind it.
 */
is_prefix: boolean, };

export type CreatedTexts = { count: number, 
/**
 * IDs that are taken in one of the files, or can't be one. Without that of the active entry.
 */
taken: Array<string>, };

export type CreatorSlot = { label: string | null, 
/**
 * Empty when the group doesn't have the entry.
 */
text: string, 
/**
 * The template goes to this one.
 */
hasTemplate: boolean, };

export type DuplicateTextBy = { view: number, 
/**
 * What the ID of a copy is higher by.
 */
offset: number, 
/**
 * How many copies of each.
 */
amount: number, 
/**
 * Whether the second copy gets twice the offset, and so on. Otherwise all have the same ID.
 */
adjusts: boolean, };

export type DuplicatedTexts = { 
/**
 * Without the entries that belong to them.
 */
count: number, 
/**
 * How many copies weren't made, as their ID is taken or can't be one.
 */
skipped: number, };

export type EditTextSelection = { view: number, with: BulkTextEdit, };

export type EditedTexts = { changed: number, selected: number, };

/**
 * Looks for an ID or, when there is a text, for entries that contain it.
 */
export type FindTextEntry = { view: number, id: number, 
/**
 * Case doesn't count.
 */
text: string | null, 
/**
 * Begins behind the active entry, so that doing it again finds the next one. Otherwise at the top.
 */
from_selection: boolean, };

/**
 * What the texts of an FMG are for: the headings of the file list.
 */
export type FmgGroup = "Common" | "Menu" | "Title" | "Summary" | "Description" | "Effect" | "Unknown";

export type FmgInfo = { fmg: DocId, 
/**
 * In the container; -1 for a file of its own.
 */
id: number, 
/**
 * `WeaponName.fmg`
 */
name: string, 
/**
 * What people call it. Null when the program doesn't know it.
 */
displayName: string | null, 
/**
 * `Title_Weapons_DLC1`, as paramdefs name it. Empty when the program doesn't know it.
 */
internalName: string, group: FmgGroup, part: GamePart, 
/**
 * Whether its entries belong to some of other FMGs (`Text Entry Groups.json`).
 */
grouped: boolean, entryCount: number, unsaved: boolean, vanilla: VanillaStatus, };

/**
 * What an FMG came with.
 */
export type GamePart = "Base" | "Dlc1" | "Dlc2" | "Unknown";

export type OfTextView = { view: number, };

export type OpenTextViews = { views: Array<number>, active: number, };

export type PasteTexts = { view: number, 
/**
 * Each at the next ID that is free, instead of at its own, where it takes the place of what is there.
 */
as_new: boolean, };

export type PastedTexts = { added: number, changed: number, };

/**
 * Entries without one aren't there.
 */
export type ReferenceText = { entry: number, text: string | null, };

export type RestoreTexts = { view: number, 
/**
 * Instead of the selected ones.
 */
all: boolean, };

export type SearchInTextView = { view: number, list: TextSearched, search: TextSearch, };

export type SelectTextContainer = { view: number, container: number, };

export type SelectTextFile = { view: number, fmg: DocId, };

export type SelectTextNear = { view: number, 
/**
 * In the FMG.
 */
index: number, };

export type TextContainerInfo = { container: number, path: string, 
/**
 * The file's, without the extensions: `item_dlc02`.
 */
name: string, 
/**
 * `Item - DLC 2`. In Dark Souls II what the file is about.
 */
displayName: string, 
/**
 * `TraditionalChinese`
 */
language: string, 
/**
 * In the user's language.
 */
languageName: string, 
/**
 * Dark Souls II: the list has a level more there.
 */
folder: TextFolder | null, 
/**
 * The game has it only for older versions.
 */
unused: boolean, 
/**
 * Whether its FMGs are here. If not, `text/read` reads them.
 */
read: boolean, 
/**
 * Why it couldn't be read.
 */
problem: string | null, fmgCount: number, unsaved: boolean, vanilla: VanillaStatus, };

/**
 * What the search and the settings leave of all containers. There are no `docs`, as for `text/containers`: ask again after any
 * change.
 */
export type TextContainerList = { version: number, 
/**
 * The language that links lead to.
 */
primaryLanguage: string, languages: Array<TextLanguage>, };

export type TextContainerRow = { label: string, selected: boolean, 
/**
 * What the game does with it, when there are several.
 */
hint: string | null, info: TextContainerInfo, };

/**
 * What the tool starts with.
 */
export type TextCreator = { entry: number, id: number, 
/**
 * The entry has no text, so that nothing can be made after it.
 */
isNull: boolean, 
/**
 * Those of its group, or only its own without a label.
 */
slots: Array<CreatorSlot>, docs: Array<DocId>, version: number, };

export type TextDeleted = { count: number, selected: number, };

/**
 * The files of the container that a view shows, as far as the search and the settings leave them.
 */
export type TextFileList = { version: number, 
/**
 * Null while the container isn't read, when any change can be the one that does it.
 */
docs: Array<DocId> | null, sections: Array<TextFileSection>, };

export type TextFileRow = { label: string, selected: boolean, info: FmgInfo, };

export type TextFileSection = { 
/**
 * Null in Dark Souls II, where a container is one file.
 */
title: string | null, 
/**
 * Which of the files for the base game and its DLCs the game looks in first.
 */
hint: string | null, rows: Array<TextFileRow>, };

/**
 * Dark Souls II: the folder that a file is in.
 */
export type TextFolder = "Common" | "BloodMessage" | "Talk";

export type TextFolderRows = { folder: TextFolder | null, title: string | null, rows: Array<TextContainerRow>, };

export type TextLanguage = { 
/**
 * `English`
 */
language: string, 
/**
 * In the user's language.
 */
title: string, 
/**
 * The one that is unfolded at first.
 */
isPrimary: boolean, 
/**
 * One without a title, or in Dark Souls II one for each folder.
 */
folders: Array<TextFolderRows>, };

/**
 * The languages that the game has, to choose from.
 */
export type TextLanguageName = { 
/**
 * As `language` of a container.
 */
language: string, 
/**
 * As the settings have it.
 */
category: number, 
/**
 * In the user's language.
 */
name: string, };

/**
 * What a view shows. It changes with every `view-changed` of the view, with its `docs` and with the settings.
 */
export type TextPanel = { 
/**
 * While it isn't read, `text/view/open-container` does that, unless it has a `problem`.
 */
container: TextContainerInfo | null, 
/**
 * Whether the container is a file of its own instead of a binder.
 */
isLoose: boolean, 
/**
 * `DCX_KRAK`
 */
compression: string, file: FmgInfo | null, 
/**
 * The entry that the contents are of.
 */
active: number | null, 
/**
 * How many of the entries in the list are selected.
 */
selected: number, searches: TextSearches, 
/**
 * The entries of the game that the project doesn't have any more, when the list shows those.
 */
deleted: TextDeleted | null, 
/**
 * Whether the texts are compared with the game's.
 */
isCompared: boolean, 
/**
 * Null while the container isn't read, when any change can be the one that does it.
 */
docs: Array<DocId> | null, version: number, };

/**
 * The text beside each text that the contents show: the game's, or that of another language, as the user chose.
 */
export type TextReference = { version: number, 
/**
 * What it is from, in the user's language.
 */
source: string, 
/**
 * The container that has to be read first, with `text/read`.
 */
unread: number | null, texts: Array<ReferenceText>, };

export type TextSearch = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

export type TextSearched = "Containers" | "Files" | "Entries";

export type TextSearches = { containers: TextSearch, files: TextSearch, entries: TextSearch, };

/**
 * Names for a series of entries, such as those of the infusions.
 */
export type TextTemplate = { name: string, isPrefix: boolean, amount: number, spacing: number, entries: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'text/view/open': 'edit',
  'text/view/close': 'edit',
  'text/view/activate': 'edit',
  'text/view/search': 'edit',
  'text/view/select-container': 'edit',
  'text/view/select-file': 'edit',
  'text/view/select-near': 'edit',
  'text/view/find': 'edit',
  'text/view/open-container': 'task',
  'text/view/containers': 'query',
  'text/view/files': 'query',
  'text/view/status-version': 'query',
  'text/views': 'query',
  'text/view': 'query',
  'text/view/reference': 'query',
  'text/languages': 'query',
  'text/selection/associated': 'query',
  'text/selection/duplicate': 'edit',
  'text/selection/duplicate-by': 'edit',
  'text/selection/delete': 'edit',
  'text/selection/edit': 'edit',
  'text/selection/revert': 'edit',
  'text/deleted/restore': 'edit',
  'text/selection/text': 'query',
  'text/selection/copy': 'edit',
  'text/copied': 'query',
  'text/paste': 'edit',
  'text/creator': 'query',
  'text/creator/templates': 'query',
  'text/creator/create': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'text/view/open': { args: null; result: number }
    'text/view/close': { args: OfTextView; result: null }
    'text/view/activate': { args: OfTextView; result: null }
    'text/view/search': { args: SearchInTextView; result: null }
    'text/view/select-container': { args: SelectTextContainer; result: null }
    'text/view/select-file': { args: SelectTextFile; result: null }
    'text/view/select-near': { args: SelectTextNear; result: null }
    'text/view/find': { args: FindTextEntry; result: boolean }
    'text/view/containers': { args: OfTextView; result: TextContainerList }
    'text/view/files': { args: OfTextView; result: TextFileList }
    'text/view/status-version': { args: null; result: number }
    'text/views': { args: null; result: OpenTextViews }
    'text/view': { args: OfTextView; result: TextPanel }
    'text/view/reference': { args: OfTextView; result: TextReference }
    'text/languages': { args: null; result: Array<TextLanguageName> }
    'text/selection/associated': { args: OfTextView; result: number }
    'text/selection/duplicate': { args: OfTextView; result: Changes | null }
    'text/selection/duplicate-by': { args: DuplicateTextBy; result: DuplicatedTexts }
    'text/selection/delete': { args: OfTextView; result: Changes | null }
    'text/selection/edit': { args: EditTextSelection; result: EditedTexts }
    'text/selection/revert': { args: OfTextView; result: number }
    'text/deleted/restore': { args: RestoreTexts; result: number }
    'text/selection/text': { args: OfTextView; result: string }
    'text/selection/copy': { args: OfTextView; result: CopiedTexts }
    'text/copied': { args: null; result: number }
    'text/paste': { args: PasteTexts; result: PastedTexts }
    'text/creator': { args: OfTextView; result: TextCreator | null }
    'text/creator/templates': { args: null; result: Array<TextTemplate> }
    'text/creator/create': { args: CreateTexts; result: CreatedTexts }
  }
  interface ProjectTasks {
    'text/view/open-container': { args: OfTextView; result: null }
  }
}
