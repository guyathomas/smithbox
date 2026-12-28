import { definePanels, defineTools } from '$lib/shell'
import { viewportTools } from '$lib/viewport/panels/tools'

viewportTools('lua')
definePanels({
  'lua/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('./Viewport.svelte'),
  },
})
defineTools({
  'lua/battle': {
    title: 'LUA_Tool_Battle_Simulation',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./Battle.svelte'),
  },
  'lua/first-person': {
    title: 'LUA_Tool_First_Person',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./FirstPerson.svelte'),
  },
  'lua/filters': {
    title: 'LUA_Tool_Viewport_Filters',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('./Filters.svelte'),
  },
})
