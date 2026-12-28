import { SvelteMap } from 'svelte/reactivity'
import { ApiError, useProject, type Event, type ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import { useViewport } from '$lib/viewport/panels/active.svelte'
import type { FaceCamera, FaceCameraAction, FacePicture, ViewportId } from '../../../bindings/ed-facegen/viewport'
import { outdatedFor } from '../ui/shared.svelte'

export const angles = [
  ['Front', 'ArrowCircleUp'],
  ['ThreeQuarter', 'LocationArrow'],
  ['Profile', 'ArrowCircleRight'],
  ['Back', 'ArrowCircleDown'],
] as const
export const bodies = ['Wearer', 'Male', 'Female'] as const
export const l = (key: string, ...args: unknown[]) => t('FACEGEN_' + key, ...args)
export const speedLabel = (speed: number) => l('Camera_Turntable_Speed').replace('%.0f', Math.round(speed).toString())

/** Changes to geometry and source textures need fresh models. A slider
 * or a colour only changes the active private copy. */
export const redraw = (project: number) => (event: Event, last: FacePicture | undefined) => {
  if (event.kind === 'settings-changed') {
    if (
      !event.keys.length ||
      event.keys.some(
        (k) => k === 'Viewport_Enable_Model_Masks' || k === 'Viewport_Enable_Texturing' || k.startsWith('GFX_'),
      )
    )
      return 'reload' as const
    return event.keys.some(
      (k) =>
        k === 'FaceGenEditor_Body' ||
        k === 'FaceGenEditor_Apply_Shape' ||
        k.startsWith('Viewport_Map_') ||
        k.startsWith('Viewport_GI_') ||
        k.startsWith('Viewport_Environment_') ||
        k === 'Viewport_Render_Mode',
    )
  }
  return outdatedFor(project)(event, last)
}

export class Preview {
  camera = $state.raw<FaceCamera>()
  picture = $state.raw<FacePicture>()
  error = $state.raw<ApiError>()
  private request = 0
  constructor(
    private api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}
  async send(action?: FaceCameraAction) {
    const number = ++this.request
    try {
      const answer = action
        ? await this.api.call('facegen/viewport/control', { viewport: this.viewport, action })
        : await this.api.call('facegen/viewport/camera', this.viewport)
      if (number === this.request) {
        this.camera = answer
        this.error = undefined
      }
    } catch (e) {
      if (number === this.request) this.error = ApiError.from(e)
    }
  }
}

const previews = new SvelteMap<string, Preview>()
const key = (api: ProjectApi, id: ViewportId) => JSON.stringify([api.id, id])

export function mountPreview(
  api: ProjectApi,
  read: () => ViewportId | undefined,
  picture: () => FacePicture | undefined,
) {
  const active = $derived.by(() => {
    const id = read()
    if (id !== undefined) return new Preview(api, id)
  })
  $effect(() => {
    const current = active
    if (!current) return
    const name = key(api, current.viewport)
    previews.set(name, current)
    void current.send()
    return () => {
      if (previews.get(name) === current) previews.delete(name)
    }
  })
  $effect(() => {
    if (active) active.picture = picture()
  })
  return {
    get active() {
      return active
    },
  }
}

export function usePreview() {
  const api = useProject()
  const view = useViewport()
  return {
    get active() {
      const id = view.id
      if (id !== undefined) return previews.get(key(api, id))
    },
  }
}
