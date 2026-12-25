// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { TimelineBar, TimelineDrag, TimelineEdit, TimelineEmpty, TimelineId, TimelineMark, TimelinePicked, TimelineRow, TimelineShape, TimelineSpan, TimelineTone } from '../contract'

export type AnimationBoneAt = { clip: number, frame: number, };

/**
 * The keys of the main bone, and what can be done with those of all selected ones.
 */
export type AnimationBoneKeys = { 
/**
 * Another one after each step.
 */
version: number, clip: number, frames: number, 
/**
 * In seconds.
 */
frameDuration: number, name: string, 
/**
 * Null when the clip doesn't move the bone.
 */
keys: Array<BoneKey> | null, 
/**
 * It is the root motion, and the clip has none yet.
 */
noRootMotion: boolean, 
/**
 * The active layer, if there are others.
 */
layer: string | null, 
/**
 * The name of the active layer, which does nothing to the bone.
 */
weightless: string | null, 
/**
 * Of the keys that have none of their own.
 */
ease: KeyEase, 
/**
 * How many bones are keyed together.
 */
count: number, canClear: boolean, mirror: MirrorKeys, 
/**
 * Whether any bone of the clip has keys.
 */
hasOffsets: boolean, copied: CopiedOffsets | null, 
/**
 * The bones of the limb that ends with this one.
 */
limb: [string, string, string] | null, };

/**
 * The offset of the main bone in a frame, as [`KeyEdit::Set`](super::KeyEdit::Set) takes it.
 */
export type AnimationBoneOffset = { turn: [number, number, number], move: [number, number, number], 
/**
 * Whether there are keys on both sides of the frame.
 */
canTween: boolean, };

/**
 * The curves of the bone that is worked on.
 */
export type AnimationCurves = { name: string, 
/**
 * Which only turns about the axis that points up.
 */
root: boolean, 
/**
 * Turns about X, Y and Z in degrees and moves along them, each with a value for every frame.
 */
values: Array<Array<number>>, 
/**
 * Those of the active layer.
 */
keys: Array<CurveKey>, 
/**
 * Of the keys that have none of their own.
 */
ease: KeyEase, 
/**
 * The active layer doesn't move the bone, so its keys can't be dragged.
 */
weightless: boolean, };

/**
 * The keys that are selected.
 */
export type AnimationKeySelection = { count: number, 
/**
 * What they have in common: null when they differ or there are none.
 */
ease: SharedKeyEase | null, 
/**
 * That of the clip.
 */
default: KeyEase, };

export type AnimationTimeline = { clip: number, frames: number, 
/**
 * In seconds.
 */
frameDuration: number, rows: Array<TimelineRow>, 
/**
 * The bone of each row with keys. Null for the first two, which aren't about one bone. The rows after these have events.
 */
bones: Array<number | null>, marks: Array<TimelineMark>, 
/**
 * What each mark stands for, as a text.
 */
markNames: Array<string>, bars: Array<TimelineBar>, 
/**
 * What there is to say about each bar.
 */
barTips: Array<string>, 
/**
 * The frames with keys of the main bone.
 */
keyFrames: Array<number>, 
/**
 * The name of the active layer, if there are others.
 */
layer: string | null, selection: AnimationKeySelection, 
/**
 * Whether keys were copied.
 */
canPaste: boolean, 
/**
 * Why there are no events, or where they are from.
 */
events: string | null, };

export type BoneKey = { frame: number, 
/**
 * In degrees, about any axis.
 */
turn: number, move: number, ease: KeyEase | null, };

export type BoneSet = { name: string, 
/**
 * Those that the skeleton has, by their places in it.
 */
bones: Array<number>, 
/**
 * All of them.
 */
names: Array<string>, };

export type BoneSetEdit = { "kind": "Add", name: string, } | { "kind": "Update", set: number, } | { "kind": "Rename", set: number, name: string, } | { "kind": "Remove", set: number, } | { "kind": "Reset" };

export type CopiedOffsets = { from: string, frame: number, count: number, 
/**
 * The first of them.
 */
bones: Array<string>, };

export type CopyOffsets = { clip: number, frame: number, 
/**
 * Those of all bones with keys and of the root motion, and not only of the selected bones.
 */
pose: boolean, };

export type CurveKey = { frame: number, 
/**
 * Null for that of the clip.
 */
ease: KeyEase | null, };

/**
 * Where a curve should go through at a key.
 */
export type CurvePoint = { frame: number, 
/**
 * 0 to 2 for turns, 3 to 5 for moves.
 */
channel: number, value: number, 
/**
 * As in the question for the curves.
 */
offset: boolean, };

export type EditAnimationKeys = { clip: number, edit: KeyEdit, };

export type FindContacts = { clip: number, 
/**
 * Above the lowest place, in metres.
 */
height: number, 
/**
 * In metres a second.
 */
speed: number, minFrames: number, };

export type HideAnimationBones = { 
/**
 * Null for all.
 */
bone: number | null, 
/**
 * Also those under it.
 */
below: boolean, hidden: boolean, };

