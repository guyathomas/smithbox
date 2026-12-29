import { definePanels, defineShortcuts, shell } from '$lib/shell'

const games = [8, 15] // Elden Ring and Nightreign
defineShortcuts([
  {
    id: 'MapEditor_Toggle_World_Map_Menu',
    context: 'map',
    run: () => {
      if (!games.includes(shell.gameOf(shell.selected) ?? 0)) return false
      shell.dock?.toggle('map/world')
    },
  },
])
export default definePanels({
  'map/world': {
    title: 'MAP_MapInfo_Window_Title',
    dock: 'center',
    behind: 'map/viewport',
    open: false,
    games,
    load: () => import('./World.svelte'),
  },
})
