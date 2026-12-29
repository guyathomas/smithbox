import { onEvent, platform, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { Job, report, settingsOf, useView } from '$lib/shell'
import type { ModelList } from '../../../bindings/ed-model/ui_lists'
import type { Settings } from '../../../bindings/sb-settings/settings'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

export const settingKeys = [
  'ModelEditor_ModelSourceList_RequireDoubleClick',
  'ModelEditor_Containers_IncludeAliasInSearch',
  'ModelEditor_Source_List_Display_Aliases',
  'ModelEditor_Source_List_Truncate_Aliases',
  'ModelEditor_Files_AutoLoadFirstEntry',
  'ModelEditor_Contents_Auto_Open_Tree',
  'ModelEditor_Contents_Node_Hierarchy',
  'ModelEditor_Contents_NodeNameInMeshEntry',
  'ModelEditor_Viewport_Live_Preview',
  'ModelEditor_Vanilla_Highlight',
  'ModelEditor_Properties_Enable_Commmunity_Names',
  'ModelEditor_Properties_Enable_Type_Column',
  'ModelEditor_Properties_Enable_Mesh_Fields',
  'ModelEditor_Properties_Auto_Open_Tree',
  'ModelEditor_Allow_Unmodified_Save',
  'ModelEditor_Allow_Automatic_Save',
  'ModelEditor_SaveCheck_Enabled',
  'ModelEditor_SaveCheck_Stop_On_Warnings',
  'ModelEditor_History_Parked_Limit',
] as const satisfies readonly (keyof Settings)[]
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type ModelSettings = ReturnType<typeof useSettings>

export const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'model' &&
  event.view === view &&
  event.change !== 'Closed'

/** What a project keeps while no panel shows it. */
export class Shared {
  /** Only the mounted viewport may handle actions from the Contents panel. */
  readonly viewports = $state<Record<number, { id: number; refresh: () => void } | undefined>>({})
  /** The list of files that a view shows. */
  readonly lists = $state<Record<number, ModelList>>({})
  /** Reads the chosen file and model of a view. */
  readonly #choosing = new Map<number, Job>()

  choosing(view: number): Job {
    const known = this.#choosing.get(view) ?? new Job()
    this.#choosing.set(view, known)
    return known
  }

  /** The views whose contents are to show what is selected, once. */
  readonly wanted = $state<Record<number, boolean>>({})
  /** Explicit model links also bring another view's tabs forward, once per request. */
  lastJump = 0
  /** The model root opened Make Variant in this view. */
  readonly makeVariant = $state<Record<number, string | undefined>>({})
  /** Selects an object as a click in the contents does. */
  async select(api: ProjectApi, view: number, object: number) {
    await api.call('model/view/select', { view, objects: [object], mode: 'Replace' })
    this.wanted[view] = true
  }

  /** The model of each view whose vanilla is being read, or couldn't be. */
  readonly #reading = new Map<number, number>()
  /** Reads the game's model for the one that a view shows. Everyone who needs it can call this: it is read once. */
  async readVanilla(api: ProjectApi, view: number, model: number) {
    if (this.#reading.get(view) === model) return
    this.#reading.set(view, model)
    try {
      await api.startTask('model/vanilla/read', { view }).done
      // It can be needed again: only what views show is kept
      if (this.#reading.get(view) === model) this.#reading.delete(view)
    } catch (error) {
      report(error)
    }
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

/** What each panel needs. Call it while the component is made. */
export function useModels() {
  const api = useProject()
  const view = useView()
  const isMine = (event: Event) => isOf(event, api.id, view.view)
  const file = resource(() => api.call('model/view/file', { view: view.view }), { outdated: isMine })
  const outdated =
    (hasSettings: boolean) =>
    (event: Event, docs: number[]): Outdated | undefined => {
      if (event.kind === 'locale-changed' || (hasSettings && event.kind === 'settings-changed')) return 'list'
      if (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => docs.includes(doc)))
        return 'list'
      if (isMine(event)) return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
      return event.kind === 'files-changed' && event.project === api.id ? 'rows' : undefined
    }
  return { api, view, file, shared: sharedOf(api.id), outdated }
}
export type Models = ReturnType<typeof useModels>

/** The decoration `model/type` that every field has. */
export interface FieldType {
  type: string
  shown: boolean
}
