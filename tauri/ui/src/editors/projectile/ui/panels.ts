import { defineHistory, definePanels, defineTools } from '$lib/shell'
import { viewportTools } from '$lib/viewport/panels/tools'

defineHistory('projectile', { editor: 'param', view: 0 })
viewportTools('projectile')
defineTools({
  'projectile/playback': {
    title: 'PROJECTILE_Tool_Playback',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./Playback.svelte'),
  },
  'projectile/filters': {
    title: 'PROJECTILE_Tool_Simulation_Filters',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./Filters.svelte'),
  },
})

export default definePanels({
  'projectile/rows': {
    title: 'PROJECTILE_Window_List',
    dock: 'left',
    size: 0.21,
    closable: false,
    load: () => import('./Rows.svelte'),
  },
  'projectile/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('./Viewport.svelte'),
  },
  'projectile/properties': {
    title: 'PROJECTILE_Window_Properties',
    dock: 'right',
    size: 0.27,
    load: () => import('./Properties.svelte'),
  },
})
