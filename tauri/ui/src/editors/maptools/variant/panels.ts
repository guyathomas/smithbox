import { defineTools } from '$lib/shell'
export default defineTools({
  'map/variant': {
    title: 'MODEL_VariantTool_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/variant/supported'),
    load: () => import('./MapVariant.svelte'),
  },
})
