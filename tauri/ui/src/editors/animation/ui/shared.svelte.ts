import { untrack } from 'svelte'
import { onEvent, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import { choose, t, type Outdated } from '$lib/kit'
import { Job, report, saveWith, settingsOf } from '$lib/shell'
import type { AnimatedKind, AnimationState, WantedAnimations } from '../../../bindings/ed-animation/bank'
import type { AnimationClipDetails, AnimationClipsState, ClipOperation } from '../../../bindings/ed-animation/page'
import type { SaveReport } from '../../../bindings/contract'

export const run = (done: Promise<unknown>) => void done.catch(report)

export const settingKeys = [
  'Interface_AnimationEditor_Characters_Display_Aliases',
  'Interface_AnimationEditor_Characters_Truncate_Aliases',
  'Interface_AnimationEditor_Clips_Display_Aliases',
  'Interface_AnimationEditor_Clips_Truncate_Aliases',
  'Interface_AnimationEditor_Clips_Used_Only',
  'Interface_AnimationEditor_Clips_Group_By_Category',
] as const
export const useSettings = () => settingsOf(settingKeys)
export type AnimationSettings = ReturnType<typeof useSettings>

const isOf = (event: Event, project: number) =>
  event.kind === 'view-changed' && event.project === project && event.editor === 'animation'

/** What the panels show beside their lists. Without a document they are about any. */
export const panelOutdated =
  (project: number, doc?: () => number | undefined) =>
  (event: Event): boolean => {
    if (isOf(event, project) || event.kind === 'settings-changed' || event.kind === 'locale-changed') return true
    if (event.kind === 'files-changed') return event.project === project
    const of = doc?.()
    return event.kind === 'doc-changed' && event.project === project && (of === undefined || event.docs.includes(of))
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
  /** The frame at the playhead. */
  frame = $state(0)
  /** What is picked in the timeline. */
  range = $state.raw<FrameRange>()
  /** The bones that are worked on, the one that was selected last first. The root motion is -2. */
  bones = $state.raw<number[]>([])
  private isAsking = false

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
      else [this.range, this.bones, this.frame] = [undefined, [], 0]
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

  return {
    api,
    shared,
    state,
    clips,
    operate,
    get open() {
      return state.value?.open ?? undefined
    },
    get selected() {
      return clips.value?.selected ?? undefined
    },
    /** For the other answers of a panel. */
    outdated: panelOutdated(api.id, doc),
    listOutdated: listOutdated(api.id),
  }
}
export type Animations = ReturnType<typeof useAnimations>
