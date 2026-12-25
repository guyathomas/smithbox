import { defineTools } from '$lib/shell'

defineTools({
  'animation/clip': {
    title: 'ANIM_Tool_Clip',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Clip.svelte'),
  },
  'animation/bones': {
    title: 'ANIM_Tool_Bones',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Bones.svelte'),
  },
})
