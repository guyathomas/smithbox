import { definePanels, defineTools, defineViews } from '$lib/shell'
import { viewportTools } from '$lib/viewport/panels/tools'
import { viewsOf } from '../../hkx/ui/views'

defineViews('behavior', viewsOf('behavior'))
viewportTools('behavior')

defineTools({
  'behavior/search': {
    title: 'HAVOK_SearchTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('../tools/Search.svelte'),
  },
  'behavior/mass-edit': {
    title: 'HAVOK_MassEdit_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('../tools/MassEdit.svelte'),
  },
  'behavior/changes': {
    title: 'HAVOK_Changes_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('../tools/Changes.svelte'),
  },
  'behavior/bookmarks': {
    title: 'HAVOK_Bookmarks_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('../tools/Bookmarks.svelte'),
  },
  'behavior/templates': {
    title: 'HAVOK_Templates_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('../tools/Templates.svelte'),
  },
  'behavior/variable-assignment': {
    title: 'HAVOK_VarAssign_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('../tools/VariableAssignment.svelte'),
  },
  'behavior/problems': {
    title: 'HAVOK_ProblemsTool_Header',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('../tools/Problems.svelte'),
  },
  'behavior/characters': {
    title: 'BHV_Viewer_Character_Selector_Header',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Characters.svelte'),
  },
  'behavior/character-preview': {
    title: 'MODEL_ToolWindow_View_Character_Preview',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Character.svelte'),
  },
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
  'behavior/graph': {
    title: 'HAVOK_Window_Graph',
    dock: 'center',
    behind: 'behavior/contents',
    load: () => import('./Graph.svelte'),
  },
  'behavior/script': {
    title: 'HAVOK_Window_Script',
    dock: 'center',
    behind: 'behavior/contents',
    load: () => import('./Script.svelte'),
  },
  'behavior/viewport': {
    title: 'BHV_Viewer_View_Toggle_Viewport',
    dock: 'bottom',
    size: 0.4,
    shared: true,
    load: () => import('../viewport/Viewport.svelte'),
  },
  'behavior/animation': {
    title: 'BHV_Viewer_Window_Animation',
    dock: 'bottom',
    size: 0.4,
    shared: true,
    load: () => import('../viewport/Animation.svelte'),
  },
  'behavior/properties': {
    title: 'HAVOK_Window_Properties',
    dock: 'right',
    size: 0.35,
    closable: false,
    load: () => import('../../hkx/ui/Properties.svelte'),
  },
})
