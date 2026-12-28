import { defineParts } from '$lib/props'
import { definePanels, defineTools, defineViews } from '$lib/shell'
import { viewportTools } from '$lib/viewport/panels/tools'

defineViews('gparam', {
  list: async (api) => (await api.call('gparam/views')).views,
  open: (api) => api.call('gparam/view/open'),
  close: (api, view) => api.call('gparam/view/close', { view }),
  onactive: (api, view) => api.call('gparam/view/activate', { view }),
})

defineParts({ 'gparam-hsv': () => import('./HsvColor.svelte') })

viewportTools('gparam')

defineTools({
  'gparam/preview': {
    title: 'GPARAM_ToolWindow_View_Toggle_ViewportPreview',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Preview.svelte'),
  },
})

export default definePanels({
  'gparam/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'bottom',
    size: 0.4,
    closable: false,
    load: () => import('../viewport/Viewport.svelte'),
  },
  'gparam/files': {
    title: 'GPARAM_Editor_File_List',
    dock: 'left',
    size: 0.18,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'gparam/groups': {
    title: 'GPARAM_Editor_Group_List',
    dock: 'left',
    size: 0.18,
    closable: false,
    load: () => import('./GroupList.svelte'),
  },
  'gparam/fields': {
    title: 'GPARAM_Editor_Field_List',
    dock: 'left',
    size: 0.22,
    closable: false,
    load: () => import('./FieldList.svelte'),
  },
  'gparam/values': {
    title: 'GPARAM_Editor_Value_List',
    dock: 'center',
    closable: false,
    load: () => import('./ValueList.svelte'),
  },
})
