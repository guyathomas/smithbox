import { t } from '$lib/kit'
import { MouseLook } from '$lib/viewport/canvas/mouse-look'
import { keyText } from '$lib/shell'
import type { Info } from '../../../bindings/ed-maptools/first-person'

export const l = (key: string, ...args: unknown[]) => t('MAP_FirstPerson_' + key, ...args)
export const releaseKey = () => keyText('MapEditor_FirstPerson_Release') ?? 'Esc'

/** One endpoint for each mounted map view. The viewport and the tools panel have separate lifetimes. */
export class WalkView {
  readonly look = new MouseLook()
  current = $state.raw<Info>()
}
