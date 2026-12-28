import { defineTools } from '$lib/shell'

export default defineTools({
  'param/merge': {
    title: 'PARAM_Merger_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
