import { definePanels, defineViews } from '$lib/shell'

defineViews('emevd', {
  list: async (api) => (await api.call('emevd/views')).views,
  open: (api) => api.call('emevd/view/open'),
  close: (api, view) => api.call('emevd/view/close', { view }),
  onactive: (api, view) => api.call('emevd/view/activate', { view }),
})

export default definePanels({
  'emevd/files': {
    title: 'EMEVD_Window_Files',
    dock: 'left',
    size: 0.15,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'emevd/events': {
    title: 'EMEVD_Window_Events',
    dock: 'left',
    size: 0.17,
    closable: false,
    load: () => import('./EventList.svelte'),
  },
  'emevd/script': {
    title: 'EMEVD_Window_Script',
    dock: 'center',
    closable: false,
    load: () => import('./Script.svelte'),
  },
  'emevd/code': {
    title: 'EMEVD_Window_Code',
    dock: 'center',
    behind: 'emevd/script',
    load: () => import('../tools/Code.svelte'),
  },
  'emevd/properties': {
    title: 'EMEVD_Window_Properties',
    dock: 'right',
    size: 0.25,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
