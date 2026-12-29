import { defineTools } from '$lib/shell'

defineTools({
  'map/edge': {
    title: 'MAP_EdgeEditor_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/ledges/supported'),
    load: () => import('./Session.svelte'),
  },
  'map/wall': {
    title: 'MAP_WallEditor_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/ledges/supported'),
    load: () => import('./Wall.svelte'),
  },
})
