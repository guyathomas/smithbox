import { defineTools } from '$lib/shell'

export default defineTools({
  'sound/search': {
    title: 'SOUND_Search_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
})
