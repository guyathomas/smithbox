import { ApiError } from '$lib/api'
import { defineOverlays, definePanels, defineSaveCheck, defineTools, defineViews } from '$lib/shell'
import { withAnswer } from './files'
import { checkBeforeSave } from './save-check.svelte'

defineViews('map', {
  list: async (api) => (await api.call('map/views')).map(({ view }) => view),
  open: (api) => api.call('map/open-view'),
  close: async (api, view) => {
    const isClosed = await withAnswer((answer) => api.startTask('map/close-view', { view, answer }).done)
    // The view stays, and nobody has to be told
    if (!isClosed) throw new ApiError({ code: 'Cancelled', message: 'Cancelled', details: null })
  },
  onactive: (api, view) => api.call('map/activate-view', { view }),
})
defineSaveCheck('map', checkBeforeSave)
defineOverlays({ 'map/save-check': { load: () => import('./SaveCheck.svelte') } })
defineTools({
  'map/history': {
    title: 'MAP_ToolWindow_History',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./History.svelte'),
  },
})

export default definePanels({
  'map/maps': {
    title: 'MAP_Window_Map_List',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./Maps.svelte'),
  },
  'map/contents': {
    title: 'MAP_Window_Map_Contents',
    dock: 'left',
    size: 0.22,
    closable: false,
    load: () => import('./Contents.svelte'),
  },
})
