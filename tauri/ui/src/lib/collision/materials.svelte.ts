import { resource, useProject } from '$lib/api'
import { t } from '$lib/kit'

export const materialLabel = (id: string, ...args: unknown[]) => t('HAVOK_CollisionGen_Material_' + id, ...args)
const properties = ['None', 'Safe1', 'Safe2', 'Safe3', 'Slide1', 'Slide2']
export type Surfaces = [number, string | null][]

export function propertyName(property: number) {
  const key = properties[property / 100]
  return key ? materialLabel('Property_' + key) : materialLabel('Property_Unknown', property)
}

export function describe(id: number, names?: Surfaces | null) {
  const surface = id % 100
  const property = id - surface
  const name = names?.find(([number]) => number === surface)?.[1] ?? materialLabel('Unnamed')
  return property
    ? materialLabel('Description_Property', id, name, propertyName(property))
    : materialLabel('Description', id, name)
}

/** Follows live HitMtrlParam names without opening the Param Editor on behalf of a tool. */
export function collisionSurfaces() {
  const api = useProject()
  const rows = resource(() => api.call('havok/collision/surfaces'), {
    outdated: (event) =>
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'task' &&
        event.project === api.id &&
        event.state === 'Done' &&
        (event.command.startsWith('param/') || event.command.startsWith('editor/'))),
  })
  return {
    get loaded() {
      return !!rows.value
    },
    get properties() {
      return properties.map((_, i) => ({ value: String(i * 100), label: propertyName(i * 100) }))
    },
    get surfaces() {
      return (rows.value ?? []).map(([id]) => ({ value: String(id), label: describe(id, rows.value) }))
    },
    describe(id: number) {
      return describe(id, rows.value)
    },
  }
}
