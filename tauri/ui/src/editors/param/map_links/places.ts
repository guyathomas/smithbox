import { ApiError, type ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import { navigate } from '$lib/shell'
import type { AttachRow } from '../../../bindings/ed-map/param-links'

const find = async (api: ProjectApi, attach: AttachRow) =>
  (await api.startTask('map/attach-point/find', { row: attach.row }).done).region

const missing = ({ entityId, tile }: AttachRow) =>
  new ApiError({ code: 'NotFound', message: t('PARAM_MapPlacement_No_Region_Log', entityId, tile), details: null })

/** Loads the map with the region of an attach point and selects it. Without a region it loads the tile that the row names. */
export async function viewAttachPoint(api: ProjectApi, attach: AttachRow) {
  const region = await find(api, attach)
  if (region) return navigate(`map/select/${region.map}/${region.name}/Region`, api.id)
  if (attach.tiles.includes(attach.tile)) await navigate(`map/load/${attach.tile}`, api.id)
  throw missing(attach)
}

/** Loads a small base as a session with this variation has it. */
export const openBase = (api: ProjectApi, map: string, variation: number) =>
  navigate(`map/sessionpreview/${map}/${variation}`, api.id)

/** Shows a small base at the region of an attach point. */
export async function previewInPlace(api: ProjectApi, attach: AttachRow, map: string, variation: number) {
  const region = await find(api, attach)
  if (!region) throw missing(attach)
  await navigate(`map/placebase/${map}/${region.map}/${region.name}`, api.id)
  await openBase(api, map, variation)
}
