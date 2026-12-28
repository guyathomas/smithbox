import { defineTools } from '$lib/shell'

export default defineTools({
  'emevd/merge': {
    title: 'EMEVD_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
