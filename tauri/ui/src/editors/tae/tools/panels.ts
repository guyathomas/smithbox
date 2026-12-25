import { defineTools } from '$lib/shell'

export default defineTools({
  'tae/filters': {
    title: 'TAE_FiltersTool_Header',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Filters.svelte'),
  },
  'tae/history': {
    title: 'TAE_HistoryTool_Header',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./History.svelte'),
  },
  'tae/search': {
    title: 'EDITOR_Tool_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./SearchTool.svelte'),
  },
  'tae/mass-edit': {
    title: 'TAE_MassEditTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./mass-edit/MassEdit.svelte'),
  },
  'tae/reload-character': {
    title: 'COMMON_CharacterReloader_Title',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('$lib/game-link/CharacterReloader.svelte'),
  },
})
