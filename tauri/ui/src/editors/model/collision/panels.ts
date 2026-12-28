import { defineTools } from '$lib/shell'

defineTools({
  'model/collision': {
    title: 'MODEL_CollisionTool_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Collision.svelte'),
  },
})
