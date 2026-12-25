import { onEvent, platform, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { Job, openTool, report, useView } from '$lib/shell'
import type { Exported, ExportFormat, ExportReport } from '../../../bindings/ed-sound/backend'
import type { SearchedSounds, SoundPanel } from '../../../bindings/ed-sound/ui'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'sound' &&
  event.view === view &&
  event.change !== 'Closed'

/** Nothing of a sound is known before it is asked for, so any document counts until then. */
export const docOutdated = (event: Event, project: number, docs: number[] | undefined): boolean =>
  event.kind === 'doc-changed' && event.project === project && (!docs || event.docs.some((doc) => docs.includes(doc)))

/** The settings decide which aliases are shown. */
const isShownAnew = (event: Event) => event.kind === 'settings-changed' || event.kind === 'locale-changed'

/** The view keeps what is shown and searched, so a list has no other arguments and is made anew when that changes. */
export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view())) {
      return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    }
    if (isShownAnew(event)) return 'list'
    return docOutdated(event, project, docs) ? 'list' : undefined
  }

/** The last document of these lists is that of the player, which only marks a row. */
export const soundsOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined =>
    listOutdated(project, view)(event, docs.slice(0, -1)) ?? (docOutdated(event, project, docs) ? 'rows' : undefined)

/** What the tools of a project and its player keep, also while no panel shows them. */
export class Shared {
  /** One export at a time. */
  readonly exporting = new Job<ExportReport | null>()
  exported = $state.raw<{ label: string; report?: ExportReport; cancelled?: boolean }>()
  /** Finds the banks that hold the replaced sounds. */
  readonly finding = new Job<null>()
  query = $state('')
  /** The last text of a link that was put into the search. */
  followed = 0
}

const shared = new Map<ProjectId, Shared>()
let isWatched = false

export function sharedOf(project: ProjectId): Shared {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...shared.keys()]) if (!open.some((project) => project.id === id)) shared.delete(id)
    })
  }
  const known = shared.get(project) ?? new Shared()
  shared.set(project, known)
  return known
}

/** Asks for a folder and writes the sounds into it. The player shows how far it is. */
export async function exportSounds(api: ProjectApi, label: string, what: Exported, format: ExportFormat) {
  const { exporting } = sharedOf(api.id)
  if (exporting.running) return
  const state = sharedOf(api.id)
  state.exported = { label }
  let answer: ExportReport | null | undefined
  await exporting.run((options) => {
    const task = api.startTask('sound/export', { what, format }, options)
    task.done.then(
      (report) => (answer = report),
      () => {},
    )
    return task
  })
  if (answer) state.exported = { label, report: answer }
  // No folder was chosen
  else if (answer === null) state.exported = undefined
  else state.exported = { label, cancelled: !exporting.error }
}

/** The banks on their way, so that not every panel of a view reads them. */
const reading = new Set<string>()

/** Reads the bank that a view shows, and then follows a link that waited for it. */
export async function readBank(api: ProjectApi, view: number, bank: number) {
  const key = `${api.id}/${view}/${bank}`
  if (reading.has(key)) return
  reading.add(key)
  try {
    await api.startTask('sound/view/read', { view }).done
  } catch (error) {
    // The panels show why a bank can't be read. A link that found nothing is told here
    const now = await api.call('sound/view', { view }).catch(() => undefined)
    if (now?.bank?.state !== 'Failed') report(error)
  } finally {
    reading.delete(key)
  }
}

/** What each panel of a view needs. Call it while the component is made. */
export function useSound() {
  const api = useProject()
  const view = useView()
  const state = sharedOf(api.id)
  const answer = resource(() => api.call('sound/view', { view: view.view }), {
    outdated: (event, value) =>
      isOf(event, api.id, view.view) || isShownAnew(event) || docOutdated(event, api.id, value?.docs),
  })
  $effect(() => {
    const bank = answer.value?.bank
    if (bank && (bank.state === 'NotRead' || bank.state === 'Reading')) void readBank(api, view.view, bank.id)
  })
  $effect(() => {
    const find = answer.value?.find
    if (!find || find.number === state.followed) return
    state.followed = find.number
    state.query = find.text
    openTool('sound/search')
  })
  return {
    api,
    view,
    state,
    answer,
    get panel(): SoundPanel | undefined {
      return answer.value
    },
    /** Whether nothing else is exported. */
    get canExport(): boolean {
      return !state.exporting.running
    },
    search: (list: SearchedSounds, text: string, exact: boolean) =>
      api.call('sound/view/search', { view: view.view, list, search: { text, exact } }),
    play: (sound: number) => run(api.call('sound/play', sound)),
    playEvent: (event: number) => run(api.call('sound/play-event', event)),
    export: (label: string, what: Exported, format: ExportFormat) => run(exportSounds(api, label, what, format)),
  }
}
export type SoundView = ReturnType<typeof useSound>

/** `1:02.5` or `1:02:03`, without rounding up, as in the lists. */
export function formatTime(seconds: number): string {
  const tenths = Math.max(0, Math.floor(seconds * 10 + 1e-6))
  const all = Math.floor(tenths / 10)
  const two = (value: number) => String(value % 60).padStart(2, '0')
  return all < 3600
    ? `${Math.floor(all / 60)}:${two(all)}.${tenths % 10}`
    : `${Math.floor(all / 3600)}:${two(Math.floor(all / 60))}:${two(all)}`
}
