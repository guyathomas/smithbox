// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * What aliases are for: `ProjectAliasType`. The names are those of the files.
 */
export type AliasType = "Assets" | "Characters" | "Cutscenes" | "EventFlags" | "Gparams" | "MapPieces" | "MapNames" | "Movies" | "Particles" | "Parts" | "Sounds" | "TalkScripts" | "TimeActs" | "Animations" | "Events" | "EsdFiles" | "EsdMachines";

/**
 * The values to pick from, as far as they were asked for.
 */
export type Choices = { choices: Array<PickChoice>, 
/**
 * Of all that the search finds.
 */
count: number, };

/**
 * A search while the user types it.
 */
export type ChoicesOf = { link: Link, search: string, 
/**
 * The box beside the search. A search for rows doesn't have it.
 */
exact: boolean, 
/**
 * The first one that is wanted, and how many.
 */
first: number, count: number, };

/**
 * What the value of a field is.
 */
export type Link = { "kind": "Param", params: Array<ParamLink>, } | { "kind": "Effect" } | { "kind": "Sound", letter: string | null, } | { "kind": "TalkScript", map: string | null, } | { "kind": "MapGimmick" } | { "kind": "Alias", aliases: AliasType, } | { "kind": "Animation", character: string | null, isShort: boolean, } | { "kind": "Enum", name: string, };

/**
 * `ParamRef`, with its condition already looked at.
 */
export type ParamLink = { param: string, 
/**
 * The row has the id of the value and this.
 */
offset: number, 
/**
 * False when the condition doesn't hold. It is still named, and its rows can be picked.
 */
active: boolean, };

/**
 * A value to pick.
 */
export type PickChoice = { 
/**
 * What the edit sends.
 */
value: string, label: string, 
/**
 * The tooltip. Often empty.
 */
help: string, };

export type SearchOf = { link: Link, id: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'references/choices': 'query',
  'references/search': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'references/choices': { args: ChoicesOf; result: Choices }
  }
  interface ProjectTasks {
    'references/search': { args: SearchOf; result: string | null }
  }
}
