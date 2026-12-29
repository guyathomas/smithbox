import { defineTools } from '$lib/shell'

export default defineTools({
  'cutscene/filters': {
    title: 'CUTSCENE_FiltersTool_Header',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Filters.svelte'),
  },
  'cutscene/character-preview': {
    title: 'CUTSCENE_ToolWindow_View_Toggle_Character_Preview',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Character.svelte'),
  },
  'cutscene/placement': {
    title: 'CUTSCENE_PlacementTool_Header',
    category: 'EDITOR_ToolCategory_Transform',
    load: () => import('./Placement.svelte'),
  },
  'cutscene/actors': {
    title: 'CUTSCENE_ActorsTool_Header',
    category: 'EDITOR_ToolCategory_Transform',
    load: () => import('./Actors.svelte'),
  },
})
