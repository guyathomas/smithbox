import { defineTools } from '$lib/shell'

export default defineTools({
  'gparam/search': {
    title: 'EDITOR_Tool_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./SearchTool.svelte'),
  },
  'gparam/mass-edit': {
    title: 'GPARAM_MassEditTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./MassEdit.svelte'),
  },
})
