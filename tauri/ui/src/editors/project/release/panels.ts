import { definePanels } from '$lib/shell'

export default definePanels({
  'project/release': {
    title: 'PROJECT_Tab_Release',
    dock: 'center',
    behind: 'project/projects',
    closable: false,
    load: () => import('./Gate.svelte'),
  },
})
