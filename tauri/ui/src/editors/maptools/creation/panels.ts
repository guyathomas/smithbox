import { afterSelecting } from '$lib/kit'
import { defineShortcuts, defineTools } from '$lib/shell'
import { createKey, createObject } from './actions.svelte'

defineShortcuts([
  {
    id: createKey,
    // MapShortcuts: the content tree, map data or a viewport outside camera movement.
    context: ['map/contents', 'map/data', 'map/viewport'],
    run: ({ api, view }) =>
      api && !document.pointerLockElement ? afterSelecting(() => createObject(api, view)) : false,
  },
])

defineTools({
  'map/create': {
    title: 'MAP_ToolWindow_Create',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Create.svelte'),
  },
})
