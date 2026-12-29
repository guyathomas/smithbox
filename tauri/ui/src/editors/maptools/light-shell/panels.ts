import { defineTools } from '$lib/shell'

export default defineTools({
  'map/light-shell': {
    title: 'MAP_LightShell_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    available: (api) => api.call('map/light-shell/supported'),
    load: () => import('./LightShell.svelte'),
  },
  'map/break-data': {
    title: 'MAP_BreakData_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: (api) => api.call('map/break-data/available'),
    load: () => import('./BreakData.svelte'),
  },
})
