import '../ui/panels' // The list comes first
import { definePanels } from '$lib/shell'

export default definePanels({
  'fx/tree': {
    title: 'FX_Window_Effect_Tree',
    dock: 'left',
    size: 0.25,
    closable: false,
    load: () => import('./EffectTree.svelte'),
  },
  'fx/inspector': {
    title: 'FX_Window_Inspector',
    dock: 'right',
    size: 0.25,
    closable: false,
    load: () => import('./Inspector.svelte'),
  },
  'fx/curve': {
    title: 'FX_Window_Curve_Editor',
    dock: 'bottom',
    size: 0.4,
    load: () => import('./CurveEditor.svelte'),
  },
})
