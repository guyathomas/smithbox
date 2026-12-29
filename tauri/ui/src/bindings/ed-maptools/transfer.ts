// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, SaveReport } from '../contract'

export type AssignPiece = { view: number, doc: DocId, version: number, objects: Array<number>, };

export type Copied = { added: number, low_detail: number, skipped: Array<string>, errors: Array<string>, report: SaveReport, };

export type CopyTextures = { view: number, id: number, requests: Array<TextureChoice>, targets: Array<string>, confirmed: Array<DirtyBinder>, };

export type Destinations = { view: number, id: number, targets: Array<string>, };

export type DirtyBinder = { path: string, doc: DocId, version: number, };

export type Missing = { name: string, sources: Array<string>, texture_paths: Array<string>, used_by: Array<string>, };

export type NotFound = { name: string, texture_path: string, used_by: Array<string>, };

export type Origin = { "Piece": { asset_map: string, stem: string, } } | { "Map": { doc: DocId, objects: Array<number> | null, } };

export type PartPlan = { request: PartRequest, target: string, models: Array<[string, PiecePlan]>, failed: { [key in string]: string }, transferable: number, };

export type PartReport = { parts: Array<number>, files: Array<string>, failed: { [key in string]: string }, };

export type PartRequest = { view: number, source: DocId, source_version: number, target: DocId, target_version: number, objects: Array<number>, };

export type PiecePlan = { request: PieceRequest, source_path: string, target_path: string, asset_map: string, target_stem: string, model: string, };

export type PieceRequest = { source_map: string, stem: string, target: string, number: string | null, };

export type Port = { plan: PiecePlan, assign: AssignPiece | null, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

export type Scan = { view: number, target: string, origin: Origin, };

export type SourceMap = { id: DocId, name: string, version: number, active: boolean, };

export type TextureChoice = { name: string, source: string, };

export type TextureScan = { id: number, target_key: string, target_binders: Array<string>, model_count: number, used_count: number, present_count: number, own_tpf_count: number, missing: Array<Missing>, not_found: Array<NotFound>, problems: Array<string>, };

export type TransferFiles = { game: ProjectType, textures: boolean, maps: Array<string>, pieces: boolean, };

export type TransferPage = { maps: Array<SourceMap>, rows: Array<TransferRow>, matching: Array<number>, selected: Array<number>, selected_pieces: Array<number>, };

export type TransferRow = { id: number, name: string, model: string, piece: boolean, dummy: boolean, selected: boolean, };

export type View = { view: number, source: DocId | null, filter: string, start: number, count: number, for_texture_scan?: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/transfer/files': 'query',
  'map/transfer/plan': 'query',
  'map/transfer/piece': 'task',
  'map/transfer/parts': 'query',
  'map/transfer/preview': 'query',
  'map/transfer/duplicate': 'task',
  'map/transfer/scan': 'task',
  'map/transfer/dirty': 'query',
  'map/transfer/copy': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/transfer/files': { args: null; result: TransferFiles }
    'map/transfer/plan': { args: PieceRequest; result: PiecePlan }
    'map/transfer/parts': { args: View; result: TransferPage }
    'map/transfer/preview': { args: PartRequest; result: PartPlan }
    'map/transfer/dirty': { args: Destinations; result: Array<DirtyBinder> }
  }
  interface ProjectTasks {
    'map/transfer/piece': { args: Port; result: PiecePlan }
    'map/transfer/duplicate': { args: PartPlan; result: PartReport }
    'map/transfer/scan': { args: Scan; result: TextureScan }
    'map/transfer/copy': { args: CopyTextures; result: Copied }
  }
}
