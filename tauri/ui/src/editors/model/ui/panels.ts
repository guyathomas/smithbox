import { viewportTools } from '$lib/viewport/panels/tools'
import { defineParts } from '$lib/props'
import { definePanels, defineTools, defineViews } from '$lib/shell'

defineViews('model', {
  list: async (api) => (await api.call('model/views')).map(({ view }) => view),
  open: (api) => api.call('model/view/open'),
  restore: (api) => api.call('model/view/restore'),
  close: (api, view) => api.call('model/view/close', { view }),
  onactive: (api, view) => api.call('model/view/activate', { view }),
})

defineParts({
  'model/type': () => import('./Type.svelte'),
  'model/frame-edge': () => import('./FrameEdge.svelte'),
})

viewportTools('model')
defineTools({
  'model/display-rotation': {
    title: 'MODEL_ToolWindow_View_Toggle_Display_Rotation',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./DisplayRotation.svelte'),
  },
})

export default definePanels({
  'model/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('./Viewport.svelte'),
  },
  'model/files': {
    title: 'MODEL_Window_Source_List',
    dock: 'left',
    size: 0.14,
    closable: false,
    load: () => import('./Files.svelte'),
  },
  'model/models': {
    title: 'MODEL_Window_File_List',
    dock: 'left',
    size: 0.12,
    closable: false,
    load: () => import('./Models.svelte'),
  },
  'model/contents': {
    title: 'MODEL_Window_Model_Contents',
    dock: 'left',
    size: 0.16,
    closable: false,
    load: () => import('./Contents.svelte'),
  },
  'model/properties': {
    title: 'MODEL_Window_Properties',
    dock: 'right',
    size: 0.23,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
