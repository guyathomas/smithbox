import { defineTools } from '$lib/shell'

export default defineTools({
  'material/search': {
    title: 'MAT_SearchTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'material/used-by': {
    title: 'MAT_UsedByTool_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./UsedBy.svelte'),
  },
  'material/shader': {
    title: 'MAT_ShaderTool_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Shader.svelte'),
  },
  'material/check': {
    title: 'MAT_CheckTool_Header',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./Check.svelte'),
  },
  'material/reload': {
    title: 'GAMELINK_Files_MaterialTitle',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./FileChecks.svelte'),
  },
})
