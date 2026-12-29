import { defineTools } from '$lib/shell'

export default defineTools({
  'map/viewport-selection': {
    title: 'MAP_Select_Title',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Selection.svelte'),
  },
  'map/viewport-groups': {
    title: 'MAP_Select_Groups',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Groups.svelte'),
  },
})
