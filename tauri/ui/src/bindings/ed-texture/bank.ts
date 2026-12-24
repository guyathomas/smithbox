// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId, VanillaStatus } from '../contract'

export type CopyContainerAs = { path: string, 
/**
 * Without folder and extension.
 */
name: string, };

export type OfTpf = { tpf: number, };

export type TextureContainerKind = "Loose" | "Binder" | "Packed";

/**
 * A container by its path, as the lists of files have it.
 */
export type TextureContainerPath = { path: string, };

/**
 * The state of an open container. It changes with its document.
 */
export type TextureContainerState = { doc: DocId, path: string, name: string, kind: TextureContainerKind, 
/**
 * The project has it, and the game loads that one.
 */
isOwn: boolean, unsaved: boolean, 
/**
 * Only the files that are TPFs or should be.
 */
tpfs: Array<TpfInfo>, version: number, };

export type TextureEntry = { id: number, name: string, width: number, height: number, 
/**
 * Null when the texture can't be read, and for those of consoles, whose properties have it.
 */
format: string | null, };

/**
 * How the TPFs and textures of an open container compare with the game's.
 */
export type TextureStatuses = { container: VanillaStatus, 
/**
 * `texture/container/compare` has to run first, and until then everything has the status `None`.
 */
missing: boolean, tpfs: Array<TpfStatus>, };

export type TpfInfo = { id: number, 
/**
 * As in the binder, often a whole path.
 */
name: string, 
/**
 * The name without folder and extensions, which is what a rename changes.
 */
stem: string, textures: number, modified: boolean, 
/**
 * It couldn't be read. It is kept as it is.
 */
unreadable: boolean, 
/**
 * Only those of PC games are.
 */
editable: boolean, 
/**
 * Such as `PC` or `PS4`.
 */
platform: string | null, };

export type TpfStatus = { id: number, status: VanillaStatus, 
/**
 * In the order of the textures.
 */
textures: Array<VanillaStatus>, };

/**
 * The textures of a TPF. They change with the document of the container.
 */
export type TpfTextures = { doc: DocId, textures: Array<TextureEntry>, version: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/container/open': 'task',
  'texture/container/state': 'query',
  'texture/container/statuses': 'query',
  'texture/container/compare': 'task',
  'texture/container/copy-to-project': 'task',
  'texture/container/copy-as-problem': 'query',
  'texture/container/copy-as': 'task',
  'texture/tpf/textures': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'texture/container/state': { args: TextureContainerPath; result: TextureContainerState | null }
    'texture/container/statuses': { args: TextureContainerPath; result: TextureStatuses | null }
    'texture/container/copy-as-problem': { args: CopyContainerAs; result: string | null }
    'texture/tpf/textures': { args: OfTpf; result: TpfTextures }
  }
  interface ProjectTasks {
    'texture/container/open': { args: TextureContainerPath; result: DocId }
    'texture/container/compare': { args: TextureContainerPath; result: null }
    'texture/container/copy-to-project': { args: TextureContainerPath; result: null }
    'texture/container/copy-as': { args: CopyContainerAs; result: string }
  }
}
