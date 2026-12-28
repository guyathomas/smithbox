import { defineTools } from '$lib/shell'

defineTools({
  'map/visibility': {
    title: 'MAP_ToolWindow_Visibility',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./Visibility.svelte'),
  },
  'map/session-preview': {
    title: 'MAP_ToolWindow_Session_Preview',
    category: 'EDITOR_ToolCategory_Preview',
    available: (api) => api.call('map/visibility/session-supported'),
    load: () => import('./Session.svelte'),
  },
})
