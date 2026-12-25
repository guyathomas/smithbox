import { defineParts } from '$lib/props'
import { definePanels, defineViews } from '$lib/shell'

defineViews('model', {
  list: async (api) => (await api.call('model/views')).map(({ view }) => view),
  open: (api) => api.call('model/view/open'),
  close: (api, view) => api.call('model/view/close', { view }),
  onactive: (api, view) => api.call('model/view/activate', { view }),
})

defineParts({ 'model/type': () => import('./Type.svelte') })

export default definePanels({
  'model/files': {
    title: 'MODEL_Window_Source_List',
    dock: 'left',
    size: 0.18,
    closable: false,
    load: () => import('./Files.svelte'),
  },
  'model/models': {
    title: 'MODEL_Window_File_List',
    dock: 'left',
    size: 0.14,
    closable: false,
    load: () => import('./Models.svelte'),
  },
  'model/contents': {
    title: 'MODEL_Window_Model_Contents',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./Contents.svelte'),
  },
  'model/properties': {
    title: 'MODEL_Window_Properties',
    dock: 'right',
    size: 0.28,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
