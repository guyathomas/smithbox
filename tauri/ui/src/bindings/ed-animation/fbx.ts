// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ExportFbx = { clips: Array<number>, to: FbxExportTo, handedness: FbxHandedness, 
/**
 * Writes root motion, on a node above the skeleton.
 */
rootMotion: boolean, 
/**
 * Writes the model of the character, too.
 */
mesh: boolean, };

export type FbxExportTo = { "kind": "File", path: string, } | { "kind": "Folder", path: string, };

/**
 * An open file, and how it would be imported.
 */
export type FbxFile = { path: string, name: string, models: number, frameRate: string, 
/**
 * Which axes are up and to the front.
 */
axes: string, takes: Array<string>, 
/**
 * The nodes that can be read as root motion. The first is the most likely one.
 */
rootNodes: Array<string>, 
/**
 * The take with the name of the clip, or the first.
 */
take: string, rootMotion: FbxRootMotion, 
/**
 * Fewer than half of the clip's bones are in the file.
 */
retarget: boolean, };

/**
 * How the space of the game is mirrored.
 */
export type FbxHandedness = "FlipZ" | "FlipX";

export type FbxImportInto = { "kind": "Clip" } | { "kind": "New", name: string, } | { "kind": "AllTakes" };

/**
 * How a take is imported.
 */
export type FbxImportSettings = { take: string, handedness: FbxHandedness, rootMotion: FbxRootMotion, 
/**
 * For root motion from a node.
 */
rootNode: string | null, 
/**
 * For root motion from a bone.
 */
rootBone: string | null, missingBones: FbxMissingBones, 
/**
 * The file has another skeleton, whose bones are matched to those of the character.
 */
retarget: boolean, };

export type FbxImportedFrom = { file: string, path: string, take: string, };

/**
 * What the bones do that aren't in the file.
 */
export type FbxMissingBones = "KeepClip" | "RestPose";

export type FbxOfClip = { clip: number, rootMotion: boolean, 
/**
 * The bones that root motion can be taken from.
 */
rootBones: Array<string>, 
/**
 * The file that it was imported from.
 */
importedFrom: FbxImportedFrom | null, };

/**
 * What was done, in words.
 */
export type FbxReport = { text: string, 
/**
 * Not everything was.
 */
warns: boolean, };

/**
 * Where the root motion comes from.
 */
export type FbxRootMotion = "FromNode" | "FromBone" | "Keep" | "None";

/**
 * What a take has for a clip.
 */
export type FbxTake = { 
/**
 * How many bones of the clip are in the file.
 */
matched: number, tracks: number, 
/**
 * The file's own skeleton, for its preset.
 */
joints: Array<string>, 
/**
 * Its rest pose is the bind pose of the file.
 */
hasBindPose: boolean, };

export type ImportFbx = { clip: number, how: FbxImportSettings, 
/**
 * For another skeleton.
 */
preset: RetargetPreset | null, into: FbxImportInto, };

export type OfAnimationClip = { clip: number, };

/**
 * What becomes of the bones when a take is retargeted with a preset.
 */
export type OfFbxMap = { clip: number, how: FbxImportSettings, preset: RetargetPreset, };

export type OfFbxTake = { 
/**
 * The clip that it is to be imported into.
 */
clip: number, how: FbxImportSettings, };

export type OpenFbx = { path: string, 
/**
 * The clip that something is to be imported into, for the suggestions.
 */
clip: number, handedness: FbxHandedness, };

export type RetargetBone = { name: string, 
/**
 * How many bones are above it.
 */
depth: number, 
/**
 * Its pair, by its place in the source's skeleton.
 */
source: number | null, kind: RetargetMatch, };

export type RetargetMap = { 
/**
 * The bones of the open character.
 */
bones: Array<RetargetBone>, 
/**
 * The scale that fits the skeletons.
 */
scale: number, template: RetargetTemplate | null, };

/**
 * How a bone got its pair.
 */
export type RetargetMatch = "None" | "Exact" | "Name" | "Mirror" | "Manual";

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

export type RetargetTemplate = { tracks: number, 
/**
 * The bones that carry all others.
 */
masters: Array<string>, 
/**
 * Those with a pair that the template has no track for.
 */
untracked: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/fbx/export': 'task',
  'animation/fbx/clip': 'task',
  'animation/fbx/open': 'task',
  'animation/fbx/take': 'task',
  'animation/fbx/map': 'task',
  'animation/fbx/import': 'task',
  'animation/fbx/reimport': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'animation/fbx/export': { args: ExportFbx; result: FbxReport }
    'animation/fbx/clip': { args: OfAnimationClip; result: FbxOfClip }
    'animation/fbx/open': { args: OpenFbx; result: FbxFile }
    'animation/fbx/take': { args: OfFbxTake; result: FbxTake }
    'animation/fbx/map': { args: OfFbxMap; result: RetargetMap | null }
    'animation/fbx/import': { args: ImportFbx; result: FbxReport }
    'animation/fbx/reimport': { args: OfAnimationClip; result: FbxReport }
  }
}
