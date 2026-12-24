import { definePanels, defineViews } from '$lib/shell'

defineViews('esd', {
  list: async (api) => (await api.call('esd/views')).views,
  open: (api) => api.call('esd/view/open'),
  close: (api, view) => api.call('esd/view/close', { view }),
  onactive: (api, view) => api.call('esd/view/activate', { view }),
})

export default definePanels({
  'esd/files': {
    title: 'ESD_Window_Files',
    dock: 'left',
    size: 0.17,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'esd/machines': {
    title: 'ESD_Window_Machines',
    dock: 'left',
    size: 0.15,
    closable: false,
    load: () => import('./MachineList.svelte'),
  },
  'esd/states': {
    title: 'ESD_Window_States',
    dock: 'center',
    closable: false,
    load: () => import('./States.svelte'),
  },
  'esd/code': {
    title: 'ESD_Window_Code',
    dock: 'center',
    behind: 'esd/states',
    load: () => import('../tools/Code.svelte'),
  },
  'esd/properties': {
    title: 'ESD_Window_Properties',
    dock: 'right',
    size: 0.25,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
