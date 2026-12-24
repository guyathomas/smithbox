import { defineTools } from '$lib/shell'

export default defineTools({
  'param/event-flags': {
    title: 'EVENTFLAG_Tool_Header',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('./EventFlags.svelte'),
  },
})
