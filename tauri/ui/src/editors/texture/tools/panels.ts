import { defineTools } from '$lib/shell'

export default defineTools({
  'texture/transfer': {
    title: 'TEXVIEW_Tool_Data_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Transfer.svelte'),
  },
})
