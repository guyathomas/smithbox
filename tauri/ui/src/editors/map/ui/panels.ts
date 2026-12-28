import { viewportTools } from '$lib/viewport/panels/tools'
import { ApiError } from '$lib/api'
import { defineParts } from '$lib/props'
import { defineOverlays, definePanels, defineSaveCheck, defineTools, defineViews } from '$lib/shell'
import { withAnswer } from './files'
import { checkBeforeSave } from './save-check.svelte'

defineViews('map', {
  list: async (api) => (await api.call('map/views')).map(({ view }) => view),
  open: (api) => api.call('map/open-view'),
  restore: (api) => api.call('map/restore-view'),
  close: async (api, view) => {
    const isClosed = await withAnswer((answer) => api.startTask('map/close-view', { view, answer }).done)
    // The view stays, and nobody has to be told
    if (!isClosed) throw new ApiError({ code: 'Cancelled', message: 'Cancelled', details: null })
  },
  onactive: (api, view) => api.call('map/activate-view', { view }),
})
defineSaveCheck('map', checkBeforeSave)
defineParts({
  'map/field': () => import('./Field.svelte'),
  'map/object-link': () => import('./properties/ObjectLink.svelte'),
  'map/mask': () => import('./properties/AssetMask.svelte'),
})
defineOverlays({ 'map/save-check': { load: () => import('./SaveCheck.svelte') } })
defineTools({
  'map/history': {
    title: 'MAP_ToolWindow_History',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./History.svelte'),
  },
})

viewportTools('map')

export default definePanels({
  'map/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('./Viewports.svelte'),
  },
  'map/properties': {
    title: 'MAP_Window_Properties',
    dock: 'right',
    size: 0.28,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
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
