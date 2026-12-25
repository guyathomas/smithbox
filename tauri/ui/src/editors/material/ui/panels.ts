import { defineParts } from '$lib/props'
import { definePanels, defineViews } from '$lib/shell'

defineViews('material', {
  list: async (api) => (await api.call('material/views')).map(({ view }) => view),
  open: (api) => api.call('material/view/open'),
  close: (api, view) => api.call('material/view/close', { view }),
  onactive: (api, view) => api.call('material/view/activate', { view }),
})

defineParts({
  'material-entry': () => import('./parts/Entry.svelte'),
  'material-uses': () => import('./parts/Uses.svelte'),
  'material-fix-key': () => import('./parts/FixKey.svelte'),
  'material-texture': () => import('./parts/Texture.svelte'),
  'material-type': () => import('./parts/TypeName.svelte'),
})

export default definePanels({
  'material/containers': {
    title: 'MAT_Window_Container_List',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./ContainerList.svelte'),
  },
  'material/files': {
    title: 'MAT_Window_File_List',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'material/parameters': {
    title: 'MAT_Window_Parameters',
    dock: 'center',
    closable: false,
    load: () => import('./Parameters.svelte'),
  },
  'material/textures': {
    title: 'MAT_Window_Textures',
    dock: 'right',
    size: 0.26,
    closable: false,
    load: () => import('./Textures.svelte'),
  },
})
