import { defineTools } from '$lib/shell'

export default defineTools({
  'map/asset-transfer': {
    title: 'MAP_ToolWindow_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./AssetTransfer.svelte'),
  },
})
