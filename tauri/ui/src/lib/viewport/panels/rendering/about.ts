import { t } from '$lib/kit'
import type { LiveSettings } from '$lib/settings'
import type { ViewLight } from '../../../../bindings/ed-map/rendering'
import type { ViewportInfo, ViewportLook } from '../../../../bindings/sb-render/viewport_ui'

/** What the sections of the Rendering tool are about. */
export interface About {
  settings: LiveSettings
  /** The last picture. */
  look: ViewportLook | undefined
  info: ViewportInfo
  /** The light of the maps, in editors that have some or borrow one. */
  light: ViewLight | undefined
  /** The maps are those of the editor. */
  hasMaps: boolean
}

export const round = (value: number, digits: number) => String(Number(value.toFixed(digits)))

export const signed = (value: number) => (value < 0 ? '-' : '+') + Math.abs(value).toFixed(2)

/** `VIEWPORT_Rendering_...` */
export const text = (key: string, ...args: unknown[]) => t(`VIEWPORT_Rendering_${key}`, ...args)
