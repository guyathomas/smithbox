import { defineTools } from '$lib/shell'

export default defineTools({
  'tae/merge': {
    title: 'TAE_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
