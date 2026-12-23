// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type BackupKind = "Files" | "Folders";

/**
 * In the order the form is checked.
 */
export type Field = "Game" | "DataPath" | "Name" | "ProjectPath";

export type FindBackups = { guid: string, kind: BackupKind, };

export type FormCheck = { 
/**
 * In the order of the form, errors before warnings.
 */
problems: Array<FormProblem>, 
/**
 * The name the project gets: the one of its folder when none was entered.
 */
name: string, hasProjectFolder: boolean, hasDataFolder: boolean, 
/**
 * What `project/create-folder` would make. null without a name or a default mod folder in the settings.
 */
newFolder: string | null, };

export type FormProblem = { field: Field, 
/**
 * Worth a look, but allowed.
 */
isWarning: boolean, 
/**
 * The localization key and what goes into it.
 */
key: string, arguments: Array<string>, };

export type FoundBackups = { 
/**
 * For `project/delete-backups`, which deletes these and no others. Only the last search can be used.
 */
id: number, count: number, 
/**
 * How many of them are `.bak` files.
 */
bakCount: number, 
/**
 * `12.5 MB`
 */
size: string, 
/**
 * The first ones, by their names.
 */
names: Array<string>, 
/**
 * Of the last one.
 */
last: string | null, 
/**
 * There are `.bak` files that stay, because they are the game's original files.
 */
keptOriginals: boolean, };

export type Game = { game: ProjectType, 
/**
 * The short name: `ER`. The full name has the key `PROJECT_Enum_ProjectType_ER`.
 */
folder: string, 
/**
 * Its data folder, when Steam has installed it.
 */
installed: string | null, 
/**
 * The editors that can work with it.
 */
editors: Array<string>, };

/**
 * What a project can be made for. The games are in the order of the C# program.
 */
export type Games = { games: Array<Game>, 
/**
 * The editors that this version has. The switches of others keep their value, for the C# program.
 */
written: Array<string>, };

export type Me3 = { 
/**
 * ME3 can start the game.
 */
isSupported: boolean, profile: string | null, 
/**
 * The folder for profiles is set and there.
 */
hasFolder: boolean, };

export type NewProject = { game: ProjectType, name: string, projectPath: string, dataPath: string, folderTag: string, 
/**
 * The ids of the editors that are switched off. New projects have all others.
 */
editorsOff: Array<string>, };

/**
 * What the user has entered so far.
 */
export type ProjectForm = { 
/**
 * Of a project in the list. null: a new one.
 */
guid: string | null, game: ProjectType, name: string, projectPath: string, dataPath: string, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

export type Search = { text: string, exact: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'project/games': 'task',
  'project/search': 'query',
  'project/check': 'task',
  'project/create': 'task',
  'project/import': 'task',
  'project/create-folder': 'task',
  'project/storage-folder': 'task',
  'project/me3': 'task',
  'project/create-profile': 'task',
  'project/launch': 'task',
  'project/find-backups': 'task',
  'project/delete-backups': 'task',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'project/search': { args: Search; result: Array<string> }
  }
  interface AppTasks {
    'project/games': { args: null; result: Games }
    'project/check': { args: ProjectForm; result: FormCheck }
    'project/create': { args: NewProject; result: string }
    'project/import': { args: string; result: string }
    'project/create-folder': { args: string; result: string }
    'project/storage-folder': { args: null; result: string }
    'project/me3': { args: string; result: Me3 }
    'project/create-profile': { args: string; result: string }
    'project/launch': { args: string; result: null }
    'project/find-backups': { args: FindBackups; result: FoundBackups }
    'project/delete-backups': { args: number; result: Array<string> }
  }
}
