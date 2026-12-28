import { onEvent, platform, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import type { MenuItem } from '$lib/kit'
import { report, settingsOf, useView } from '$lib/shell'
import type { Clipboard } from '../../../bindings/ed-map/actions'
import type { Settings } from '../../../bindings/sb-settings/settings'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

export const settingKeys = [
  'MapEditor_Map_List_Display_Map_Aliases',
  'MapEditor_Map_List_Truncate_Aliases',
  'MapEditor_Map_List_Enable_Load_on_Double_Click',
  'MapEditor_Map_List_Display_Chalice_Dungeons',
  'MapEditor_Map_List_Display_Asset_Prefabs',
  'MapEditor_Lights_Default_BTL_Variant_Only',
  'MapEditor_Vanilla_Highlight',
  'MapEditor_Map_Contents_Truncate_Aliases',
  'MapEditor_MapObjectName_DisplayType',
  'MapEditor_MapContentList_Auto_Open_Tree',
  'MapEditor_MapContentList_DisplayVisibilityIcon',
  'MapEditor_MapContentList_Show_Hidden_Selection',
  'MapEditor_LightAtlas_AutomaticAdjust',
  'MapEditor_LightAtlas_AutomaticAdd',
  'MapEditor_LightAtlas_AutomaticDelete',
  'MapEditor_Keep_World_Position_Across_Maps',
  'MapEditor_Allow_Unmodified_Save',
  'MapEditor_Allow_Automatic_Save',
  'MapEditor_SaveCheck_Enabled',
  'MapEditor_SaveCheck_Stop_On_Warnings',
  'MapEditor_Properties_Enable_Commmunity_Names',
  'MapEditor_Properties_Display_Unknown_Properties',
  'MapEditor_Properties_Enable_Referenced_Rename',
  'MapEditor_Properties_Display_Additional_Information_at_Top',
  'MapEditor_Properties_Display_Behavior_Information',
  'MapEditor_Properties_Display_Reference_Information',
  'MapEditor_Field_List_Display_Padding',
  'MapDataEditor_CategoryView_Display_Empty_Base_Categories',
  'MapDataEditor_CategoryView_Display_Empty_Sub_Categories',
  'MapDataEditor_EntryView_Columns',
  'MapDataEditor_EntryView_Follow_Selection',
  'SavedPosition',
  'SavedRotation',
  'SavedScale',
] as const satisfies readonly (keyof Settings)[]
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type MapSettings = ReturnType<typeof useSettings>

/** Something of a view of the maps changed. `view` left out: of any. */
export const isOf = (event: Event, project: number, view?: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'map' &&
  (view === undefined || event.view === view) &&
  event.change !== 'Closed'

/** What a project keeps while no panel shows it. */
export class Shared {
  /** What was copied, for every view. */
  clipboard = $state.raw<Clipboard>({ count: 0, text: '', maps: [], open: [] })

  async readClipboard(api: ProjectApi) {
    this.clipboard = await api.call('map/object/copied')
  }

  /** The objects that the contents of a view are to show, once. Null: the last one that is selected. */
  readonly wanted = $state<Record<number, { object: number | null } | undefined>>({})

  /** Selects an object as a click in the contents does, and shows it in the viewport. */
  async select(api: ProjectApi, view: number, object: number) {
    await api.call('map/select', { view, objects: [object], mode: 'Replace' })
    this.wanted[view] = { object }
    await this.frame(api, view)
  }

  /** The viewport of each view that was used last. Its `key` is its own while it is opened again. */
  readonly scenes = $state<Record<number, { key: number; viewport: number | undefined } | undefined>>({})
  /** The menus that a viewport shows, too. The contents have them. */
  readonly menus: Record<number, { object: () => Promise<MenuItem[]>; empty: () => MenuItem[] } | undefined> = {}

  /** Moves the camera of the view to objects, or to what is selected. */
  async frame(api: ProjectApi, view: number, objects: number[] | null = null) {
    const viewport = this.scenes[view]?.viewport
    if (viewport !== undefined) await api.call('map/viewport/frame', { viewport, objects })
  }

  /** Where new objects of the view go: before its camera. Null without a viewport. */
  async placement(api: ProjectApi, view: number) {
    const viewport = this.scenes[view]?.viewport
    if (viewport === undefined) return null
    return (await api.call('map/viewport/placement', { viewport })).position
  }

  readonly #reading = new Set<number>()
  /** Reads the game's file of a map. Everyone who needs it can call this: it is read once. */
  async readVanilla(api: ProjectApi, map: number) {
    if (this.#reading.has(map)) return
    this.#reading.add(map)
    try {
      await api.startTask('map/vanilla/read', { map }).done
      this.#reading.delete(map)
    } catch (error) {
      // Not again and again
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
export function useMaps() {
  const api = useProject()
  return { api, view: useView(), shared: sharedOf(api.id) }
}

/** The selected objects of the view, without maps and files. */
export function useSelection(api: ProjectApi, view: () => number) {
  return resource(() => api.call('map/selection', { view: view() }), {
    outdated: (event) => isOf(event, api.id, view()) || (event.kind === 'doc-changed' && event.project === api.id),
  })
}
