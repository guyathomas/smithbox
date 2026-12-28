import { defineTools } from '$lib/shell'

export default defineTools({
  'map/collision': {
    title: 'MAP_CollisionEditor_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Collision.svelte'),
  },
})
