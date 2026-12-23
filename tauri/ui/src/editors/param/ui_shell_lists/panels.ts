import { definePanels, defineViews } from '$lib/shell'

defineViews('param', {
  list: async (api) => (await api.call('param/views')).map((info) => info.view),
  open: async (api) => {
    const view = await api.call('param/view/open')
    // It can have the number of a view that was closed with a search
    await api.call('param/params/search', { view, text: '' })
    return view
  },
  close: (api, view) => api.call('param/view/close', { view }),
  onactive: (api, view) => api.call('param/view/activate', { view }),
  sharedHistory: true,
})

export default definePanels({
  'param/params': {
    title: 'PARAM_Window_Params',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./ParamList.svelte'),
  },
  'param/rows': {
    title: 'PARAM_Window_Rows',
    dock: 'left',
    size: 0.3,
    closable: false,
    load: () => import('./RowList.svelte'),
  },
  'param/history': {
    title: 'PARAM_EditHistory_Header',
    dock: 'right',
    size: 0.25,
    open: false,
    shared: true,
    load: () => import('./History.svelte'),
  },
})
