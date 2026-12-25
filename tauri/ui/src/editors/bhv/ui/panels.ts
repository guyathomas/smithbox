import { defineParts } from '$lib/props'
import { definePages, definePanels, defineTools } from '$lib/shell'

/** The Behavior Editor of Armored Core VI, whose behaviors are `.bhv` state machines and no Havok files. */
definePages('behavior', 'bhv', [9])

defineParts({ 'bhv/hex': () => import('./Hex.svelte') })

defineTools({
  'bhv/search': {
    title: 'BHV_SearchTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('../tools/Search.svelte'),
  },
  'bhv/used-by': {
    title: 'BHV_UsedByTool_Header',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('../tools/UsedBy.svelte'),
  },
  'bhv/problems': {
    title: 'BHV_ProblemsTool_Header',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('../tools/Problems.svelte'),
  },
})

export default definePanels({
  'bhv/files': {
    title: 'BHV_Window_Files',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./Files.svelte'),
  },
  'bhv/states': {
    title: 'BHV_Window_States',
    dock: 'center',
    closable: false,
    load: () => import('./States.svelte'),
  },
  'bhv/animations': {
    title: 'BHV_Window_Animations',
    dock: 'center',
    behind: 'bhv/states',
    load: () => import('./Animations.svelte'),
  },
  'bhv/transitions': {
    title: 'BHV_Window_Transitions',
    dock: 'center',
    behind: 'bhv/states',
    load: () => import('./Transitions.svelte'),
  },
  'bhv/graph': {
    title: 'BHV_Window_Graph',
    dock: 'center',
    behind: 'bhv/states',
    load: () => import('./Graph.svelte'),
  },
  'bhv/structures': {
    title: 'BHV_Window_Structures',
    dock: 'center',
    behind: 'bhv/states',
    load: () => import('./Structures.svelte'),
  },
  'bhv/properties': {
    title: 'BHV_Window_Properties',
    dock: 'right',
    size: 0.4,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
