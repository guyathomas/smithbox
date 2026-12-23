// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ChangedIds, Changes, DocId, ErrorCode, FailedFile, Reveal, SaveReport } from '../contract'

export type EditEntry = { list: DocId, id: number, field: EntryField, text: string, };

export type EntriesText = { list: DocId, 
/**
 * As a Markdown table, for developers.
 */
table: boolean, };

export type EntryField = "Id" | "Name" | "Tags" | "Description";

/**
 * What a page shows. It changes with every `view-changed` of the page and with its documents.
 */
export type MetadataPage = { 
/**
 * The project has the data for the page. The enums come with the params.
 */
isLoaded: boolean, 
/**
 * null until the user picks one.
 */
shown: ShownList | null, 
/**
 * Something on the page is unsaved.
 */
isUnsaved: boolean, 
/**
 * Where the page's files are saved.
 */
folder: string, docs: Array<DocId>, };

export type MoveEntries = { list: DocId, filter: string, 
/**
 * The row that was dragged. The other selected ones go with it if it is one of them.
 */
id: number, target: number, 
/**
 * Behind the target, not before it.
 */
after: boolean, };

/**
 * The entries that are selected and that the search box lets through.
 */
export type OfSelection = { list: DocId, filter: string, };

/**
 * Aliases and enums are two pages, each with a history of its own, as in C#.
 */
export type Page = "Aliases" | "Enums";

export type Reload = { 
/**
 * Unsaved aliases may be lost. Without it nothing happens when there are some.
 */
discard: boolean, };

export type SaveBase = { page: Page, 
/**
 * The source of Smithbox.
 */
folder: string, };

export type ShownList = { list: DocId, name: string, count: number, 
/**
 * The entry that was clicked last, or that an edit or an undo has shown.
 */
active: number | null, 
/**
 * Why it can't be edited: its file is there but can't be read.
 */
protected: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'project/metadata': 'edit',
  'project/add-entry': 'edit',
  'project/edit-entry': 'edit',
  'project/duplicate-entries': 'edit',
  'project/delete-entries': 'edit',
  'project/move-entries': 'edit',
  'project/sort-entries': 'edit',
  'project/entries-text': 'query',
  'project/reload-aliases': 'task',
  'project/regenerate-aliases': 'task',
  'project/save-base': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'project/metadata': { args: Page; result: MetadataPage }
    'project/add-entry': { args: DocId; result: Changes | null }
    'project/edit-entry': { args: EditEntry; result: Changes | null }
    'project/duplicate-entries': { args: OfSelection; result: Changes | null }
    'project/delete-entries': { args: OfSelection; result: Changes | null }
    'project/move-entries': { args: MoveEntries; result: Changes | null }
    'project/sort-entries': { args: DocId; result: Changes | null }
    'project/entries-text': { args: EntriesText; result: string }
  }
  interface ProjectTasks {
    'project/reload-aliases': { args: Reload; result: null }
    'project/regenerate-aliases': { args: Reload; result: null }
    'project/save-base': { args: SaveBase; result: SaveReport }
  }
}
