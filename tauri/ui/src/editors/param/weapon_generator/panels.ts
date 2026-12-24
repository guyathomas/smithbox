import { defineTools } from '$lib/shell'

defineTools({
  'param/weapon-generator': {
    title: 'PARAM_WeaponGenerator_Header',
    category: 'EDITOR_ToolCategory_Rows',
    load: () => import('./WeaponGenerator.svelte'),
  },
})
