import { defineParts } from '$lib/props'
import { definePanels, defineShortcuts, defineViews } from '$lib/shell'

import { viewportTools } from '$lib/viewport/panels/tools'
viewportTools('cutscene')

// This applies throughout the active view, including a pick in a tool
// or the viewport. Typing and open menus take priority in the shell.
defineShortcuts([
  {
    id: 'CutsceneEditor_Deselect',
    context: 'cutscene',
    run: ({ api, view }) => api?.call('cutscene/view/deselect', { view, step: true }),
  },
])

defineViews('cutscene', {
  list: async (api) => (await api.call('cutscene/views')).views,
  open: (api) => api.call('cutscene/view/open'),
  close: (api, view) => api.call('cutscene/view/close', { view }),
  onactive: (api, view) => api.call('cutscene/view/activate', { view }),
})

defineParts({ 'cutscene/key': () => import('./KeyButton.svelte') })

export default definePanels({
  'cutscene/list': {
    title: 'CUTSCENE_Window_List',
    dock: 'left',
    size: 0.2,
    closable: false,
    load: () => import('./List.svelte'),
  },
  'cutscene/timeline': {
    title: 'CUTSCENE_Window_Timeline',
    dock: 'bottom',
    size: 0.5,
    closable: false,
    load: () => import('./Timeline.svelte'),
  },

  'cutscene/viewport': {
    title: 'VIEWPORT_Editor_Panel',
    dock: 'center',
    closable: false,
    load: () => import('../viewport/Viewport.svelte'),
  },
  'cutscene/properties': {
    title: 'CUTSCENE_Window_Properties',
    dock: 'right',
    size: 0.24,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
