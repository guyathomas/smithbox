import { defineTools } from '$lib/shell'

export default defineTools({
  'map/obj-export': {
    title: 'MAP_MapExtraction_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./ObjExport.svelte'),
  },
})
