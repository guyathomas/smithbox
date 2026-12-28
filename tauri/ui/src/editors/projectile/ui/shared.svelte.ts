import { resource, useProject, type Event } from '$lib/api'
import { t, type Outdated } from '$lib/kit'
import { navigate, report } from '$lib/shell'
import type { ProjectileParam, ShownProjectileRow } from '../../../bindings/ed-projectile/projectile_sim'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const l = (key: string, ...args: unknown[]) => t('PROJECTILE_' + key, ...args)

const views = (event: Event, project: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  (event.editor === 'param' || event.editor === 'projectile') &&
  event.change !== 'History'

export const outdatedFor = (project: number) => (event: Event, value: { docs: number[] } | undefined) =>
  views(event, project) ||
  event.kind === 'locale-changed' ||
  (event.kind === 'settings-changed' &&
    (!event.keys.length ||
      event.keys.some((k) => k.startsWith('ProjectileEditor_') || k.startsWith('ParamEditor_')))) ||
  (event.kind === 'doc-changed' &&
    event.project === project &&
    (!value || event.docs.some((id) => value.docs.includes(id))))

export const listOutdated =
  (project: number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (views(event, project)) return event.kind === 'view-changed' && event.editor === 'param' ? 'list' : 'rows'
    if (event.kind !== 'doc-changed' || event.project !== project || !event.docs.some((doc) => docs.includes(doc)))
      return
    return event.cause.kind === 'Live' ? 'rows' : 'list'
  }

export interface Pick {
  doc: number
  active?: number
}

/** A change of the dropdown doesn't change the simulation. Selecting a link,
 * by contrast, reveals the param that owns that row. */
export function listed(params: ProjectileParam[], row: ShownProjectileRow | null | undefined, pick?: Pick) {
  const selected = pick?.active === row?.row ? pick?.doc : row?.doc
  return (
    params.find((p) => p.doc === selected) ??
    params.find((p) => p.doc === row?.doc) ??
    params.find((p) => p.name === 'Bullet' || p.name === 'BulletParam') ??
    params[0]
  )
}

export function useSimulation() {
  const api = useProject()
  const answer = resource(() => api.call('projectile/shown'), { outdated: outdatedFor(api.id) })
  return {
    api,
    answer,
    get shown() {
      return answer.value
    },
    select: (row: number) => run(api.call('projectile/select', { row })),
    open: (param: string, id: number) => run(navigate('param/select/-1/' + param + '/' + id, api.id)),
  }
}
