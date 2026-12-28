import { defineParts } from '$lib/props'
import { definePanels, defineSaveCheck, defineViews } from '$lib/shell'
import { viewportTools } from '$lib/viewport/panels/tools'
import { checkBeforeSave } from './save-check'

defineViews('tae', {
  list: async (api) => (await api.call('tae/views')).map(({ view }) => view),
  open: (api) => api.call('tae/view/open'),
  restore: (api) => api.call('tae/view/restore'),
  close: (api, view) => api.call('tae/view/close', { view }),
  onactive: (api, view) => api.call('tae/view/activate', { view }),
})

defineSaveCheck('tae', checkBeforeSave)
viewportTools('tae')
defineParts({ 'tae/vanilla': () => import('./Vanilla.svelte') })

export default definePanels({
  'tae/sources': {
    title: 'TAE_SourceWindow_List_Header',
    dock: 'left',
    size: 0.13,
    closable: false,
    load: () => import('./SourceList.svelte'),
  },
  'tae/time-acts': {
    title: 'TAE_SelectionWindow_List_Header',
    dock: 'left',
    size: 0.13,
    closable: false,
    load: () => import('./TimeActList.svelte'),
  },
  'tae/animations': {
    title: 'TAE_SelectionWindow_Animation_Header',
    dock: 'left',
    size: 0.16,
    closable: false,
    load: () => import('./AnimationList.svelte'),
  },
  'tae/graph': {
    title: 'TAE_FiltersTool_Graph_Header',
    dock: 'bottom',
    size: 0.45,
    closable: false,
    load: () => import('./Graph.svelte'),
  },
  'tae/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('../viewport/Viewport.svelte'),
  },
  'tae/properties': {
    title: 'TAE_PropertiesWindow_List_Header',
    dock: 'right',
    size: 0.22,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
