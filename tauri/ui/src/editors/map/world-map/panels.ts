import { definePanels, defineShortcuts, shell } from '$lib/shell'

const ID = 'map/world-map'
/** Elden Ring and Nightreign. */
const GAMES = [8, 15]

defineShortcuts([
  {
    id: 'MapEditor_Toggle_World_Map_Menu',
    context: ['map/viewport', ID, 'map/maps', 'map/contents'],
    run: () => {
      if (!GAMES.includes(shell.gameOf(shell.selected) ?? 0)) return false
      shell.dock?.toggle(ID)
    },
  },
])

export default definePanels({
  [ID]: {
    title: 'MAP_MapInfo_Window_Title',
    dock: 'center',
    size: 0.5,
    open: false,
    games: GAMES,
    load: () => import('./WorldMap.svelte'),
  },
})
