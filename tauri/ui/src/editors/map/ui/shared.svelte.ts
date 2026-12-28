import { onEvent, platform, resource, useProject, type Event, type ProjectApi, type ProjectId } from '$lib/api'
import type { MenuItem } from '$lib/kit'
import { report, settingsOf, useView } from '$lib/shell'
import type { Clipboard } from '../../../bindings/ed-map/actions'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { WalkView } from '../../maptools/first-person/state.svelte'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

export const settingKeys = [
  'MapEditor_Display_Tile_Outlines',
  'MapEditor_Properties_Enable_Commmunity_Names',
  'MapEditor_Properties_Display_Unknown_Properties',
  'MapEditor_Field_List_Display_Padding',
  'MapEditor_Properties_Display_Property_Attributes',
  'MapEditor_Properties_Enable_Referenced_Rename',
  'MapEditor_Properties_Display_Reference_Information',
  'MapEditor_Properties_Display_Behavior_Information',
  'MapEditor_Properties_Display_Additional_Information_at_Top',
  'MapEditor_Properties_Display_Reference_Alias',
  'MapEditor_Properties_Display_Reference_Entity_ID',
  'MapEditor_Properties_Display_Reference_Name',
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
  /** Property section visibility follows the project across selections, map views and panel switches. */
  readonly propertySections = $state({
    summary: true,
    fields: true,
    vanilla: false,
    references: true,
    referencedBy: true,
    params: true,
    connection: true,
    collision: true,
    destination: true,
    bases: true,
  })

  /** A map sync has finished loading its geometry. Tools may now sample the new scene. */
  readonly sceneRevision = $state<Record<number, number>>({})

  /** Commands in another panel use the focused canvas of this map view. */
  readonly activeViewport = $state<Record<number, number | undefined>>({})

  /** The contents panel owns the dialogs used by the viewport context menu. */
  readonly viewportMenus = new Map<
    number,
    { object: (ordered: boolean) => Promise<MenuItem[]>; empty: () => MenuItem[] }
  >()

  private walkers = new Map<number, WalkView>()
  walk(view: number) {
    let walker = this.walkers.get(view)
    if (!walker) this.walkers.set(view, (walker = new WalkView()))
    return walker
  }

  /** What was copied, for every view. */
  clipboard = $state.raw<Clipboard>({ count: 0, text: '', maps: [], open: [] })

  async readClipboard(api: ProjectApi) {
    this.clipboard = await api.call('map/object/copied')
  }

  /** The objects that the contents of a view are to show, once. Null: the last one that is selected. */
  readonly wanted = $state<Record<number, { object: number | null } | undefined>>({})
  /** A completed cross-editor link opens the owning tabs only once, even if a panel remounts. */
  lastJump = 0
  readonly makeVariant = $state<Record<number, string | undefined>>({})

  /** Selects an object as a click in the contents does. */
  async select(api: ProjectApi, view: number, object: number) {
    await api.call('map/select', { view, objects: [object], mode: 'Replace' })
    this.wanted[view] = { object }
  }

  readonly #reading = new Map<number, Promise<void>>()
  readonly #failedReads = new Set<number>()
  /** Contents and Map Data request this in the background. Report a failure once
   * and leave deliberate retries to the comparison panel. */
  prepareVanilla(api: ProjectApi, map: number) {
    if (this.#reading.has(map) || this.#failedReads.has(map)) return
    run(this.readVanilla(api, map))
  }

  /** Comparison shares any outstanding load and can retry a failed read. */
  readVanilla(api: ProjectApi, map: number) {
    const reading = this.#reading.get(map)
    if (reading) return reading
    const done = api
      .startTask('map/vanilla/read', { map })
      .done.then(
        () => {
          this.#failedReads.delete(map)
        },
        (error) => {
          this.#failedReads.add(map)
          throw error
        },
      )
      .finally(() => this.#reading.delete(map))
    this.#reading.set(map, done)
    return done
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
