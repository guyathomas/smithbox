import { defineParts } from '$lib/props'
import { defineTools } from '$lib/shell'

defineParts({ 'param/map-link': () => import('./MapLink.svelte') })

/** The slots and the placement of a row are in the panel of the fields. */
export default defineTools({
  'param/map-pattern': {
    title: 'PARAM_MapPattern_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./MapPattern.svelte'),
    available: async (api) => (await api.call('map/patterns')) !== null,
  },
})
