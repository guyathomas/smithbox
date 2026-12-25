// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * Puts a constraint of the selected bone on a layer of its own.
 */
export type AddAnimationConstraint = { clip: number, 
/**
 * The bone that it was set up for.
 */
bone: number, first: number, last: number, 
/**
 * Over how many frames before and after it comes in and goes.
 */
blend: number, constraint: AnimationConstraint, };

/**
 * Where a bone is to point.
 */
export type AnimationAimTarget = { 
/**
 * Null for a place in the world.
 */
bone: number | null, 
/**
 * From that bone, along its axes, or the place itself.
 */
offset: [number, number, number], };

export type AnimationBatch = { 
/**
 * The names of the clips that are picked together. None when there are less than two.
 */
clips: Array<string>, copied: CopiedOffsets | null, };

export type AnimationBatchEdit = { "kind": "Speed", speed: number, } | { "kind": "RootMotion", ground: number, vertical: number, turn: number, } | { "kind": "Paste", frame: number, 
/**
 * Goes on the layer with this name, which a clip without one gets. Empty for the active one.
 */
layer: string, } | { "kind": "LayerWeight", layer: string, weight: number, };

export type AnimationConstraint = { "kind": "ChildOf", bone: number, reference: number, keepRotation: boolean, } | { "kind": "Aim", target: AnimationAimTarget, };

export type AnimationConstraints = { clip: number, frames: number, 
/**
 * The one that is tied.
 */
bone: number, 
/**
 * All bones of the skeleton.
 */
bones: Array<string>, 
/**
 * The upper and lower bone that bend when it moves. Null when it ends no limb.
 */
limb: [string, string] | null, 
/**
 * The axis that would point at the target, such as `+X`.
 */
axis: string, };

/**
 * The bones that turn and move the most, in degrees and metres.
 */
export type AnimationJump = { turn: number, turned: string | null, move: number, moved: string | null, };

export type AnimationLayer = { name: string, mute: boolean, solo: boolean, 
/**
 * Whether it does anything: it isn't muted, and no other one is solo.
 */
used: boolean, weight: number, keys: number, 
/**
 * Null when it is for all bones.
 */
mask: AnimationLayerMask | null, };

export type AnimationLayerMask = { 
/**
 * How many are in it, with the root motion.
 */
count: number, root: boolean, 
/**
 * The first of them.
 */
names: Array<string>, };

/**
 * The layers in the order that they are put on the clip.
 */
export type AnimationLayers = { clip: number, 
/**
 * Another one after each step.
 */
version: number, layers: Array<AnimationLayer>, active: number, 
/**
 * How many of the selected bones can be in a mask. The root motion is one, too.
 */
selected: number, sets: Array<AnimationSetOfTracks>, };

export type AnimationPose = { 
/**
 * Its place in the file.
 */
pose: number, name: string, 
/**
 * The clip.
 */
from: string, frame: number, count: number, 
/**
 * The first of its bones.
 */
bones: Array<string>, };

/**
 * None of these is a step: undo is for the clips.
 */
export type AnimationPoseEdit = { "kind": "Save", name: string, what: AnimationPoseOf, } | { "kind": "Update", pose: number, clip: number, frame: number, } | { "kind": "Rename", pose: number, name: string, } | { "kind": "Delete", pose: number, } | { "kind": "Copy", pose: number, };

/**
 * The offsets that a pose is made of.
 */
export type AnimationPoseOf = { "kind": "Selected", clip: number, frame: number, } | { "kind": "Keyed", clip: number, frame: number, } | { "kind": "Copied" };

export type AnimationPoses = { 
/**
 * How many there are without the filter.
 */
count: number, poses: Array<AnimationPose>, };

/**
 * All of them put the keys of the root motion into it first.
 */
export type AnimationRootEdit = { "kind": "Scale", ground: number, vertical: number, turn: number, } | { "kind": "Flatten" } | { "kind": "RemoveTurn" } | { "kind": "RemoveAll" } | { "kind": "FromBone", bone: number, vertical: boolean, turn: boolean, } | { "kind": "Path", forward: number, sideways: number, upward: number, turn: number, ease: KeyEase, };

export type AnimationRootMotion = { clip: number, 
/**
 * Another one after each step.
 */
version: number, 
/**
 * The keys of the active layer.
 */
keys: number, 
/**
 * Null when the clip has no root motion.
 */
travel: AnimationTravel | null, 
/**
 * Without root motion, the bones that it can be taken from.
 */
sources: Array<AnimationRootSource>, };

