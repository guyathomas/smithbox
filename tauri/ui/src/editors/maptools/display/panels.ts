import { defineTools } from '$lib/shell'

defineTools({
  'map/display': {
    title: 'MAP_DisplayGroups_Header',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Display.svelte'),
  },
})
