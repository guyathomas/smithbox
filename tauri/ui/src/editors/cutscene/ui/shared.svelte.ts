import { untrack } from 'svelte'
import { onEvent, platform, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { report, useView } from '$lib/shell'
import type { CutscenePanel } from '../../../bindings/ed-cutscene/ui'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'cutscene' &&
  event.view === view &&
  event.change !== 'Closed'

const isEdit = (event: Event, project: number, docs: number[] | undefined) =>
  event.kind === 'doc-changed' && event.project === project && (!docs || event.docs.some((doc) => docs.includes(doc)))

/** What the panels show beside their lists. Until a cutscene is shown any document counts. */
export const panelOutdated =
  (project: number, view: () => number) =>
  (event: Event, value: { docs: number[] } | null | undefined): boolean =>
    isOf(event, project, view()) ||
    event.kind === 'locale-changed' ||
    event.kind === 'settings-changed' ||
    (event.kind === 'files-changed' && event.project === project) ||
    isEdit(event, project, value?.docs)

export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view())) {
      return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    }
    if (event.kind === 'locale-changed' || isEdit(event, project, docs)) return 'list'
    // The marks of what is unsaved
    return event.kind === 'files-changed' && event.project === project ? 'rows' : undefined
  }

/** The clock of the cut that a view shows, in frames. The native clock follows this playhead between seeks. */
export class Clock {
  at = $state(0)
  playing = $state(false)
  /** The last frame. */
  last = $state(0)
  framerate = $state(30)
  /** What it was last for. */
  doc = $state<number>()
  cut = $state<number | null>(null)

  /** Another cut begins at its start, and plays on if the last one did. */
  show = ({ id, frames, framerate }: { id: number; frames: number; framerate: number }, doc?: number) => {
    ;[this.last, this.framerate] = [Math.max(frames - 1, 0), framerate]
    if (doc !== this.doc || id !== this.cut) this.at = 0
    else if (this.at > this.last) this.at = this.last
    this.doc = doc
    this.cut = id
  }

  /** Pauses, as in the C# program. */
  seek = (to: number) => {
    this.playing = false
    this.at = Math.min(Math.max(to, 0), this.last)
  }
  step = (by: number) => this.seek(Math.floor(this.at) + by)
  toggle = () => {
    if (!this.playing && this.at >= this.last) this.at = 0
    this.playing = !this.playing
  }
}

const clocks = new Map<string, Clock>()
let isWatched = false

export function clockOf(project: ProjectId, view: number): Clock {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const key of [...clocks.keys()]) if (!open.some(({ id }) => key.startsWith(`${id}/`))) clocks.delete(key)
    })
  }
  const key = `${project}/${view}`
  const known = clocks.get(key) ?? new Clock()
  clocks.set(key, known)
  return known
}

/** The views that read, so that not every panel of one does it. */
const reading = new Set<string>()

/** Reads the cutscene that a view shows, and what its cut needs. Why it can't be read is in the panel. */
async function readShown(api: ProjectApi, view: number) {
  const key = `${api.id}/${view}`
  if (reading.has(key)) return
  reading.add(key)
  try {
    await api.startTask('cutscene/view/read', { view }).done
  } catch (error) {
    report(error)
  } finally {
    reading.delete(key)
  }
}

/** What each panel needs. Call it while the component is made. */
export function useCutscenes() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('cutscene/view', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  // Once for each answer: what couldn't be read would be tried forever otherwise
  $effect(() => {
    if (answer.value?.cutscene?.needsRead) void readShown(api, view.view)
  })
  $effect(() => {
    const cut = answer.value?.cut
    const doc = answer.value?.cutscene?.doc
    if (cut) untrack(() => clockOf(api.id, view.view).show(cut, doc))
  })
  return {
    api,
    view,
    answer,
    get panel(): CutscenePanel | undefined {
      return answer.value
    },
    get clock(): Clock {
      return clockOf(api.id, view.view)
    },
    /** For the other answers of a panel. */
    outdated: panelOutdated(api.id, () => view.view),
    listOutdated: listOutdated(api.id, () => view.view),
    ofView: () => ({ view: view.view }),
  }
}
export type Cutscenes = ReturnType<typeof useCutscenes>

const short = (value: number, digits: number) => String(Number(value.toFixed(digits)))

/** `(1, 2.5, -3)` */
export const vector = (values: readonly number[]) => `(${values.map((value) => short(value, 3)).join(', ')})`
export { short }
