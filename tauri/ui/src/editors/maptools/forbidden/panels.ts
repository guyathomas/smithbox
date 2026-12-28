import { defineTools } from '$lib/shell'
defineTools({
  'map/forbidden': {
    title: 'MAP_MfrEditor_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/forbidden/supported'),
    load: () => import('./Forbidden.svelte'),
  },
})
