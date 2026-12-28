import { defineTools } from '$lib/shell'

defineTools({
  'param/categories': {
    title: 'PARAM_ListCat_Header',
    category: 'EDITOR_ToolCategory_Organization',
    load: () => import('./Categories.svelte'),
  },
})
