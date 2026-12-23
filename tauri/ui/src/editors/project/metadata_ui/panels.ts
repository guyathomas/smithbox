import { definePanels } from '$lib/shell'

export default definePanels({
  'project/aliases': {
    title: 'PROJECT_Tab_Aliases',
    dock: 'center',
    behind: 'project/projects',
    closable: false,
    load: () => import('./Aliases.svelte'),
  },
  'project/enums': {
    title: 'PROJECT_Tab_Enums',
    dock: 'center',
    behind: 'project/projects',
    closable: false,
    load: () => import('./Enums.svelte'),
  },
})
