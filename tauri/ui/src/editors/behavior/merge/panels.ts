import { defineTools } from '$lib/shell'

export default defineTools({
  'behavior/merge': {
    title: 'HAVOK_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
