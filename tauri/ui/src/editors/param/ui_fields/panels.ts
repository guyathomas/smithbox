import { definePanels } from '$lib/shell'

export default definePanels({
  'param/fields': { title: 'PARAM_FieldWindow_Title', dock: 'center', load: () => import('./FieldList.svelte') },
})
