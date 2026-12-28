import { ApiError } from '$lib/api'
import { defineParts } from '$lib/props'
import { defineOverlays, definePanels, defineSaveCheck, defineTools, defineViews, toolsIn } from '$lib/shell'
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
defineParts({
  'map/field': () => import('./parts/About.svelte'),
  'map/type': () => import('./parts/ShapeType.svelte'),
  'map/light-atlas': () => import('./parts/LightAtlas.svelte'),
  'map/asset-mask': () => import('./parts/AssetMask.svelte'),
})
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
    below: 'map/maps',
    size: 0.6,
    closable: false,
    load: () => import('./Contents.svelte'),
  },
  'map/viewport': {
    title: 'VIEWPORT_Window_Name',
    dock: 'center',
    closable: false,
    load: () => import('../scene/Viewports.svelte'),
  },
  'map/data': {
    title: 'MAP_Window_Map_Data',
    dock: 'bottom',
    size: 0.4,
    load: () => import('./data/Data.svelte'),
  },
  'map/properties': {
    title: 'MAP_Window_Properties',
    dock: 'right',
    size: 0.28,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
  'map/tools': toolsIn({ below: 'map/properties', size: 0.45 }),
})
