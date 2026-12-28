import { defineTools } from '$lib/shell'

export default defineTools({
  'project/full-mod': {
    title: 'PROJECT_Tools_Project_Merge',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Gate.svelte'),
  },
})
