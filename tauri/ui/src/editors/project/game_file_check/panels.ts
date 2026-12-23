import { defineOverlays } from '$lib/shell'

export default defineOverlays({
  'project/game-file-check': { load: () => import('./GameFileCheck.svelte') },
})
