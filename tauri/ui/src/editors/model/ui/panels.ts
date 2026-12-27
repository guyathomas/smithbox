import { defineParts } from '$lib/props'
import { definePanels, defineViews, toolsIn } from '$lib/shell'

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
    below: 'model/files',
    size: 0.2,
    closable: false,
    load: () => import('./Models.svelte'),
  },
  'model/contents': {
    title: 'MODEL_Window_Model_Contents',
    dock: 'left',
    below: 'model/models',
    size: 0.5,
    closable: false,
    load: () => import('./Contents.svelte'),
  },
  'model/viewport': {
    title: 'VIEWPORT_Window_Name',
    dock: 'center',
    closable: false,
    load: () => import('../scene/Viewport.svelte'),
  },
  'model/properties': {
    title: 'MODEL_Window_Properties',
    dock: 'right',
    size: 0.26,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
  'model/tools': toolsIn({ below: 'model/properties', size: 0.45 }),
})
