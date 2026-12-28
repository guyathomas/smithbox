import { defineTools } from '$lib/shell'

export default defineTools({
  'esd/merge': {
    title: 'ESD_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
