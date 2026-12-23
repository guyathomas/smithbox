import { definePanels } from '$lib/shell'
import { panels } from '$lib/shell/define'
import lists from '../ui_shell_lists/panels'

// Panels of one side stand in the order they are defined, and the groups are between the params and the rows
panels.delete('param/rows')

export default definePanels({
  'param/tables': {
    title: 'PARAM_Window_Tables',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./TableList.svelte'),
  },
  'param/rows': { ...lists['param/rows'], size: 0.25 },
})
