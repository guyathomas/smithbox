import { defineTools } from '$lib/shell'

defineTools({
  'param/pin-groups': {
    title: 'PARAM_PinGroups_Header',
    category: 'EDITOR_ToolCategory_Organization',
    load: () => import('./PinGroups.svelte'),
  },
})
