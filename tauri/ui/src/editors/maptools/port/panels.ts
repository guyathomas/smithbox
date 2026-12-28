import { defineTools } from '$lib/shell'

export default defineTools({
  'map/port': {
    title: 'MAP_Port_Header',
    category: 'EDITOR_ToolCategory_Data',
    available: async (api) => (await api.call('map/port/projects')).pairs.length > 0,
    load: () => import('./Port.svelte'),
  },
})
