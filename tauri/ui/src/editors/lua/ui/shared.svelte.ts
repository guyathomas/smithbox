import { SvelteMap } from 'svelte/reactivity'
import { resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { report, useView } from '$lib/shell'
import type { LuaViewPanel } from '../../../bindings/ed-lua/editor'

export const run = (done: Promise<unknown>) => void done.catch(report)

const isOfView = (event: Event, project: number) =>
  event.kind === 'view-changed' && event.project === project && event.editor === 'lua'

/** Who uses a goal comes from params, so an edit of any document counts. */
const isChange = (event: Event, project: number) =>
  event.kind === 'locale-changed' ||
  ((event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === project)

export const outdated =
  (project: number) =>
  (event: Event): boolean =>
    isOfView(event, project) || isChange(event, project)

/** Of a script or what is worked out from it, whatever line is shown. */
export const scriptOutdated =
  (project: number) =>
  (event: Event): boolean =>
    isChange(event, project)

/** The view keeps what is unfolded and searched, so its lists have few arguments. */
export const listOutdated =
  (project: number) =>
  (event: Event): Outdated | undefined =>
    outdated(project)(event) ? 'list' : undefined

/** What is on its way, so that not every panel reads it. */
const opening = new Set<string>()

/** Reads the binder and the script that the view shows. A failure comes back as their `problem`. */
async function openShown(api: ProjectApi, { container, script }: LuaViewPanel) {
  if (!container || container.problem !== null) return
  if (container.read && (!script || script.read || script.problem !== null)) return
  const key = `${api.id}/${container.container}/${script?.script ?? ''}`
  if (opening.has(key)) return
  opening.add(key)
  try {
    await api.startTask('lua/view/open').done
  } catch (error) {
    // The panels show why it can't be read. This is also where a link says that it found nothing
    report(error)
  } finally {
    opening.delete(key)
  }
}

/** What each panel needs. Call it while the component is made. */
export function useLua() {
  const api = useProject()
  const answer = resource(() => api.call('lua/view'), { outdated: outdated(api.id) })
  $effect(() => {
    if (answer.value) void openShown(api, answer.value)
  })
  return {
    api,
    view: useView(),
    answer,
    get panel(): LuaViewPanel | undefined {
      return answer.value
    },
  }
}
export type Lua = ReturnType<typeof useLua>

/** Whether the Script panel of a project takes typing. It only reads at first. */
const editing = new SvelteMap<ProjectId, boolean>()
export const isEditing = (project: ProjectId) => editing.get(project) ?? false
export const setEditing = (project: ProjectId, on: boolean) => void editing.set(project, on)
