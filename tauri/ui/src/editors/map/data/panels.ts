import { definePanels } from '$lib/shell'

export default definePanels({
  'map/data': {
    title: 'MAP_Window_Map_Data',
    dock: 'center',
    behind: 'map/viewport',
    open: false,
    load: () => import('./Data.svelte'),
  },
})
