import { callApp } from '$lib/api'
import { defineTools } from '$lib/shell'

defineTools({
  'model/render-snapshots': {
    title: 'MODEL_ToolWindow_View_Toggle_Render_Snapshots',
    category: 'EDITOR_ToolCategory_Rendering',
    available: async () =>
      !!(await callApp('settings/get', { keys: ['Developer_Enable_Tools'] })).Developer_Enable_Tools,
    load: () => import('./Snapshots.svelte'),
  },
})
