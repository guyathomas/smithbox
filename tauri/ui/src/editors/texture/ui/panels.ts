import { defineParts } from '$lib/props'
import { definePanels, defineViews } from '$lib/shell'

// Fields of params show it
defineParts({ 'texture/icon': () => import('../icon/Icon.svelte') })

defineViews('texture', {
  list: async (api) => (await api.call('texture/views')).map(({ view }) => view),
  open: (api) => api.call('texture/view/open'),
  close: (api, view) => api.call('texture/view/close', { view }),
  onactive: (api, view) => api.call('texture/view/activate', { view }),
})

export default definePanels({
  'texture/files': {
    title: 'TEXVIEW_Window_Container_List',
    dock: 'left',
    size: 0.18,
    closable: false,
    load: () => import('../movie/panels/Files.svelte'),
  },
  'texture/tpfs': {
    title: 'TEXVIEW_Window_File_List',
    dock: 'left',
    size: 0.13,
    closable: false,
    load: () => import('../movie/panels/Tpfs.svelte'),
  },
  'texture/textures': {
    title: 'TEXVIEW_Window_Texture_List',
    dock: 'left',
    size: 0.13,
    closable: false,
    load: () => import('../movie/panels/Textures.svelte'),
  },
  'texture/viewer': {
    title: 'TEXVIEW_Window_Viewer',
    dock: 'center',
    closable: false,
    load: () => import('../movie/panels/Viewer.svelte'),
  },
  'texture/properties': {
    title: 'TEXVIEW_Window_Properties',
    dock: 'right',
    size: 0.18,
    load: () => import('../movie/panels/Properties.svelte'),
  },
  'texture/layout': {
    title: 'TEXVIEW_Window_Layout',
    dock: 'right',
    behind: 'texture/properties',
    load: () => import('../layout/Layout.svelte'),
  },
})
