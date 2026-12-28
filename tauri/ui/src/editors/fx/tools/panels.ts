import { defineTools } from '$lib/shell'

export default defineTools({
  'fx/search': {
    title: 'FX_SearchTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'fx/references': {
    title: 'FX_ReferencesTool_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./References.svelte'),
  },
  'fx/resources': {
    title: 'FX_ResourcesTool_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./Resources.svelte'),
  },
  'fx/reload': {
    title: 'GAMELINK_Files_FxTitle',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./FileChecks.svelte'),
  },
})
