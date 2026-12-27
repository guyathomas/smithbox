import { defineTools } from '$lib/shell'

export default defineTools({
  'map/selection': {
    title: 'MAP_ToolWindow_Selection',
    category: 'EDITOR_ToolCategory_Selection',
    load: () => import('./Selection.svelte'),
  },
  'map/groups': {
    title: 'MAP_ToolWindow_Selection_Groups',
    category: 'EDITOR_ToolCategory_Selection',
    load: () => import('./Groups.svelte'),
  },
})
