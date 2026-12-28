import { defineTools } from '$lib/shell'

export default defineTools({
  'gparam/merge': {
    title: 'GPARAM_Merge_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Merge.svelte'),
  },
})
