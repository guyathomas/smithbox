import { viewportTools } from '$lib/viewport/panels/tools'
import { defineParts } from '$lib/props'
import { defineHistory, definePanels, defineTools } from '$lib/shell'

// The faces are rows of the Param Editor's params
defineHistory('facegen', { editor: 'param', view: 0 })

defineParts({ 'facegen/slider': () => import('./Slider.svelte') })

viewportTools('facegen')
defineTools({
  'facegen/filters': {
    title: 'FACEGEN_Tool_Viewport_Filters',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Filters.svelte'),
  },
  'facegen/animations': {
    title: 'FACEGEN_Tool_Animation_Browser',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('../viewport/Animations.svelte'),
  },
  'facegen/character-preview': {
    title: 'MODEL_CharacterPreview_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('../viewport/CharacterPreview.svelte'),
  },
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
    size: 0.18,
    closable: false,
    load: () => import('./FaceList.svelte'),
  },
  'facegen/references': {
    title: 'FACEGEN_Window_References',
    dock: 'left',
    size: 0.15,
    load: () => import('./References.svelte'),
  },
  'facegen/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('../viewport/Viewport.svelte'),
  },
  'facegen/properties': {
    title: 'FACEGEN_Window_Properties',
    dock: 'right',
    size: 0.27,
    load: () => import('./Properties.svelte'),
  },
})
