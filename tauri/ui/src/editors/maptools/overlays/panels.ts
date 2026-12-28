import { defineTools } from '$lib/shell'

defineTools({
  'map/ruler': {
    title: 'MAP_Ruler_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./Ruler.svelte'),
  },
  'map/overlays': {
    title: 'MAP_ToolWindow_Viewport_Filters',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./Overlays.svelte'),
  },
})
