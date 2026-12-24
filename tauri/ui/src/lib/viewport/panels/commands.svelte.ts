import { callApp, resource, type Event } from '$lib/api'
import type { ViewportChange } from '../../../bindings/contract'
import type { ViewportId } from '../../../bindings/sb-render/presenter'
import type { CameraChange, CameraState } from '../../../bindings/sb-render/viewport_ui'

/** What makes an answer about a viewport outdated. */
export const changes = (viewport: () => ViewportId, change: ViewportChange) => (event: Event) =>
  event.kind === 'viewport-changed' && event.viewport === viewport() && event.change === change

export const info = (viewport: () => ViewportId) =>
  resource(() => callApp('viewport/info', viewport()), { outdated: () => false })

export interface LiveCamera {
  /** Undefined until it is there. */
  readonly value: CameraState | undefined
  change(change: CameraChange): Promise<void>
}

/** The camera of a viewport, as it was at the last picture. Call it while a component is made. */
export function liveCamera(viewport: () => ViewportId): LiveCamera {
  const answer = resource(() => callApp('viewport/camera', viewport()), { outdated: changes(viewport, 'Camera') })
  return {
    get value() {
      return answer.value
    },
    async change(change) {
      await callApp('viewport/set-camera', { viewport: viewport(), change })
    },
  }
}
