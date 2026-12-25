import { defineTools } from '$lib/shell'

export default defineTools({
  'model/search': {
    title: 'EDITOR_Tool_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./SearchTool.svelte'),
  },
  'model/mass-edit': {
    title: 'MODEL_MassEditTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./MassEdit.svelte'),
  },
})
