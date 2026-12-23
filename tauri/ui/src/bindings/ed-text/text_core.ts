// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, VanillaStatus } from '../contract'

export type AddTextEntries = { view: number, entries: Array<AddedEntry>, };

export type AddedEntry = { fmg: DocId, id: number, text: string | null, };

export type DeleteTextEntries = { view: number, entries: Array<number>, 
/**
 * Whether the other entries of their groups go too. Null for what the user has set.
 */
grouped: boolean | null, };

export type DeletedEntries = { version: number, docs: Array<DocId>, entries: Array<DeletedEntry>, };

/**
 * An entry of the game that the project doesn't have any more.
 */
export type DeletedEntry = { id: number, text: string | null, };

export type DuplicateTextEntries = { view: number, entries: Array<EntryCopy>, 
/**
 * Whether the other entries of their groups are copied too. Null for what the user has set.
 */
grouped: boolean | null, };

export type EntryCopy = { entry: number, 
/**
 * Null for the next one that is free.
 */
id: number | null, };

/**
 * Some of the entries of an FMG.
 */
export type EntryWindow = { fmg: DocId, first: number, 
/**
 * At most 1000 come at once.
 */
count: number, };

export type FindText = { 
/**
 * `Title_Weapons`; in Dark Souls II the name of a file.
 */
role: string, id: number, };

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

export type FoundTextEntry = { container: number, path: string, fmg: DocId, entry: number, id: number, text: string | null, };

/**
 * What an FMG came with.
 */
export type GamePart = "Base" | "Dlc1" | "Dlc2" | "Unknown";

export type OfFmg = { fmg: DocId, };

export type OfTextContainer = { container: number, };

export type OfTextContainers = { containers: Array<number>, };

export type OfTextEntry = { entry: number, };

export type SetEntryId = { view: number, entry: number, id: number, 
/**
 * Whether the other entries of its group get the ID too. Null for what the user has set.
 */
grouped: boolean | null, };

export type SetEntryTexts = { view: number, 
/**
 * All of them are one step to undo. Of several for one entry the last one counts. Those that change nothing are left out.
 */
changes: Array<TextChange>, };

export type TextChange = { entry: number, text: string | null, };

/**
 * A container with its FMGs, in the order of the file.
 */
export type TextContainer = { version: number, 
/**
 * Null as long as it isn't read, when any change can be the one that does it.
 */
docs: Array<DocId> | null, info: TextContainerInfo, fmgs: Array<FmgInfo>, };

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
 * All containers of the project. There are no `docs`, so that a page asks again after any change: reading a container opens
 * documents that the last answer couldn't name.
 */
export type TextContainers = { version: number, 
/**
 * The language that links lead to, as in `language` of a container.
 */
primaryLanguage: string, 
/**
 * By language, then by name.
 */
containers: Array<TextContainerInfo>, };

export type TextEntries = { version: number, docs: Array<DocId>, 
/**
 * Of the whole FMG.
 */
total: number, first: number, entries: Array<TextEntry>, };

export type TextEntry = { 
/**
 * Stays the same whatever happens to the entry.
 */
entry: number, id: number, 
/**
 * Null is an entry without a text, which isn't the same as an empty one.
 */
text: string | null, vanilla: VanillaStatus, };

/**
 * An entry with everything around it.
 */
export type TextEntryDetails = { version: number, docs: Array<DocId>, container: number, fmg: DocId, entry: TextEntry, 
/**
 * The game's text for the ID. Null when it has no such entry, or it has no text there, which `vanilla` of the entry tells.
 */
vanillaText: string | null, 
/**
 * The entries with the same ID that belong to it, itself included. Empty when its FMG is in no group.
 */
group: Array<TextSlot>, };

/**
 * Dark Souls II: the folder that a file is in.
 */
export type TextFolder = "Common" | "BloodMessage" | "Talk";

export type TextSlot = { fmg: DocId, 
/**
 * `Title`, `Summary`
 */
meaning: string, 
/**
 * The same in the user's language.
 */
label: string, 
/**
 * Null when the FMG has no entry with the ID.
 */
entry: TextEntry | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'text/containers': 'query',
  'text/container': 'query',
  'text/entries': 'query',
  'text/deleted': 'query',
  'text/entry': 'query',
  'text/find': 'query',
  'text/entry/set-text': 'edit',
  'text/entry/set-id': 'edit',
  'text/entry/add': 'edit',
  'text/entry/duplicate': 'edit',
  'text/entry/delete': 'edit',
  'text/read': 'task',
  'text/preload': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'text/containers': { args: null; result: TextContainers }
    'text/container': { args: OfTextContainer; result: TextContainer }
    'text/entries': { args: EntryWindow; result: TextEntries }
    'text/deleted': { args: OfFmg; result: DeletedEntries }
    'text/entry': { args: OfTextEntry; result: TextEntryDetails }
    'text/find': { args: FindText; result: FoundTextEntry | null }
    'text/entry/set-text': { args: SetEntryTexts; result: Changes | null }
    'text/entry/set-id': { args: SetEntryId; result: Changes | null }
    'text/entry/add': { args: AddTextEntries; result: Changes | null }
    'text/entry/duplicate': { args: DuplicateTextEntries; result: Changes | null }
    'text/entry/delete': { args: DeleteTextEntries; result: Changes | null }
  }
  interface ProjectTasks {
    'text/read': { args: OfTextContainers; result: number }
    'text/preload': { args: null; result: null }
  }
}
