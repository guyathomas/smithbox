import { defineTools } from '$lib/shell'

export default defineTools({
  'map/search': {
    title: 'EDITOR_Tool_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./SearchTool.svelte'),
  },
  'map/mass-edit': {
    title: 'MAP_MassEditTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./MassEdit.svelte'),
  },
})
