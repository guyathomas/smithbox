import { defineOverlays, defineSaveCheck, defineTools } from '$lib/shell'
import { checkBeforeSave } from './save-check.svelte'

defineSaveCheck('model', checkBeforeSave)
defineOverlays({ 'model/save-check': { load: () => import('./SaveCheck.svelte') } })

export default defineTools({
  'model/history': {
    title: 'MODEL_History_Tool_Header',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./History.svelte'),
  },
  'model/vanilla-compare': {
    title: 'MODEL_Vanilla_Tool_Header',
    category: 'EDITOR_ToolCategory_Validation',
    load: () => import('./VanillaCompare.svelte'),
  },
})
