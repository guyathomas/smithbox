import { ApiError, callApp, type ProjectApi, type ProjectId } from '$lib/api'
import type { Destination, EntityKind, MapChoice } from '../../../bindings/ed-maptools/creation'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { sharedOf, type Shared } from '../../map/ui/shared.svelte'
import { l } from './shared'

export const categories = ['Part', 'Region', 'Event', 'Light'] as const
export const createKey = 'MapEditor_Create_Map_Object'

/** CreateAction belongs to the map view even when another tool is shown. A reopened slot is a new instance. */
const projects = new WeakMap<Shared, Map<number, Creation>>()

export function creation(project: ProjectId, instance: number): Creation {
  const shared = sharedOf(project)
  let views = projects.get(shared)
  if (!views) projects.set(shared, (views = new Map()))
  let state = views.get(instance)
  if (!state) views.set(instance, (state = new Creation()))
  return state
}

export class Creation {
  busy = $state(false)
  target = $state<number>()
  local = $state.raw<{ map: number; kind: EntityKind }>()
  readonly chosen = $state<Partial<Record<EntityKind, string>>>({})

  map(items: MapChoice[]) {
    return items.find((one) => (this.target === undefined ? one.active : one.target.map === this.target))
  }

  kind(map: MapChoice, settings: Partial<Settings> | undefined): EntityKind {
    if (this.local?.map === map.target.map) return this.local.kind
    // CreateAction restores old settings with several flags in this order.
    if (settings?.Toolbar_Create_Light) return 'Light'
    if (settings?.Toolbar_Create_Region) return 'Region'
    if (settings?.Toolbar_Create_Event) return 'Event'
    return 'Part'
  }

  destinations(map: MapChoice, all: Destination[], kind: EntityKind) {
    const options = all
      .filter((item) => item.kind === kind)
      .map((item) => ({
        label: item.file ? item.class + ' · ' + item.file : item.class,
        // Subtypes carry across maps. File parents belong to one map and can disappear on reload.
        value: JSON.stringify([item.class, item.parent, item.file, item.parent === null ? null : map.target.map]),
        item,
      }))
    const selected =
      options.find((one) => one.value === this.chosen[kind]) ??
      (kind === 'Light' && options.length === 1 ? options[0] : undefined)
    return { options, selected }
  }
}

function refuse(key: string): never {
  throw new ApiError({ code: 'Refused', message: l(key), details: null })
}

/** Refresh the view, document version and file parents even when no Create panel is mounted. */
export async function createObject(api: ProjectApi, view: number) {
  const maps = await api.call('map/create/maps', view)
  const first = maps[0]
  if (!first) refuse('Empty')
  const state = creation(api.id, first.target.instance)
  if (state.busy) return
  const map = state.map(maps)
  if (!map) refuse('ChooseMap')
  state.busy = true
  try {
    const settings = await callApp('settings/get', {
      keys: categories.map((name) => `Toolbar_Create_${name}` as const),
    })
    const kind = state.kind(map, settings)
    const all = await api.call('map/create/targets', map.target)
    const { options, selected } = state.destinations(map, all, kind)
    if (!selected) {
      if (kind === 'Light') refuse(options.length ? 'ChooseBtl' : 'NoBtl')
      refuse(options.length ? 'ChooseSubtype' : 'Unavailable')
    }
    await api.call('map/create/blank', { target: map.target, destination: selected.item })
  } finally {
    state.busy = false
  }
}
