import { untrack } from 'svelte'
import { onEvent, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import { choose, t, type Outdated } from '$lib/kit'
import { Job, report, saveWith, settingsOf } from '$lib/shell'
import type { AnimatedKind, AnimationState, WantedAnimations } from '../../../bindings/ed-animation/bank'
import type { AnimationClipDetails, AnimationClipsState, ClipOperation } from '../../../bindings/ed-animation/page'
import type { SaveReport } from '../../../bindings/contract'
import type { AnimationTransition } from '../../../bindings/ed-animation/tools'
import { ToolForms } from '../tools/forms.svelte'
import type { AnimationPicture } from '../../../bindings/ed-animation/viewport'
import { Clock } from './player.svelte'

export const run = (done: Promise<unknown>) => void done.catch(report)

export const settingKeys = [
  'Interface_AnimationEditor_Characters_Display_Aliases',
  'Interface_AnimationEditor_Characters_Truncate_Aliases',
  'Interface_AnimationEditor_Clips_Display_Aliases',
  'Interface_AnimationEditor_Clips_Truncate_Aliases',
  'Interface_AnimationEditor_Clips_Used_Only',
  'Interface_AnimationEditor_Clips_Group_By_Category',
  'Interface_AnimationEditor_Timeline_Events',
  'Interface_AnimationEditor_Timeline_Bone_Rows',
  'Interface_AnimationEditor_Timeline_Curves',
  'Interface_AnimationEditor_Curves_Offset',
  'Interface_AnimationEditor_Curves_Channels',
] as const
export const useSettings = () => settingsOf(settingKeys)
export type AnimationSettings = ReturnType<typeof useSettings>

/** The view of the events about the clips is 0, and that of the bones and keys that are worked on is 1. */
const isOf = (event: Event, project: number, last = 0) =>
  event.kind === 'view-changed' && event.project === project && event.editor === 'animation' && event.view <= last

/** What the panels show beside their lists. Without a document they are about any. */
export const panelOutdated =
  (project: number, doc?: () => number | undefined) =>
  (event: Event): boolean => {
    if (isOf(event, project) || event.kind === 'settings-changed' || event.kind === 'locale-changed') return true
    if (event.kind === 'files-changed') return event.project === project
    const of = doc?.()
    return event.kind === 'doc-changed' && event.project === project && (of === undefined || event.docs.includes(of))
  }

/** The same for what is shown of bones and keys. */
export const keysOutdated =
  (project: number, doc: () => number | undefined) =>
  (event: Event): boolean =>
    isOf(event, project, 1) || panelOutdated(project, doc)(event)

export const treeOutdated =
  (project: number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    // Another clip has another skeleton only with another model, but bones are searched and folded
    if (event.kind === 'view-changed' && isOf(event, project, 1)) return event.change === 'Selection' ? 'rows' : 'list'
    if (event.kind === 'locale-changed') return 'rows'
    const isEdit = event.kind === 'doc-changed' && event.project === project
    return isEdit && event.docs.some((doc) => docs.includes(doc)) ? 'rows' : undefined
  }

export const listOutdated =
  (project: number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project)) return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    if (event.kind === 'locale-changed') return 'rows'
    // The marks of what is unsaved
    if (event.kind === 'files-changed' && event.project === project) return 'rows'
    const isEdit = event.kind === 'doc-changed' && event.project === project
    return isEdit && event.docs.some((doc) => docs.includes(doc)) ? 'list' : undefined
  }

/** Frames, both of them in it. */
export interface FrameRange {
  first: number
  last: number
}

const short = (value: number, digits: number) => String(Number(value.toFixed(digits)))
export { short }

/** What is typed in the Clip tool. It begins again with another clip, and after each step. */
export class ClipForm {
  trim = $state<FrameRange>({ first: 0, last: 0 })
  /** Of the whole clip. The speed follows from it. */
  frames = $state(0)
  blend = $state(5)
  with = $state.raw<{ id: number; name: string }>()
  range = $state<FrameRange>({ first: 0, last: 0 })
  /** Of the range. */
  length = $state(1)
  hold = $state(5)
  radius = $state(3)
  selectedOnly = $state(true)
  root = $state(false)
  name = $state('')
  nameProblem = $state<string>()
  /** The clip that something was just sent to the Time Act Editor for. */
  retimeSent = $state<number>()
  entrySent = $state<number>()
  readonly job = new Job<unknown>()
  /** What it was last filled in for. */
  private of = ''

  show(clip: { id: number; name: string }, details: AnimationClipDetails, picked: FrameRange | undefined) {
    const of = `${clip.id}/${clip.name}/${details.version}`
    if (of === this.of) return
    this.of = of
    const last = details.frames - 1
    this.trim = { first: 0, last }
    this.frames = details.frames
    ;[this.with, this.name, this.nameProblem] = [undefined, clip.name, undefined]
    this.setRange(picked && picked.last <= last ? picked : { first: 0, last })
  }

  setRange(range: FrameRange) {
    this.range = { ...range }
    this.length = Math.max(range.last - range.first, 1)
  }
}

/** An offset that is typed, for a bone in a frame of a clip. */
export interface TypedOffset {
  of: string
  version: number
  turn: [number, number, number]
  move: [number, number, number]
}

