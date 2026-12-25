import { defineParts } from '$lib/props'
import { defineHistory, definePanels, defineTools } from '$lib/shell'

// The faces are rows of the Param Editor's params
defineHistory('facegen', { editor: 'param', view: 0 })

defineParts({ 'facegen/slider': () => import('./Slider.svelte') })

defineTools({
  'facegen/randomise': {
    title: 'FACEGEN_Tool_Randomise',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Randomise.svelte'),
  },
  'facegen/library': {
    title: 'FACEGEN_Tool_Face_Library',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Library.svelte'),
  },
  'facegen/check': {
    title: 'FACEGEN_Tool_Face_Check',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./Check.svelte'),
  },
})

export default definePanels({
  'facegen/faces': {
    title: 'FACEGEN_Window_List',
    dock: 'left',
    size: 0.24,
    closable: false,
    load: () => import('./FaceList.svelte'),
  },
  'facegen/references': {
    title: 'FACEGEN_Window_References',
    dock: 'left',
    size: 0.24,
    load: () => import('./References.svelte'),
  },
  'facegen/properties': {
    title: 'FACEGEN_Window_Properties',
    dock: 'center',
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
