import { defineTools } from '$lib/shell'

defineTools({
  'map/transform': {
    title: 'MAP_ToolWindow_Transform',
    category: 'EDITOR_ToolCategory_Placement',
    load: () => import('./Transform.svelte'),
  },
  'map/duplicate': {
    title: 'MAP_ToolWindow_Duplicate',
    category: 'EDITOR_ToolCategory_Placement',
    load: () => import('./Duplicate.svelte'),
  },
  'map/property-actions': {
    title: 'MAP_ToolWindow_Property_Actions',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Properties.svelte'),
  },
})