/** What is typed in the Bones tool. */
export class BoneForm {
  offset = $state.raw<TypedOffset>()
  tween = $state(50)
  plant = $state<FrameRange>({ first: 0, last: 0 })
  blend = $state(3)
  reach = $state(false)
  keepEnd = $state(true)
  keepTurn = $state(true)
  height = $state(0.05)
  speed = $state(0.3)
  minFrames = $state(4)
  /** The contacts that were found, and for which bone and version of the clip. */
  found = $state.raw<{ ranges: [number, number][]; of: string; version: number }>()
  /** The event that was last sent to the Time Act Editor, until its files are read again. */
  gravitySent = $state<string>()
  readonly job = new Job<unknown>()
}

/** What a project keeps while no panel shows it. */
export class Shared {
  tab = $state<AnimatedKind>('Character')
  /** What was last opened, or tried. */
  name = $state('')
  failure = $state<string>()
  /** The model whose kind decided the tab. */
  shown?: string
  readonly opening = new Job<unknown>()
  readonly scan = new Job<unknown>()
  readonly exporting = new Job<unknown>()
  readonly clip = new ClipForm()
  viewport = $state.raw<{ id: number; picture: AnimationPicture | undefined }>()
  readonly clock = new Clock()
  /** What is picked in the timeline. */
  range = $state.raw<FrameRange>()
  readonly bones = new BoneForm()
  readonly tools = new ToolForms()
  private isAsking = false

  /** The frame at the playhead. */
  get frame() {
    return this.clock.frame
  }

  /** Opens what a click or a link asks for. The user decides what becomes of unsaved work. */
  async open(api: ProjectApi, state: AnimationState, { name, clip }: WantedAnimations) {
    if (this.isAsking || this.opening.running) return
    this.isAsking = true
    try {
      const answer = state.open?.unsaved ? await askAboutWork(api, state.open.name, name) : 'none'
      if (!answer) return
      const args = { name, kind: null, discard: answer === 'discard', clip }
      ;[this.name, this.failure] = [name, undefined]
      const error = await this.opening.run((options) => api.startTask('animation/open', args, options))
      if (error) this.failure = error.message
      else this.range = undefined
    } finally {
      this.isAsking = false
      // Otherwise it would be asked again
      await api.call('animation/wanted/dismiss', { name })
    }
  }
}

/** Undefined when the open model stays. */
async function askAboutWork(api: ProjectApi, open: string, next: string) {
  const answer = await choose({
    title: t('ANIM_Discard_Title'),
    text: t('ANIM_Discard_Text', open, next),
    choices: [
      { id: 'save', label: t('ANIM_Discard_Save') },
      { id: 'discard', label: t('ANIM_Discard_Discard') },
    ],
  })
  if (answer !== 'save') return answer
  await saveAnimations(api)
  const isSaved = !(await api.call('animation/state')).open?.unsaved
  return isSaved ? answer : undefined
}

export const saveAnimations = (api: ProjectApi) =>
  saveWith(
    api.id,
    (): Promise<SaveReport> => api.startTask('files/save', { editor: 'animation', scope: { kind: 'All' } }).done,
  )

const all = new Map<ProjectId, Shared>()
let isWatched = false

export function sharedOf(project: ProjectId): Shared {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...all.keys()]) if (!open.some((project) => project.id === id)) all.delete(id)
    })
  }
  const known = all.get(project) ?? new Shared()
  all.set(project, known)
  return known
}

/** What each panel needs. Call it while the component is made. */
export function useAnimations() {
  const api = useProject()
  const shared = sharedOf(api.id)
  const state = resource(() => api.call('animation/state'), { outdated: panelOutdated(api.id) })
  const doc = () => state.value?.open?.doc
  const clips = resource<AnimationClipsState | null>(() => api.call('animation/clips/state'), {
    outdated: panelOutdated(api.id, doc),
  })

  /** One step for the selected clip. It gives whether that worked. */
  async function operate(operation: ClipOperation) {
    const clip = untrack(() => clips.value?.selected?.id)
    if (clip === undefined) return false
    const error = await shared.clip.job.run((options) =>
      api.startTask('animation/clip/operate', { clip, operation }, options),
    )
    if (error) report(error)
    return !error
  }

  /** What the Transition tool has set up. */
  function transition(): Promise<AnimationTransition | null> {
    const clip = clips.value?.selected?.id
    const { before, frames, blend } = shared.tools.transition
    if (clip === undefined || !before) return Promise.resolve(null)
    return api.startTask('animation/transition', { clip, before: before.id, frames, blend }).done
  }

  return {
    api,
    shared,
    state,
    clips,
    operate,
    transition,
    get open() {
      return state.value?.open ?? undefined
    },
    get selected() {
      return clips.value?.selected ?? undefined
    },
    /** For the other answers of a panel. */
    outdated: panelOutdated(api.id, doc),
    keysOutdated: keysOutdated(api.id, doc),
    treeOutdated: treeOutdated(api.id),
    listOutdated: listOutdated(api.id),
  }
}
export type Animations = ReturnType<typeof useAnimations>
