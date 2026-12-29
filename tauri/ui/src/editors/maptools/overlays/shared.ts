import { resource, type ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import { defineShortcuts } from '$lib/shell'
import { run } from '../../map/ui/shared.svelte'
import { changed } from '../visibility/shared'
import type { Action } from '../../../bindings/ed-maptools/overlays'

export const l = (key: string, ...args: unknown[]) => t('MAP_Overlay_' + key, ...args)
export const patrol = (key: string) => t('MAP_Filter_Header_Patrol_Route_Visibility' + key)
export const ruler = (key: string, ...args: unknown[]) => t('MAP_Ruler_' + key, ...args)
export const tile = (key: string) => t('MAP_Tile_Outline_' + key)
export const act = (api: ProjectApi, view: number, action: Action) =>
  run(api.call('map/overlays/action', { view, action }))
export function guides(api: ProjectApi, view: () => number) {
  return resource(() => api.call('map/overlays/page', view()), { outdated: (e) => changed(e, api, view()) })
}
export function shortcuts(api: ProjectApi, current: () => number) {
  defineShortcuts([
    { id: 'MapEditor_Toggle_Patrol_Route_Visuals', context: 'map', run: () => act(api, current(), { Patrol: null }) },
  ])
}
