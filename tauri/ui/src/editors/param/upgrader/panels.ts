import { defineMenus, defineTools } from '$lib/shell'

defineMenus({ editor: 'param', notice: () => import('./Notice.svelte') })

export default defineTools({
  'param/upgrader': {
    title: 'PARAM_Upgrader_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Upgrader.svelte'),
  },
})
