import { defineTools } from '$lib/shell'

export default defineTools({
  'param/delta-patcher': {
    title: 'PARAM_DeltaPatcher_Header_Patcher',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Patches.svelte'),
  },
})
