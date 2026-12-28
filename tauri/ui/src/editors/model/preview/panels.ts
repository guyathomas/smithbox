import { defineTools } from '$lib/shell'

defineTools({
  'model/character-preview': {
    title: 'MODEL_CharacterPreview_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./CharacterPreview.svelte'),
  },
  'model/animations': {
    title: 'MODEL_Animation_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('$lib/preview/AnimationTool.svelte'),
  },
  'model/asset-browser': {
    title: 'MODEL_AssetBrowser_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./Assets.svelte'),
  },
  'model/variant': {
    title: 'MODEL_VariantTool_Header',
    category: 'EDITOR_ToolCategory_Authoring',
    available: (api) => api.call('map/variant/supported'),
    load: () => import('./VariantPreview.svelte'),
  },
})
