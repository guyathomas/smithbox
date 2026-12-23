// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ActionOf = { device: Device, 
/**
 * A `KeybindId` or a `MousebindId`.
 */
action: string, };

export type Device = "Keyboard" | "Mouse";

export type ExportTheme = { name: string, 
/**
 * Without it, a theme of that name is a `Conflict`.
 */
overwrite: boolean, };

export type Languages = { 
/**
 * The language of the program.
 */
selected: string, languages: Array<Named>, };

/**
 * Something with a name that the user sees by its localization key.
 */
export type Named = { 
/**
 * What the setting holds.
 */
name: string, key: string, };

/**
 * What some settings of the Param Editor can be, for the game of a project.
 */
export type ParamChoices = { annotationLanguages: Array<Named>, importLanguages: Array<Named>, 
/**
 * The versions of the game that the param reloader knows. The setting is the place in this list.
 */
reloaderVersions: Array<string>, };

export type Pressed = { "kind": "Key", code: string, } | { "kind": "Button", button: number, };

/**
 * What the message is about. Both are saved.
 */
export type Saved = "Preferences" | "Shortcuts";

/**
 * Puts what the user pressed in the place of one binding.
 */
export type SetBinding = { action: string, 
/**
 * Which of the action's bindings. The number of them adds one.
 */
index: number, pressed: Pressed, ctrl: boolean, shift: boolean, alt: boolean, };

export type ThemeColor = { 
/**
 * The C# name: `ImGui_MainBg`.
 */
name: string, 
/**
 * Red, green, blue and opacity from 0 to 1.
 */
color: [number, number, number, number], };

export type Themes = { folder: string, names: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'settings/save': 'task',
  'settings/reset': 'task',
  'settings/set-binding': 'edit',
  'settings/clear-bindings': 'edit',
  'settings/reset-bindings': 'edit',
  'settings/languages': 'query',
  'settings/select-language': 'task',
  'settings/themes': 'task',
  'settings/select-theme': 'task',
  'settings/set-theme-color': 'edit',
  'settings/export-theme': 'task',
  'settings/cores': 'query',
  'settings/param-choices': 'query',
  'settings/text-languages': 'task',
  'settings/reload-param-meta': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'settings/param-choices': { args: null; result: ParamChoices }
  }
  interface ProjectTasks {
    'settings/text-languages': { args: null; result: Array<Named> }
    'settings/reload-param-meta': { args: null; result: null }
  }
  interface AppCommands {
    'settings/set-binding': { args: SetBinding; result: null }
    'settings/clear-bindings': { args: ActionOf; result: null }
    'settings/reset-bindings': { args: ActionOf | null; result: null }
    'settings/languages': { args: null; result: Languages }
    'settings/set-theme-color': { args: ThemeColor; result: null }
    'settings/cores': { args: null; result: number }
  }
  interface AppTasks {
    'settings/save': { args: Saved; result: null }
    'settings/reset': { args: null; result: null }
    'settings/select-language': { args: string; result: null }
    'settings/themes': { args: null; result: Themes }
    'settings/select-theme': { args: string; result: null }
    'settings/export-theme': { args: ExportTheme; result: null }
  }
}
