import type { ProjectApi } from '$lib/api'
import { defineTools } from '$lib/shell'

const hasMovies = (api: ProjectApi) => api.call('texture/movies/any')

export default defineTools({
  'texture/transfer': {
    title: 'TEXVIEW_Tool_Data_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Transfer.svelte'),
  },
  'texture/scaleform-configuration': {
    title: 'TEXVIEW_ScaleformConfig_Header',
    category: 'TEXVIEW_ToolCategory_GFX',
    available: hasMovies,
    load: () => import('./ScaleformConfiguration.svelte'),
  },
  'texture/item-icon-injector': {
    title: 'TEXVIEW_IconInjector_Header',
    category: 'TEXVIEW_ToolCategory_GFX',
    available: hasMovies,
    load: () => import('./ItemIconInjector.svelte'),
  },
  'texture/reload': {
    title: 'GAMELINK_Files_ScaleformTitle',
    category: 'TEXVIEW_ToolCategory_GFX',
    available: hasMovies,
    load: () => import('./FileChecks.svelte'),
  },
})
