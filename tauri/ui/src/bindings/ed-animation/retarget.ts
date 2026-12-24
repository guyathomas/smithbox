// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type NamedAnimation = { id: string, 
/**
 * The alias, if there is one.
 */
name: string | null, };

/**
 * A pair of skeletons, of which the target is the open character's.
 */
export type OfRetargetPreset = { "kind": "Character", game: ProjectType, set: string, } | { "kind": "File", joints: Array<string>, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

export type RetargetCharacter = { name: string, 
/**
 * The character whose animations it plays.
 */
set: string, bones: Array<string>, clips: Array<RetargetClip>, };

export type RetargetCharacterName = { name: string, };

/**
 * The characters of an open source.
 */
export type RetargetCharacters = { game: ProjectType, characters: Array<NamedAnimation>, };

export type RetargetClip = { id: number, name: string, alias: string | null, 
/**
 * The name of the same animation in this project's game. Null if the game can't have it.
 */
target: string | null, };

/**
 * What was set by hand for a pair of skeletons, so that a set of clips can be retargeted in several goes. It is kept in
 * `.smithbox/Animations/Retarget/`, and the C# program uses the same files.
 */
export type RetargetPreset = { 
/**
 * The bones of the source by those of the target. Empty for a bone that is to have no pair.
 */
bones: Record<string, string>, 
/**
 * Null for the one that fits the skeletons.
 */
scale: number | null, rootMotion: boolean, 
/**
 * Moves the bones that carry all others, in model space.
 */
masterOffset: [number, number, number], 
/**
 * Puts them at the height of the reference pose in the first frame of each clip.
 */
levelFirstFrame: boolean, };

export type RetargetSource = { "kind": "Current" } | { "kind": "Project", guid: string, } | { "kind": "Game", game: ProjectType, };

export type RetargetSourceProject = { guid: string, name: string, game: ProjectType, };

/**
 * Where clips can be taken from, beside the project itself.
 */
export type RetargetSources = { projects: Array<RetargetSourceProject>, games: Array<ProjectType>, };

export type SaveRetargetPreset = { of: OfRetargetPreset, preset: RetargetPreset, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/retarget/sources': 'task',
  'animation/retarget/open': 'task',
  'animation/retarget/character': 'task',
  'animation/retarget/preset': 'task',
  'animation/retarget/preset/save': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'animation/retarget/sources': { args: null; result: RetargetSources }
    'animation/retarget/open': { args: RetargetSource; result: RetargetCharacters }
    'animation/retarget/character': { args: RetargetCharacterName; result: RetargetCharacter }
    'animation/retarget/preset': { args: OfRetargetPreset; result: RetargetPreset }
    'animation/retarget/preset/save': { args: SaveRetargetPreset; result: null }
  }
}
