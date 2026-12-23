// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, Availability, DocId, ErrorCode, FailedFile, LoadState, LogLevel, LogLine, LogPriority, OpenProjectInfo, ProjectId, SaveReport, SaveScope, UnsavedFile } from '../contract'

export type AppInfo = { version: string, 
/**
 * Where the newest crash log is, or where one would go.
 */
crashLogs: string, logFile: string | null, };

export type CloseProject = { project: ProjectId, 
/**
 * Unsaved changes are dropped. Without it they make the answer `Refused`.
 */
discard?: boolean, };

/**
 * One of the editors this program has, for the open project.
 */
export type EditorInfo = { id: string, availability: Availability, 
/**
 * null when it isn't available.
 */
state: EditorState | null, };

/**
 * Automatic saving saves the editor that was shown last.
 */
export type EditorShown = { editor: string, view?: number, };

export type EditorState = { "kind": "Loading" } | { "kind": "Loaded" } | { "kind": "Failed", error: AppError, };

export type Exit = { 
/**
 * As in `project/close`, for every open project.
 */
discard?: boolean, };

export type ListedProject = { configuration: ProjectConfiguration, game: ProjectType, 
/**
 * The short name of the game: `ER`. Its full name has the key `PROJECT_Enum_ProjectType_ER`.
 */
gameFolder: string, 
/**
 * Opened when the program starts.
 */
autoLoad: boolean, open: ProjectId | null, state: LoadState | null, };

export type LogLines = { 
/**
 * Only lines with a higher number.
 */
after?: number, };

export type OpenProject = { guid: string, 
/**
 * The program itself opens it. A failure is then a log line of high priority, as nobody waits for the answer.
 */
atStart?: boolean, };

export type PageAlive = { 
/**
 * `document.visibilityState == 'visible'`. A hidden page may be slow to answer and isn't taken for dead.
 */
visible: boolean, };

/**
 * Something in the page failed, such as an editor's component.
 */
export type PageError = { 
/**
 * The name of the editor or panel.
 */
place: string, message: string, stack?: string, };

export type ProjectArgs = { project: ProjectId, };

/**
 * What the user can change about a project. The game is fixed.
 */
export type ProjectConfiguration = { guid: string, name: string, projectPath: string, dataPath: string, 
/**
 * The group in the sidebar.
 */
folderTag: string, enableExternalMaterialData: boolean, 
/**
 * The ids of the editors that are switched on.
 */
editors: Array<string>, };

/**
 * The answer of `project/list`. Ask again after `projects-changed`.
 */
export type ProjectList = { 
/**
 * Every project the user has, in the order of their files. The sidebar sorts and groups them.
 */
projects: Array<ListedProject>, 
/**
 * In the order they were opened.
 */
open: Array<OpenProjectInfo>, 
/**
 * The one whose editors are shown.
 */
selected: ProjectId | null, 
/**
 * The guid of the project that is being opened. While its editors load it is in `open` already.
 */
loading: string | null, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

export type RemoveProject = { guid: string, discard?: boolean, };

export type SaveFiles = { editor: string, scope: SaveScope, };

export type UnsavedFiles = { files: Array<UnsavedFile>, 
/**
 * A save is running, which may take some of them off the list: ask again when it is done.
 */
saving: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'project/list': 'query',
  'project/open': 'task',
  'project/select': 'edit',
  'project/close': 'task',
  'project/reload': 'task',
  'project/save-descriptor': 'task',
  'project/remove': 'task',
  'project/editors': 'query',
  'project/editor-shown': 'edit',
  'project/navigate': 'edit',
  'files/unsaved': 'query',
  'files/save': 'task',
  'files/save-all': 'task',
  'log/lines': 'query',
  'app/info': 'query',
  'app/exit': 'task',
  'page/alive': 'query',
  'page/error': 'task',
  'page/layout': 'query',
  'page/save-layout': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'project/editors': { args: null; result: Array<EditorInfo> }
    'project/editor-shown': { args: EditorShown; result: null }
    'project/navigate': { args: string; result: null }
    'files/unsaved': { args: null; result: UnsavedFiles }
  }
  interface ProjectTasks {
    'files/save': { args: SaveFiles; result: SaveReport }
    'files/save-all': { args: null; result: SaveReport }
  }
  interface AppCommands {
    'project/list': { args: null; result: ProjectList }
    'project/select': { args: ProjectArgs; result: null }
    'log/lines': { args: LogLines; result: Array<LogLine> }
    'app/info': { args: null; result: AppInfo }
    'page/alive': { args: PageAlive; result: null }
    'page/layout': { args: null; result: string | null }
    'page/save-layout': { args: string; result: null }
  }
  interface AppTasks {
    'project/open': { args: OpenProject; result: ProjectId }
    'project/close': { args: CloseProject; result: null }
    'project/reload': { args: CloseProject; result: ProjectId }
    'project/save-descriptor': { args: ProjectConfiguration; result: null }
    'project/remove': { args: RemoveProject; result: null }
    'app/exit': { args: Exit; result: null }
    'page/error': { args: PageError; result: string | null }
  }
}