export type AnimationRootSource = { bone: number, name: string, };

/**
 * A set of bones.
 */
export type AnimationSetOfTracks = { name: string, 
/**
 * Those that the clip moves.
 */
count: number, };

export type AnimationTransition = { 
/**
 * Why the two can't be put together. Then there is nothing else.
 */
problem: string | null, 
/**
 * The frame at which the clip starts, and how many both have together.
 */
lead: number, 
/**
 * Over how many frames they go over into each other, which a short clip limits.
 */
blend: number, frames: number, 
/**
 * What the pose would do from one to the other without the blend.
 */
jump: AnimationJump | null, };

/**
 * From the first frame to the last.
 */
export type AnimationTravel = { 
/**
 * In metres.
 */
ground: number, 
/**
 * In metres a second along the ground.
 */
speed: number, up: number, 
/**
 * In degrees.
 */
turn: number, 
/**
 * Whether it goes up or down anywhere on the way.
 */
rises: boolean, turns: boolean, };

export type ApplyAnimationPose = { clip: number, pose: number, frame: number, 
/**
 * How much of it: 0 for what the bones do now, 1 for the pose.
 */
blend: number, 
/**
 * Only for the selected bones.
 */
selected: boolean, };

export type CopiedOffsets = { from: string, frame: number, count: number, 
/**
 * The first of them.
 */
bones: Array<string>, };

export type EditAnimationLayers = { clip: number, edit: LayerEdit, };

export type EditAnimationRootMotion = { clip: number, edit: AnimationRootEdit, };

export type FindAnimationPoses = { filter: string, exact: boolean, };

/**
 * How the offset goes from the key before into a key.
 */
export type KeyEase = "Linear" | "Smooth" | "Hold";

export type LayerEdit = { "kind": "Activate", layer: number, } | { "kind": "Mute", layer: number, on: boolean, } | { "kind": "Solo", layer: number, on: boolean, } | { "kind": "Weight", layer: number, weight: number, } | { "kind": "Add" } | { "kind": "Duplicate", layer: number, } | { "kind": "Remove", layer: number, } | { "kind": "Move", layer: number, to: number, } | { "kind": "Rename", layer: number, name: string, } | { "kind": "Mask", layer: number, change: LayerMaskChange, };

/**
 * What a layer is for.
 */
export type LayerMaskChange = { "kind": "Set" } | { "kind": "Add" } | { "kind": "Remove" } | { "kind": "FromSet", set: number, } | { "kind": "Root", on: boolean, } | { "kind": "Clear" };

export type OfAnimationClip = { clip: number, };

export type OfAnimationConstraint = { clip: number, 
/**
 * The first frame.
 */
frame: number, target: AnimationAimTarget, };

export type OfAnimationTransition = { clip: number, 
/**
 * The clip that plays before it.
 */
before: number, 
/**
 * How many frames of its end.
 */
frames: number, 
/**
 * Over how many frames they go over into each other.
 */
blend: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/batch': 'query',
  'animation/batch/edit': 'task',
  'animation/constraints': 'task',
  'animation/constraints/add': 'edit',
  'animation/layers': 'task',
  'animation/layers/edit': 'edit',
  'animation/layers/live': 'edit',
  'animation/poses': 'query',
  'animation/poses/edit': 'edit',
  'animation/poses/apply': 'edit',
  'animation/root-motion': 'task',
  'animation/root-motion/edit': 'edit',
  'animation/transition': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'animation/batch': { args: null; result: AnimationBatch }
    'animation/constraints/add': { args: AddAnimationConstraint; result: null }
    'animation/layers/edit': { args: EditAnimationLayers; result: null }
    'animation/layers/live': { args: EditAnimationLayers; result: null }
    'animation/poses': { args: FindAnimationPoses; result: AnimationPoses }
    'animation/poses/edit': { args: AnimationPoseEdit; result: null }
    'animation/poses/apply': { args: ApplyAnimationPose; result: null }
    'animation/root-motion/edit': { args: EditAnimationRootMotion; result: null }
  }
  interface ProjectTasks {
    'animation/batch/edit': { args: AnimationBatchEdit; result: null }
    'animation/constraints': { args: OfAnimationConstraint; result: AnimationConstraints | null }
    'animation/layers': { args: OfAnimationClip; result: AnimationLayers }
    'animation/root-motion': { args: OfAnimationClip; result: AnimationRootMotion }
    'animation/transition': { args: OfAnimationTransition; result: AnimationTransition }
  }
}
