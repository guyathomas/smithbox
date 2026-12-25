/** What the pages of the Havok Editor and the Behavior Editor share. Both have views of Havok files. */
import {
  ApiError,
  onEvent,
  platform,
  resource,
  useProject,
  type Event,
  type ProjectApi,
  type ProjectId,
} from '$lib/api'
import { afterSelecting, type Outdated } from '$lib/kit'
import { Job, report, settingsOf, useView } from '$lib/shell'
import type { HavokEditorId, HavokFileEdit, OfHavokView, ShowHavok } from '../../../bindings/ed-havok/editor_ui'
import type { Settings } from '../../../bindings/sb-settings/settings'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

export const settingKeys = [
  'HavokEditor_BinderList_Display_Full_Path',
  'HavokEditor_BinderList_Display_Aliases',
  'HavokEditor_BinderList_Truncate_Aliases',
  'HavokEditor_FileList_Display_Full_Path',
  'HavokEditor_FileList_Display_Aliases',
  'HavokEditor_FileList_Truncate_Aliases',
  'HavokEditor_FileList_Collision_Type_Filter',
  'HavokEditor_Allow_Unmodified_Save',
  'HavokEditor_Allow_Automatic_Save',
  'HavokEditor_Properties_Display_Community_Names',
  'HavokEditor_Properties_Display_Type_Column',
  'HavokEditor_Properties_Display_Raw_Data_Fields',
  'HavokEditor_Properties_Display_Property_Bags',
  'HavokEditor_Properties_Auto_Open_Tree',
  'BehaviorEditor_FileList_Display_Full_Path',
  'BehaviorEditor_FileList_Display_Aliases',
  'BehaviorEditor_FileList_Truncate_Aliases',
  'BehaviorEditor_FileList_Show_Support_Files',
  'BehaviorEditor_Allow_Unmodified_Save',
  'BehaviorEditor_Allow_Automatic_Save',
  'BehaviorEditor_Update_Name_Tables',
  'BehaviorEditor_Outline_Show_Modifiers',
] as const satisfies readonly (keyof Settings)[]
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type HavokSettings = ReturnType<typeof useSettings>

/** What a project keeps while no panel shows it. */
class Shared {
  /** Finds the files of all binders with behaviors. */
  readonly indexing = new Job()
  /** Changes binders, and writes files into a folder. */
  readonly files = new Job()
  /** The folder of the last export. */
  exportFolder: string | undefined
  /** The last jump that a list has followed, by its panel and view. */
  readonly followed = new Map<string, number>()

  readonly #reading = new Map<string, Reading>()
  reading({ editor, view }: OfHavokView): Reading {
    const id = `${editor}/${view}`
    const known = this.#reading.get(id) ?? new Reading()
    this.#reading.set(id, known)
    return known
  }
}

/** Reads what a view has to show, and compares it with the game's. */
class Reading {
  readonly show = new Job()
  readonly compare = new Job()
  /** The game's copy and the animations, for the Properties window. */
  readonly properties = new Job()
  #asked: string | undefined
  #done: Promise<ApiError | undefined> = Promise.resolve(undefined)

  /** Every panel can start it: it is read once. */
  start(api: ProjectApi, asked: ShowHavok): Promise<ApiError | undefined> {
    const key = JSON.stringify(asked)
    if (this.#asked === key) return this.#done
    this.#asked = key
    this.#done = this.show
      .run((options) => api.startTask('havok/view/show', asked, options))
      .finally(() => {
        if (this.#asked === key) this.#asked = undefined
      })
    return this.#done
  }

  get done() {
    return this.#done
  }
}

const shared = new Map<ProjectId, Shared>()
let isWatched = false

function sharedOf(project: ProjectId): Shared {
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
export function useHavok() {
  const api = useProject()
  const view = useView()
  const editor: HavokEditorId = view.editor === 'behavior' ? 'behavior' : 'hkx'
  const of: OfHavokView = { editor, view: view.view }
  const shared = sharedOf(api.id)
  const reading = shared.reading(of)

  const isMine = (event: Event) =>
    event.kind === 'view-changed' &&
    event.project === api.id &&
    event.editor === editor &&
    event.view === view.view &&
    event.change !== 'Closed'
  const isChanged = (event: Event, docs: readonly (number | null | undefined)[]) =>
    event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => docs.includes(doc))
  const info = resource(() => api.call('havok/view/info', of), {
    outdated: (event, value) =>
      isMine(event) ||
      isChanged(event, [value?.binder?.doc, value?.file?.doc]) ||
      (event.kind === 'files-changed' && event.project === api.id),
  })
  const outdated = (event: Event, docs: number[]): Outdated | undefined => {
    if (event.kind === 'locale-changed' || event.kind === 'settings-changed') return 'list'
    if (isChanged(event, docs)) return 'list'
    if (event.kind === 'view-changed' && isMine(event)) return event.change === 'Selection' ? 'rows' : 'list'
    return event.kind === 'files-changed' && event.project === api.id ? 'rows' : undefined
  }

  /** The view as it is once a click before this has arrived and its file is read. */
  const settled = () =>
    afterSelecting(async () => {
      const { asked } = await api.call('havok/view/info', of)
      const error = await (asked ? reading.start(api, asked) : reading.done)
      if (error) throw error
    })
  const files = async (start: Parameters<Job['run']>[0]) => {
    const error = await shared.files.run(start)
    if (error) report(error)
  }
  /** Changes the list of the binder. Without a path it is for the selected files. */
  const change = async (edit: HavokFileEdit) => {
    await settled()
    await files((options) => api.startTask('havok/files/change', { ...of, edit }, options))
  }
  return { api, view, editor, of, info, isMine, reading, shared, outdated, settled, files, change }
}
export type Havok = ReturnType<typeof useHavok>

/** The decoration `havok/type` that every field has. */
export interface FieldType {
  type: string
  /** Whether the settings show the column. */
  shown: boolean
}
/** `havok/name`: what the community calls an object. */
export interface ObjectName {
  file: number
  object: string
  name: string
}
/** `havok/index`: what a number in a behavior stands for. */
export interface IndexOf {
  role: string
  value: string
  text: string
  tip: string
  tone: 'none' | 'missing' | 'name'
  /** The name of the choices for `props/options`. Null when there is nothing to pick from. */
  options: string | null
  /** Shows the event or variable in its list. */
  link: string | null
}
/** `havok/free-id`: the next number that no clip has. */
export interface FreeId {
  free: number | null
}
