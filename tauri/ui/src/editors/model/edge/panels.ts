import { defineTools } from '$lib/shell'

defineTools({
  'model/edge': {
    title: 'MODEL_EdgeEditor_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    available: (api) => api.call('model/edge/supported'),
    load: () => import('./Edge.svelte'),
  },
})
