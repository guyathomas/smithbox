import { defineTools } from '$lib/shell'

export default defineTools({
  'map/extraction': {
    aliases: ['map/obj-export'],
    title: 'MAP_MapExtraction_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Extraction.svelte'),
  },
})
