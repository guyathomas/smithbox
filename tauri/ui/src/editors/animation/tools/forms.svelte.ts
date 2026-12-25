/** What is typed and picked in the tools, which stays while no panel shows it. */
import { SvelteSet } from 'svelte/reactivity'
import type {
  FbxFile,
  FbxHandedness,
  FbxMissingBones,
  FbxReport,
  FbxRootMotion,
} from '../../../bindings/ed-animation/fbx'
import type { KeyEase } from '../../../bindings/ed-animation/keying'
import type {
  RetargetCharacter,
  RetargetCharacters,
  RetargetExisting,
  RetargetPreset,
  RetargetSource,
} from '../../../bindings/ed-animation/retarget'
import { Job } from '$lib/shell'
import type { FrameRange } from '../ui/shared.svelte'

export class ConstraintForm {
  range = $state<FrameRange>({ first: 0, last: 0 })
  blend = $state(3)
  follow = $state<number>()
  reference = $state(0)
  keepRotation = $state(true)
  /** None for a point. */
  target = $state<number>()
  offset = $state<[number, number, number]>([0, 0, 0])
  private clip?: number
  private seen?: FrameRange

  /** The range is that of the timeline, if one is picked there. */
  show(clip: number, last: number, picked: FrameRange | undefined) {
    const isOther = clip !== this.clip
    if (isOther) [this.range, this.reference] = [{ first: 0, last }, 0]
    if (picked && picked.last <= last && (isOther || picked !== this.seen)) {
      ;[this.range, this.reference] = [{ ...picked }, picked.first]
    }
    ;[this.clip, this.seen] = [clip, picked]
    this.range = { first: Math.min(this.range.first, last), last: Math.min(this.range.last, last) }
    this.reference = Math.min(this.reference, last)
  }
}

export class RootForm {
  ground = $state(1)
  vertical = $state(1)
  turn = $state(1)
  /** The bone that root motion is taken from. */
  bone = $state<number>()
  withTurn = $state(true)
  withVertical = $state(false)
  forward = $state(1)
  sideways = $state(0)
  upward = $state(0)
  angle = $state(0)
  ease = $state<KeyEase>('Linear')
  private clip?: number

  show(clip: number) {
    if (clip !== this.clip) this.unscale()
    this.clip = clip
  }

  unscale() {
    ;[this.ground, this.vertical, this.turn] = [1, 1, 1]
  }
}

export class BatchForm {
  speed = $state(1)
  ground = $state(1)
  vertical = $state(1)
  turn = $state(1)
  frame = $state(0)
  layer = $state('')
  weightLayer = $state('')
  weight = $state(1)
  readonly job = new Job<unknown>()
}

export class PoseForm {
  search = $state.raw({ text: '', exact: false })
  /** Its place in the file. */
  selected = $state<number>()
  name = $state('')
  blend = $state(1)
  selectedOnly = $state(false)
}

export class TransitionForm {
  /** The clip that plays before. */
  before = $state.raw<{ id: number; name: string }>()
  frames = $state(30)
  blend = $state(5)
  /** Whether the clock plays it. */
  isOn = $state(false)
}

export class RetargetForm {
  source = $state.raw<RetargetSource>({ kind: 'Current' })
  /** The name of the source. */
  name = $state('')
  characters = $state.raw<RetargetCharacters>()
  character = $state.raw<RetargetCharacter>()
  preset = $state.raw<RetargetPreset>()
  /** The pair of skeletons that the preset is for. */
  presetOf = $state('')
  template = $state<number>()
  readonly picked = new SvelteSet<number>()
  into = $state<'Clip' | 'SourceId'>('Clip')
  existing = $state<RetargetExisting>('Replace')
  bones = $state('')
  unmatched = $state(false)
  clips = $state('')
  readonly opening = new Job<unknown>()
  readonly reading = new Job<unknown>()
  readonly running = new Job<unknown>()

  drop() {
    ;[this.character, this.preset, this.presetOf] = [undefined, undefined, '']
    this.picked.clear()
  }
}

export class FbxForm {
  handedness = $state<FbxHandedness>('FlipZ')
  /** Whether root motion is written, if there is some. */
  withMotion = $state(true)
  withMesh = $state(false)
  /** Whether the clips that are picked together become takes of one file. */
  oneFile = $state(true)
  /** The file to import from. */
  file = $state.raw<FbxFile>()
  take = $state('')
  retarget = $state(false)
  motion = $state<FbxRootMotion>('Keep')
  node = $state<string>()
  bone = $state<string>()
  missing = $state<FbxMissingBones>('KeepClip')
  /** The name of a new clip. */
  name = $state('')
  /** The bone map for the skeleton of the file. */
  preset = $state.raw<RetargetPreset>()
  presetOf = $state('')
  bones = $state('')
  unmatched = $state(false)
  /** What was done last. */
  report = $state.raw<FbxReport>()
  readonly job = new Job<unknown>()
  private clip?: number

  show(clip: number, name: string) {
    if (clip !== this.clip) this.name = name
    this.clip = clip
  }

  /** Takes over what fits a file that was opened. */
  open(file: FbxFile) {
    ;[this.file, this.take, this.retarget] = [file, file.take, file.retarget]
    ;[this.motion, this.node, this.report] = [file.rootMotion, file.rootNodes[0], undefined]
  }
}

export class ToolForms {
  readonly constraint = new ConstraintForm()
  readonly root = new RootForm()
  readonly batch = new BatchForm()
  readonly pose = new PoseForm()
  readonly transition = new TransitionForm()
  readonly retarget = new RetargetForm()
  readonly fbx = new FbxForm()
}
