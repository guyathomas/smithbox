import { definePanels, defineViews } from '$lib/shell'

defineViews('fx', {
  list: (api) => api.call('fx/views'),
  open: (api) => api.call('fx/view/open'),
  close: (api, view) => api.call('fx/view/close', { view }),
  onactive: (api, view) => api.call('fx/view/activate', { view }),
})

export default definePanels({
  'fx/effects': {
    title: 'FX_Window_Effect_List',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./EffectList.svelte'),
  },
})
