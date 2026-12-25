import { definePanels, defineViews } from '$lib/shell'

defineViews('sound', {
  list: async (api) => (await api.call('sound/views')).views,
  open: (api) => api.call('sound/view/open'),
  close: (api, view) => api.call('sound/view/close', { view }),
  onactive: (api, view) => api.call('sound/view/activate', { view }),
})

export default definePanels({
  'sound/banks': {
    title: 'SOUND_Window_Banks',
    dock: 'left',
    size: 0.24,
    closable: false,
    load: () => import('./BankList.svelte'),
  },
  'sound/sounds': {
    title: 'SOUND_Window_Sounds',
    dock: 'center',
    closable: false,
    load: () => import('./SoundList.svelte'),
  },
  'sound/player': {
    title: 'SOUND_Window_Player',
    dock: 'bottom',
    size: 0.26,
    closable: false,
    load: () => import('./Player.svelte'),
  },
  'sound/properties': {
    title: 'SOUND_Window_Properties',
    dock: 'right',
    size: 0.26,
    closable: false,
    load: () => import('./Properties.svelte'),
  },
})
