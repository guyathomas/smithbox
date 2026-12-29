import { defineTools } from '$lib/shell'

defineTools({
  'map/create': {
    title: 'MAP_ToolWindow_Create',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Create.svelte'),
  },
})
