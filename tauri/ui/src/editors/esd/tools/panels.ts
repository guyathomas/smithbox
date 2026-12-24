import { defineTools } from '$lib/shell'

export default defineTools({
  'esd/search': {
    title: 'ESD_SearchTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'esd/callers': {
    title: 'ESD_CalledByTool_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./Callers.svelte'),
  },
  'esd/palette': {
    title: 'ESD_PaletteTool_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Palette.svelte'),
  },
  'esd/event-flags': {
    title: 'EVENTFLAG_Tool_Header',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('./EventFlags.svelte'),
  },
})
