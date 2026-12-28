import { defineTools } from '$lib/shell'

defineTools({
  'animation/configuration': {
    title: 'ANIM_Tool_Configuration',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Configuration.svelte'),
  },
  'animation/character-preview': {
    title: 'ANIM_Tool_Character_Preview',
    category: 'EDITOR_ToolCategory_Viewport',
    load: () => import('../viewport/Character.svelte'),
  },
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
  'animation/layers': {
    title: 'ANIM_Tool_Layers',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Layers.svelte'),
  },
  'animation/poses': {
    title: 'ANIM_Tool_Poses',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Poses.svelte'),
  },
  'animation/constraints': {
    title: 'ANIM_Tool_Constraints',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Constraints.svelte'),
  },
  'animation/root-motion': {
    title: 'ANIM_Tool_Root_Motion',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./RootMotion.svelte'),
  },
  'animation/transition': {
    title: 'ANIM_Tool_Transition',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Transition.svelte'),
  },
  'animation/batch': {
    title: 'ANIM_Tool_Batch',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Batch.svelte'),
  },
  'animation/retarget': {
    title: 'ANIM_Tool_Retarget',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Retarget.svelte'),
  },
  'animation/fbx': {
    title: 'ANIM_Tool_Fbx',
    category: 'EDITOR_ToolCategory_Animation',
    load: () => import('./Fbx.svelte'),
  },
})
