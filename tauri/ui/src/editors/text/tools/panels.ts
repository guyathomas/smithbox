import { defineTools } from '$lib/shell'

export default defineTools({
  'text/search': {
    title: 'TEXT_Tools_Text_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'text/replace': {
    title: 'TEXT_Tools_Text_Replacement',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Replace.svelte'),
  },
  'text/sync': {
    title: 'TEXT_Tools_Language_Sync',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Sync.svelte'),
  },
  'text/transfer': {
    title: 'TEXT_Tools_Header_Data_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Transfer.svelte'),
  },
  'text/merge': {
    title: 'TEXT_Tools_Text_Merge',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
  'text/coverage': {
    title: 'TEXT_Tools_Translation_Coverage',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./Coverage.svelte'),
  },
  'text/reload': {
    title: 'GAMELINK_Files_TextTitle',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./FileChecks.svelte'),
  },
})
