import { defineTools } from '$lib/shell'

defineTools({
  'map/prefab': {
    title: 'MAP_Prefabs_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/prefab/supported'),
    load: () => import('./Prefab.svelte'),
  },
})
