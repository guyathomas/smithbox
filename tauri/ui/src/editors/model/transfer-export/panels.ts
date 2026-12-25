import { defineTools } from '$lib/shell'

export default defineTools({
  'model/used-by': {
    title: 'MODEL_InstanceFinder_Header',
    category: 'EDITOR_ToolCategory_Browse',
    load: () => import('./UsedBy.svelte'),
  },
  'model/dummies': {
    title: 'MODEL_Dummy_Tool_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Dummies.svelte'),
  },
  'model/transfer': {
    title: 'MODEL_Transfer_Header',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./DataTransfer.svelte'),
  },
})
