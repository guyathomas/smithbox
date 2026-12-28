import { definePanels, defineTools } from '$lib/shell'
import { viewportTools } from '$lib/viewport/panels/tools'
import '../ui/panels'

viewportTools('fx')
defineTools({
  'fx/preview': {
    title: 'FX_PreviewTool_Header',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./Preview.svelte'),
  },
})

export default definePanels({
  'fx/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('./Viewport.svelte'),
  },
})
