import { defineTools } from '$lib/shell'

export default defineTools({
  'material/merge': {
    title: 'MAT_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
