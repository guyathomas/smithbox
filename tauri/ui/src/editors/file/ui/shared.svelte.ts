import { SvelteSet } from 'svelte/reactivity'
import { ApiError, onEvent, platform, resource, useProject, type Event, type ProjectId } from '$lib/api'
import { t, type Outdated } from '$lib/kit'
import { Job, report, settingsOf, useView } from '$lib/shell'
import type { FileExportReport, FileExportWhat } from '../../../bindings/ed-files/export'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))
/** For what isn't done, and why. */
export const refuse = (message: string) => report(new ApiError({ code: 'Refused', message, details: null }))

export const settingKeys = [
  'FileBrowser_Export_Overwrite',
  'FileBrowser_Export_Keep_Container_Path',
  'FileBrowser_Export_Decompress',
  'FileBrowser_Export_Texture_Type',
  'FileBrowser_Unpack_Threads',
  'ExtractDirectory',
  'UnpackDirectory',
] as const
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type FileSettings = ReturnType<typeof useSettings>

/** The view shows or has selected something else, or its files changed. */
export const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'file' &&
  event.view === view &&
  event.change !== 'Closed'

/** What a view has in the binder search. */
export class SearchForm {
  text = $state('')
  exact = $state(false)
  textures = $state(true)
  readonly job = new Job()
}

/** What a project keeps while no panel shows it. */
export class Shared {
  /** Reads the file of a view. */
  readonly reading = new Map<number, Job<null>>()
  readonly searches = new Map<number, SearchForm>()
  readonly exporting = new Job<FileExportReport>()
  /** How the last export went. */
  result = $state.raw<FileExportReport>()
  /** Unpacks files, or removes them again. */
  readonly unpacking = new Job<null>()
  /** The folders that aren't unpacked. */
  readonly leftOut = new SvelteSet<string>()

  readingOf(view: number): Job<null> {
    const known = this.reading.get(view) ?? new Job<null>()
    this.reading.set(view, known)
    return known
  }

  searchOf(view: number): SearchForm {
    const known = this.searches.get(view) ?? new SearchForm()
    this.searches.set(view, known)
    return known
  }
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

/** What each panel and tool needs. Call it while the component is made. */
export function useFiles() {
  const api = useProject()
  const view = useView()
  const shared = sharedOf(api.id)
  const answer = resource(() => api.call('file/view/state', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view) || event.kind === 'locale-changed',
  })
  return {
    api,
    view,
    shared,
    answer,
    get state() {
      return answer.value
    },
    /** For the lists: which rows there are depends on what is open and selected. */
    outdated: (event: Event): Outdated | undefined => (isOf(event, api.id, view.view) ? 'list' : undefined),
    /** What goes wrong with it is under the item. `path` is for another file than the one that is shown. */
    export(what: FileExportWhat, path: string | null = null) {
      // A second one would stop the first
      if (shared.exporting.running) return refuse(t('FILE_FileExporter_Folder_Export_In_Progress'))
      shared.result = undefined
      void shared.exporting.run((options) => {
        const task = api.startTask('file/export', { view: view.view, what, path }, options)
        task.done.then(
          (report) => (shared.result = report),
          () => {},
        )
        return task
      })
    },
  }
}
export type Files = ReturnType<typeof useFiles>
