import { definePanels } from '$lib/shell'

import { viewportTools } from '$lib/viewport/panels/tools'
viewportTools('animation')
export default definePanels({
  'animation/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('../viewport/Viewport.svelte'),
  },
  'animation/models': {
    title: 'ANIM_Window_Characters',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./Models.svelte'),
  },
  'animation/clips': {
    title: 'ANIM_Window_Clips',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./Clips.svelte'),
  },
  'animation/timeline': {
    title: 'ANIM_Window_Timeline',
    dock: 'bottom',
    size: 0.4,
    load: () => import('./Timeline.svelte'),
  },
})
