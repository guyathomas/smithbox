import { defineTools } from '$lib/shell'

export default defineTools({
  'map/navigation': {
    title: 'MAP_Navigation_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Navigation.svelte'),
  },
})
