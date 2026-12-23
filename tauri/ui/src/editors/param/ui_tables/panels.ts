import { definePanels, defineViews } from '$lib/shell'
import { panels, views } from '$lib/shell/define'
import lists from '../ui_shell_lists/panels'

// The search for groups is one more that a new view must not take over from a closed one with its number
const how = views.get('param')
if (how) {
  defineViews('param', {
    ...how,
    open: async (api) => {
      const view = await how.open(api)
      await api.call('param/table/search', { view, text: '' })
      return view
    },
  })
}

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
