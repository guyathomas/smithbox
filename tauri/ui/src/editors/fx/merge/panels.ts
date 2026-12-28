import { defineTools } from '$lib/shell'

export default defineTools({
  'fx/merge': {
    title: 'FX_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
