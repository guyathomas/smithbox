import type { Event } from '$lib/api'
import { t } from '$lib/kit'
import { openPanel } from '$lib/shell'
import type { Assigned, Group, Identifiers, Link } from '../../../bindings/ed-maptools/browsers'
import { isOf, run, useMaps } from '../../map/ui/shared.svelte'

export const label = (key: string, ...args: unknown[]) => t('MAP_Browser_' + key, ...args)
export const c = (key: string, ...args: unknown[]) => t('MAP_Connections_' + key, ...args)

export function browser() {
  const { api, view, shared } = useMaps()
  const outdated = (e: Event) => isOf(e, api.id) || (e.kind === 'doc-changed' && e.project === api.id)
  function focus(objects: number[], owner = view.view) {
    if (!objects.length) return
    if (owner !== view.view) openPanel('map/contents', { view: owner })
    run(
      api.call('map/browser/focus', { view: owner, objects }).then(() => {
        shared.wanted[owner] = { object: objects[0]! }
      }),
    )
  }
  return { api, view, shared, outdated, focus }
}

export function gate(link: Link): string {
  if ([0, 10, 30].includes(link.state)) return c(link.inverted ? 'Gate_Off' : 'Gate_On', 300 + link.state)
  return (link.state === 11 || link.state === 12) && !link.inverted ? c('Gate_Never') : ''
}
export function heading(group: Group, incoming: boolean) {
  const suffix = incoming
    ? group.back === 0
      ? c('Incoming_One_Way')
      : ''
    : group.back === null
      ? c('Back_Unknown')
      : group.back === 0
        ? c('Back_None')
        : c('Back_Count', group.back)
  const key = incoming ? 'Source_Row' : 'Target_Row'
  return group.alias
    ? c(key + '_Alias', group.map, group.alias, group.links.length, suffix)
    : c(key, group.map, group.links.length, suffix)
}

export function identifiers(
  data: Identifiers | undefined | null,
  query: string,
  exact: boolean,
  assignedOnly: boolean,
) {
  if (!data) return []
  const match = (id: number) => !query || (exact ? String(id) === query : String(id).includes(query))
  const found = new Map(data.assigned.map((row) => [row.identifier, row]))
  const ids = assignedOnly ? [...found.keys()] : Array.from({ length: data.count }, (_, i) => data.base + i)
  return ids.filter(match).map((id) => ({ id, entry: found.get(id) }))
}

export function clipboard(id: number, entry: Assigned | undefined) {
  const choices = [{ action: 'CopyId', value: String(id) }]
  if (entry)
    choices.push({ action: 'CopyName', value: entry.name }, { action: 'CopyBoth', value: id + ';' + entry.name })
  return choices
}
