import { definePanels, defineTools, defineViews } from '$lib/shell'
import { viewsOf } from './views'

defineViews('hkx', viewsOf('hkx'))

defineTools({
  'hkx/reload-character': {
    title: 'COMMON_CharacterReloader_Title',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('$lib/game-link/CharacterReloader.svelte'),
  },
})

export default definePanels({
  'hkx/categories': {
    title: 'HAVOK_Window_Category_List',
    dock: 'left',
    size: 0.12,
    load: () => import('./Categories.svelte'),
  },
  'hkx/binders': {
    title: 'HAVOK_Window_Binder_List',
    dock: 'left',
    size: 0.18,
    closable: false,
    load: () => import('./Binders.svelte'),
  },
  'hkx/files': {
    title: 'HAVOK_Window_File_List',
    dock: 'left',
    size: 0.18,
    closable: false,
    load: () => import('./Files.svelte'),
  },
  'hkx/contents': {
    title: 'HAVOK_Window_Contents',
    dock: 'center',
    closable: false,
    load: () => import('./Contents.svelte'),
  },
})
