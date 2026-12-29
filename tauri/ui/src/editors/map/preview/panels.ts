import { defineTools } from '$lib/shell'

defineTools({
  'map/animations': {
    title: 'MAP_AnimationBrowser_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./AnimationTool.svelte'),
  },
})
