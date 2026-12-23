import { defineMenus, defineTools } from '$lib/shell'
import { comparisonMenu } from './menus'

defineMenus({
  editor: 'param',
  more: [{ label: 'PARAM_Tools_Header_Tools', items: ({ api, view }) => (api ? [comparisonMenu(api, view)] : []) }],
})

export default defineTools({
  'param/data-finders': {
    title: 'PARAM_Tools_Header_Data_Finders',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Finders.svelte'),
  },
  'param/modified-filter': {
    title: 'PARAM_ModifiedFilter_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./ModifiedFilter.svelte'),
  },
  'param/comparison': {
    title: 'PARAM_Comparison_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Comparison.svelte'),
  },
})
