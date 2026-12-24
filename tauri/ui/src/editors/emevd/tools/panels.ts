import { defineTools } from '$lib/shell'

export default defineTools({
  'emevd/search': {
    title: 'EMEVD_SearchTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'emevd/mass-edit': {
    title: 'EMEVD_MassEditTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./MassEdit.svelte'),
  },
  'emevd/callers': {
    title: 'EMEVD_CalledByTool_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./Callers.svelte'),
  },
  'emevd/palette': {
    title: 'EMEVD_PaletteTool_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Palette.svelte'),
  },
  'emevd/templates': {
    title: 'EMEVD_TemplatesTool_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Templates.svelte'),
  },
  'emevd/problems': {
    title: 'EMEVD_ProblemsTool_Header',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./Problems.svelte'),
  },
  'emevd/event-flags': {
    title: 'EVENTFLAG_Tool_Header',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('./EventFlags.svelte'),
  },
})
