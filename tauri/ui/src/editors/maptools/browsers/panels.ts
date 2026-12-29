import { defineTools } from '$lib/shell'

defineTools({
  'map/models': {
    title: 'MAP_ModelBrowser_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Models.svelte'),
  },
  'map/identifiers': {
    title: 'MAP_ToolWindow_Entity_Ids',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Identifiers.svelte'),
  },
  'map/connections': {
    title: 'MAP_Connections_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/browser/connections-supported'),
    load: () => import('./Connections.svelte'),
  },
  'map/vanilla': {
    title: 'MAP_ToolWindow_Vanilla_Compare',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Vanilla.svelte'),
  },
  'map/world-reloader': {
    title: 'MAP_WorldReloader_Header',
    category: 'EDITOR_ToolCategory_General',
    available: async (api) => (await api.call('game-link/state')).offersWorldReload,
    load: () => import('./WorldReloader.svelte'),
  },
})
