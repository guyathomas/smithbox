import { t, choose } from '$lib/kit'
import type { ProjectApi } from '$lib/api'
import type { Object as MapObject } from '../../../bindings/ed-maptools/lists'
import { sharedOf } from '../../map/ui/shared.svelte'
import { look } from '../selection/actions.svelte'

export const l = (key: string, ...args: unknown[]) => t('MAP_FileTool_' + key, ...args)
export async function confirm(action: string, detail: string) {
  return (
    (await choose({
      title: action,
      text: detail,
      choices: [
        { id: 'apply', label: action },
        { id: 'cancel', label: l('Cancel') },
      ],
    })) === 'apply'
  )
}
export function integer(text: string, min = -2147483648, max = 2147483647) {
  const value = Number(text)
  if (!/^[+-]?\d+$/.test(text.trim()) || !Number.isInteger(value) || value < min || value > max)
    throw new Error(l('Number', min, max))
  return value
}
export async function select(api: ProjectApi, object: MapObject) {
  await api.call('map/activate-view', { view: object.view })
  await sharedOf(api.id).select(api, object.view, object.id)
  await look(api, object.view, object.doc, [object.id], 'Frame')
}
