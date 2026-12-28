import { defineTools } from '$lib/shell'
defineTools({
  'map/first-person': {
    title: 'MAP_FirstPerson_Header',
    category: 'EDITOR_ToolCategory_Preview',
    available: (api) => api.call('map/first-person/supported'),
    load: () => import('./FirstPerson.svelte'),
  },
})
