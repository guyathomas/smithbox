import { definePanels } from '$lib/shell'

export default definePanels({
  'lua/files': {
    title: 'LUA_Window_Files',
    dock: 'left',
    size: 0.24,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'lua/script': {
    title: 'LUA_Window_Script',
    dock: 'bottom',
    size: 0.5,
    closable: false,
    load: () => import('./Script.svelte'),
  },
})
