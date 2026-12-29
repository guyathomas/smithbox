import { defineTools } from '$lib/shell'

export default defineTools({
  'map/asset-transfer': {
    aliases: ['map/part-transfer', 'map/texture-transfer'],
    title: 'MAP_ToolWindow_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./AssetTransfer.svelte'),
  },
})
