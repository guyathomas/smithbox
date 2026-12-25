import { defineTools } from '$lib/shell'

export default defineTools({
  'lua/search': {
    title: 'LUA_Tool_Global_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'lua/outline': {
    title: 'LUA_Tool_Act_Outline',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./Outline.svelte'),
  },
})
