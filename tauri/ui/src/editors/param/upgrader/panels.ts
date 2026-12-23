import { defineTools } from '$lib/shell'

export default defineTools({
  'param/upgrader': {
    title: 'PARAM_Upgrader_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Upgrader.svelte'),
  },
})
