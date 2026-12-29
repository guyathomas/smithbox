import { resource, type ProjectApi } from '$lib/api'
import { afterSelecting, t, type MenuItem } from '$lib/kit'
import { defineShortcuts, openTool, settingsOf, type Shortcut } from '$lib/shell'
import type {
  GroupList,
  SelectionGroup,
  GridKind,
  ViewAction,
  GroupAction,
} from '../../../bindings/ed-maptools/selection'
import { item } from '../../map/ui/menus'
import { isOf, run } from '../../map/ui/shared.svelte'

export const c = (key: string, ...values: unknown[]) => t('MAP_Select_' + key, ...values)
export const g = (key: string, ...values: unknown[]) => t('MAP_SelectionGroups_' + key, ...values)
export const grids: GridKind[] = ['Primary', 'Secondary', 'Tertiary']
export const kinds = ['Type', 'Model', 'Ceremony', 'ReferencedCollision', 'ReferencingParts'] as const

export function lists(api: ProjectApi, view: () => number) {
  return resource(() => api.call('map/selection/groups', { view: view() }), {
    outdated: (event) => isOf(event, api.id, view()) || (event.kind === 'doc-changed' && event.project === api.id),
  })
}

export async function look(api: ProjectApi, view: number, map: number, objects: number[], command: ViewAction) {
  return api.call('map/selection/view', { view, map, objects, command })
}

export function edit(
  api: ProjectApi,
  view: number,
  map: number,
  action: GroupAction,
  guid: string,
  name: string,
  objects: number[] = [],
  clear = false,
) {
  return api.call('map/selection/group', { view, map, action, guid, name, objects, clear })
}

export async function useGroup(
  api: ProjectApi,
  view: number,
  data: GroupList,
  group: SelectionGroup,
  how: 'Select' | 'Frame' | 'Add' | 'Pull',
) {
  if (!group.objects.length) return
  await api.call('map/select', { view, objects: group.objects, mode: how === 'Add' ? 'Add' : 'Replace' })
  if (how === 'Pull' || how === 'Frame') await look(api, view, data.map, group.objects, how)
}

export function install(api: ProjectApi, view: () => number) {
  const settings = settingsOf(['Viewport_Enable_Selection_Tint'])
  const frame = () =>
    run(
      afterSelecting(async () => {
        const v = view()
        const data = await api.call('map/selection/groups', { view: v })
        if (data) await look(api, v, data.map, data.selected, 'Frame')
      }),
    )
  const shortcut = (id: Shortcut['id'], fn: () => unknown): Shortcut => ({ id, context: 'map', run: fn })
  defineShortcuts([
    shortcut('Frame', frame),
    shortcut('Cycle_Render_Outline_Mode', () =>
      settings.set({ Viewport_Enable_Selection_Tint: !settings.values.Viewport_Enable_Selection_Tint }),
    ),
    ...Array.from({ length: 11 }, (_, i) =>
      shortcut(`MapEditor_Select_Group_${i}` as Shortcut['id'], async () => {
        const v = view()
        const data = await api.call('map/selection/groups', { view: v })
        if (data?.groups[i]) await useGroup(api, v, data, data.groups[i], 'Frame')
      }),
    ),
  ])
  return (none: boolean | string): MenuItem[] => [
    item('MAP_Select_Frame', frame, { shortcut: 'Frame', disabled: none }),
    item('MAP_Select_Title', () => openTool('map/viewport-selection')),
    item('MAP_Select_Groups', () => openTool('map/viewport-groups')),
  ]
}
