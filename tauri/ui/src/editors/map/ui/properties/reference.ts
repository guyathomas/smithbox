import type { EntityInfo } from '../../../../bindings/ed-map/entities'
import type { MapSettings } from '../shared.svelte'

/** A navigation target in this map session. Names alone may be duplicated,
 * case-folded or contain a slash. */
export type ObjectLink = {
  info: EntityInfo
  view: number
  label: string | null
}

export function objectTitle(info: EntityInfo, settings: MapSettings) {
  const values = settings.values
  return (
    [
      values.MapEditor_Properties_Display_Reference_Name ? info.name : '',
      values.MapEditor_Properties_Display_Reference_Entity_ID ? info.entityId : '',
      values.MapEditor_Properties_Display_Reference_Alias ? info.alias : '',
    ]
      .filter((value) => value !== '' && value != null)
      .join(' · ') || info.shownName
  )
}
