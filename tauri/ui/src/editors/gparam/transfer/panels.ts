import { defineTools } from '$lib/shell'

export default defineTools({
  'gparam/transfer': {
    title: 'GPARAM_Tools_Data_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./DataTransfer.svelte'),
  },
})
