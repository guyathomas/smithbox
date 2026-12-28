import { defineTools } from '$lib/shell'
defineTools({
  'model/grass': {
    title: 'MODEL_GrassBuilder_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    available: (api) => api.call('model/grass/available'),
    load: () => import('./Grass.svelte'),
  },
})
