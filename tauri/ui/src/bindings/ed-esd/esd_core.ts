// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, SaveReport, VanillaStatus } from '../contract'

/**
 * A binder of ESDs, or a loose one.
 */
export type ContainerInfo = { container: DocId, 
/**
 * `m10_00_00_00.talkesdbnd`, or `c0000` for a loose one.
 */
name: string, path: string, kind: ScriptKind, isBinder: boolean, alias: string | null, 
/**
 * How the project's file compares with the game's. `None` until that is known.
 */
status: VanillaStatus, state: ReadState, 
/**
 * Made here, and not saved yet.
 */
isNew: boolean, 
/**
 * The project has its own copy.
 */
inProject: boolean, 
/**
 * The next save takes the project's copy away and the game's is used again.
 */
isReverting: boolean, isUnsaved: boolean, };

/**
 * The file list, in its order. It names no documents, because new ones can come: ask again after every `doc-changed`, and
 * after `files-changed`.
 */
export type ContainerList = { containers: Array<ContainerInfo>, version: number, };

export type EsdFileInfo = { file: number, 
/**
 * `t100000`
 */
name: string, alias: string | null, 
/**
 * Why it couldn't be read. It is kept as it is when its binder is saved.
 */
error: AppError | null, 
/**
 * `None` when it couldn't be read.
 */
machineCount: number | null, };

/**
 * The ESDs of a container, in the order of the binder. Empty before it is opened.
 */
export type EsdFileList = { files: Array<EsdFileInfo>, version: number, docs: Array<DocId>, };

export type MachineInfo = { 
/**
 * The ID in the game. As text, because it has 64 bits.
 */
id: string, 
/**
 * `x0`, or the ID.
 */
label: string, 
/**
 * The alias, else the name that the game ships.
 */
name: string | null, 
/**
 * The name that the game ships, also when the alias is another one.
 */
originalName: string | null, stateCount: number, 
/**
 * How often the machines of the file call it.
 */
callCount: number, };

/**
 * The machines of an ESD: those of the game by ID, then the sub-machines `x0`, `x1` and so on.
 */
export type MachineList = { machines: Array<MachineInfo>, version: number, docs: Array<DocId>, };

/**
 * What the user gives a name.
 */
export type Named = { "kind": "Container", container: DocId, } | { "kind": "File", file: number, } | { "kind": "Machine", file: number, 
/**
 * The ID in the game, as text.
 */
machine: string, };

export type OfContainer = { container: DocId, };

export type OfFile = { file: number, };

/**
 * Whether the files of a container were read.
 */
export type ReadState = { "kind": "NotRead" } | { "kind": "Failed", error: AppError, } | { "kind": "Read" };

/**
 * What an ESD scripts. It gives the catalogue, and the group in the file list; the order is that of the groups.
 */
export type ScriptKind = "Talk" | "Chr" | "Menu" | "Event" | "AI" | "Other";

/**
 * Saved at once.
 */
export type SetAlias = { of: Named, 
/**
 * Empty to remove it.
 */
name: string, };

export type SetComment = { 
/**
 * The id of a state, condition or command.
 */
block: number, 
/**
 * Empty to remove it.
 */
text: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'esd/containers': 'query',
  'esd/open': 'task',
  'esd/files': 'query',
  'esd/machines': 'query',
  'esd/comment/set': 'task',
  'esd/alias/set': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'esd/containers': { args: null; result: ContainerList }
    'esd/files': { args: OfContainer; result: EsdFileList }
    'esd/machines': { args: OfFile; result: MachineList }
  }
  interface ProjectTasks {
    'esd/open': { args: OfContainer; result: null }
    'esd/comment/set': { args: SetComment; result: null }
    'esd/alias/set': { args: SetAlias; result: SaveReport }
  }
}
