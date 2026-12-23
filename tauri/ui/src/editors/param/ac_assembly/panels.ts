import { defineTools } from '$lib/shell'

defineTools({
  'param/ac-assembly': {
    title: 'PARAM_AcAssembly_Header',
    category: 'EDITOR_ToolCategory_Rows',
    load: () => import('./AcAssembly.svelte'),
    available: (api) => api.call('param/ac-assembly/available'),
  },
})
