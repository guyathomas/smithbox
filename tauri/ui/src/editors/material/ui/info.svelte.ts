import { resource } from '$lib/api'
import type { MaterialInfo } from '../../../bindings/ed-material/analysis'
import type { Materials } from './shared.svelte'

/** What is known about the selected material as a whole. Call it while the component is made. */
export const useInfo = (materials: Materials) =>
  resource<MaterialInfo | undefined>(
    async () => {
      const file = materials.panel?.file
      return file == null ? undefined : materials.api.call('material/file', { file })
    },
    { outdated: materials.isOutdated },
  )