/**
 * How the offset goes from the key before into a key.
 */
export type KeyEase = "Linear" | "Smooth" | "Hold";

/**
 * A change of the active layer's keys. Where it doesn't say which, it is for the bones that are worked on, or only the main one of
 * them when it is about one key.
 */
export type KeyEdit = { "kind": "Set", frame: number, 
/**
 * In degrees about X, then Y, then Z of the parent. The root motion turns by the second one about the axis that points up.
 */
turn: [number, number, number], move: [number, number, number], } | { "kind": "Zero", frame: number, } | { "kind": "Clear" } | { "kind": "Tween", frame: number, percent: number, } | { "kind": "DefaultEase", ease: KeyEase, } | { "kind": "KeyEase", frame: number, ease: KeyEase | null, } | { "kind": "DeleteKey", frame: number, } | { "kind": "Mirror" } | { "kind": "PasteOffsets", frame: number, } | { "kind": "Plant", ranges: Array<[number, number]>, blend: number, keepTurn: boolean, } | { "kind": "Drag", drag: TimelineDrag, } | { "kind": "DeleteSelected" } | { "kind": "EaseSelected", ease: KeyEase | null, } | { "kind": "Paste", frame: number, } | { "kind": "Curve" } & CurvePoint;

export type MirrorKeys = { 
/**
 * How many bones it is for.
 */
count: number, 
/**
 * The bone of the other side from the main one.
 */
pair: string | null, };

export type OfAnimationClip = { clip: number, };

export type OfAnimationTimeline = { clip: number, 
/**
 * With a row for each bone that has keys.
 */
boneRows: boolean, events: boolean, };

export type OfCurves = { clip: number, 
/**
 * What the keys of the active layer say, and not the motion as it plays.
 */
offset: boolean, };

export type OpenAnimationBone = { bone: number, open: boolean, };

export type PickAnimationKeys = { clip: number, 
/**
 * As it is shown, for the rows of a box.
 */
boneRows: boolean, pick: TimelinePicked, };

export type SelectAnimationBone = { 
/**
 * Its place in the skeleton. -2 is the root motion and -1 is none.
 */
bone: number, 
/**
 * To those that are selected, or out of them.
 */
add: boolean, };

/**
 * Of the main bone.
 */
export type SelectAnimationKey = { clip: number, frame: number, };

export type SelectBoneSet = { 
/**
 * Its place in the list.
 */
set: number, 
/**
 * To the bones that are selected.
 */
add: boolean, };

export type SharedKeyEase = { 
/**
 * Null for that of the clip.
 */
own: KeyEase | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/bones/selected': 'query',
  'animation/bones/hidden': 'query',
  'animation/bones/select': 'edit',
  'animation/bones/open': 'edit',
  'animation/bones/hide': 'edit',
  'animation/keys/copy': 'edit',
  'animation/offsets/copy': 'edit',
  'animation/curves': 'query',
  'animation/keys/edit': 'edit',
  'animation/keys/live': 'edit',
  'animation/bone-sets': 'query',
  'animation/bone-sets/select': 'edit',
  'animation/bone-sets/edit': 'edit',
  'animation/bones/keys': 'task',
  'animation/bones/at': 'query',
  'animation/bones/contacts': 'task',
  'animation/timeline': 'task',
  'animation/timeline/pick': 'edit',
  'animation/timeline/select-all': 'edit',
  'animation/timeline/select-key': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'animation/bones/selected': { args: null; result: Array<number> }
    'animation/bones/hidden': { args: null; result: Array<number> }
    'animation/bones/select': { args: SelectAnimationBone; result: null }
    'animation/bones/open': { args: OpenAnimationBone; result: null }
    'animation/bones/hide': { args: HideAnimationBones; result: null }
    'animation/keys/copy': { args: OfAnimationClip; result: null }
    'animation/offsets/copy': { args: CopyOffsets; result: null }
    'animation/curves': { args: OfCurves; result: AnimationCurves | null }
    'animation/keys/edit': { args: EditAnimationKeys; result: null }
    'animation/keys/live': { args: EditAnimationKeys; result: null }
    'animation/bone-sets': { args: null; result: Array<BoneSet> }
    'animation/bone-sets/select': { args: SelectBoneSet; result: null }
    'animation/bone-sets/edit': { args: BoneSetEdit; result: null }
    'animation/bones/at': { args: AnimationBoneAt; result: AnimationBoneOffset | null }
    'animation/timeline/pick': { args: PickAnimationKeys; result: null }
    'animation/timeline/select-all': { args: OfAnimationClip; result: null }
    'animation/timeline/select-key': { args: SelectAnimationKey; result: null }
  }
  interface ProjectTasks {
    'animation/bones/keys': { args: OfAnimationClip; result: AnimationBoneKeys | null }
    'animation/bones/contacts': { args: FindContacts; result: Array<[number, number]> }
    'animation/timeline': { args: OfAnimationTimeline; result: AnimationTimeline }
  }
}
