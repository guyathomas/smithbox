// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ErrorCode, ProjectId } from '../contract'

export type BuildRelease = { review: ReviewedProject, request: CreateRelease, };

export type ConfigureRelease = { before: ReleaseSettings, after: ReleaseSettings, };

export type CreateRelease = { planVersion: string, scanVersion: string, allowInside: boolean, overwrite: boolean, };

export type LoadedRelease = { info: ReleaseInfo, folderVersion: string, };

export type Reason = "None" | "HiddenData" | "Backup" | "UnpackedFolder" | "SerializedCopy" | "Archive" | "SystemFile" | "ProjectFile" | "UserPattern" | "Link";

export type ReleaseEntry = { relativePath: string, fileCount: number, size: string, reason: Reason, pattern: string, };

/**
 * Keep the fields editable if the saved output folder can no longer be used.
 */
export type ReleaseInfo = { "Ready": ReleasePlan } | { "Unavailable": { settings: ReleaseSettings, error: AppError, } };

export type ReleasePlan = { settings: ReleaseSettings, folder: string, target: string, prefix: string, inside: boolean, exists: boolean, 
/**
 * Length of the archive on disk, independent of its uncompressed inputs.
 */
bytes: string, version: string, };

/**
 * The row selected in the Project Editor can be closed, or a different
 * project from the active editor session. Only the registry supplies paths.
 */
export type ReleaseProject = { guid: string, name: string, projectPath: string, open: ProjectId | null, };

export type ReleaseScan = { included: Array<ReleaseEntry>, excluded: Array<ReleaseEntry>, includedSize: string, excludedSize: string, excludedFileCount: number, incompleteCounts: boolean, version: string, };

export type ReleaseSettings = { OutputFolder: string, ArchiveName: string, RootFolder: string, ExcludePatterns: Array<string>, };

/**
 * A registry entry can still have the same spelling after a folder was
 * moved or a project alias was pointed at a different project.
 */
export type ReviewedProject = { project: ReleaseProject, folderVersion: string, };

export type SaveReleaseSettings = { review: ReviewedProject, change: ConfigureRelease, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'project/release/load': 'task',
  'project/release/configure': 'task',
  'project/release/scan': 'task',
  'project/release/create': 'task',
} as const

declare module '$lib/api' {
  interface AppTasks {
    'project/release/load': { args: ReleaseProject; result: LoadedRelease }
    'project/release/configure': { args: SaveReleaseSettings; result: ReleasePlan }
    'project/release/scan': { args: ReviewedProject; result: ReleaseScan }
    'project/release/create': { args: BuildRelease; result: ReleasePlan }
  }
}
