import { defineTools } from '$lib/shell'

export default defineTools({
  'map/lists': {
    title: 'MAP_ToolWindow_Map_Lists',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./MapLists.svelte'),
    available: async (api) => (await api.call('map/list-files/kinds')).some((kind) => kind !== 'AiThreads'),
  },
  'map/ai-threads': {
    title: 'MAP_AiThreadInfo_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./AiThreads.svelte'),
    available: async (api) => (await api.call('map/list-files/kinds')).includes('AiThreads'),
  },
})
