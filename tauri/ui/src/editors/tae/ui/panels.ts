import { definePanels, defineSaveCheck, defineViews } from '$lib/shell'
import { checkBeforeSave } from './save-check'

defineViews('tae', {
  list: async (api) => (await api.call('tae/views')).map(({ view }) => view),
  open: (api) => api.call('tae/view/open'),
  close: (api, view) => api.call('tae/view/close', { view }),
  onactive: (api, view) => api.call('tae/view/activate', { view }),
})

defineSaveCheck('tae', checkBeforeSave)

export default definePanels({
  'tae/sources': {
    title: 'TAE_SourceWindow_List_Header',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./SourceList.svelte'),
  },
  'tae/time-acts': {
    title: 'TAE_SelectionWindow_List_Header',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./TimeActList.svelte'),
  },
  'tae/animations': {
    title: 'TAE_SelectionWindow_Animation_Header',
    dock: 'center',
    closable: false,
    load: () => import('./AnimationList.svelte'),
  },
})
