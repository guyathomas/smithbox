import { definePanels, defineTools, defineViews } from '$lib/shell'
import { viewsOf } from '../../hkx/ui/views'

defineViews('behavior', viewsOf('behavior'))

defineTools({
  'behavior/reload-character': {
    title: 'COMMON_CharacterReloader_Title',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('$lib/game-link/CharacterReloader.svelte'),
  },
})

export default definePanels({
  'behavior/categories': {
    title: 'HAVOK_Window_Behavior_Categories',
    dock: 'left',
    size: 0.12,
    load: () => import('./Categories.svelte'),
  },
  'behavior/files': {
    title: 'HAVOK_Window_File_List',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('../../hkx/ui/Files.svelte'),
  },
  'behavior/contents': {
    title: 'HAVOK_Window_Contents',
    dock: 'center',
    closable: false,
    load: () => import('./Contents.svelte'),
  },
  'behavior/script': {
    title: 'HAVOK_Window_Script',
    dock: 'center',
    behind: 'behavior/contents',
    load: () => import('./Script.svelte'),
  },
  'behavior/properties': {
    title: 'HAVOK_Window_Properties',
    dock: 'right',
    size: 0.35,
    closable: false,
    load: () => import('../../hkx/ui/Properties.svelte'),
  },
})
