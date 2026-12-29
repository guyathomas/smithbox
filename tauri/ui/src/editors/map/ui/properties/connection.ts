import { t } from '$lib/kit'
import { openPanel, openTool } from '$lib/shell'
import type { Change, Stamp } from '../../../../bindings/ed-map/properties'
import { useMaps } from '../shared.svelte'

export const l = (key: string, ...values: unknown[]) => t('MAP_ConnectCollision_' + key, ...values)

/** A connect can point into a different map view. Act on the owning view
 * only, and never apply a delayed "View From Here" to another selection.
 */
export function useConnection() {
  const { api, view, shared } = useMaps()

  async function select(object: number, owner = view.view) {
    if (owner !== view.view) openPanel('map/contents', { view: owner })
    await shared.select(api, owner, object)
    await api.call('map/properties/frame', { view: owner, object })
  }

  async function from(owner: number, object: number, expected?: Stamp) {
    const { stamp } = await api.call('map/display/page', owner)
    if (stamp.selection.length !== 1 || stamp.selection[0] !== object) return
    if (
      expected &&
      (stamp.instance !== expected.instance ||
        !stamp.maps.some(([id, rev]) => expected.source[0] === id && expected.source[1] === rev))
    )
      return
    await api.call('map/display/action', { view: owner, stamp, action: { kind: 'ViewFrom', connect: true } })
    openTool('map/display')
  }

  async function apply(stamp: Stamp, change: Change) {
    const created = await api.call('map/properties/connection', { stamp, change })
    if (created) {
      await select(created.object, created.view)
      if (change.kind === 'Return' && created.view === stamp.view) await from(created.view, created.object)
    }
  }
  return { apply, select, from }
}
