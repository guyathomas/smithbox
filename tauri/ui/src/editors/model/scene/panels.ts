import { callApp } from '$lib/api'
import { defineTools } from '$lib/shell'

export default defineTools({
  'model/grids': {
    title: 'VIEWPORT_GridConfig_Header',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./Grids.svelte'),
  },
  'model/resources': {
    title: 'REND_Tool_Resource_Monitor',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./Resources.svelte'),
    available: async () =>
      !!(await callApp('settings/get', { keys: ['Developer_Enable_Tools'] })).Developer_Enable_Tools,
  },
  'model/rendering': {
    title: 'VIEWPORT_Rendering_Tool_Header',
    category: 'EDITOR_ToolCategory_Rendering',
    load: () => import('./Rendering.svelte'),
  },
})
