import { defineParts } from '$lib/props'
import { definePanels, defineViews } from '$lib/shell'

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
  'cutscene/properties': {
    title: 'CUTSCENE_Window_Properties',
    dock: 'center',
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
