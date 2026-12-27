/** What the menus, keys and tools do with the selection as a whole. */
import type { ProjectApi } from '$lib/api'
import { afterSelecting, choose, t, type MenuItem } from '$lib/kit'
import type {
  GridKind,
  MapNameLanguage,
  MapSelectionAbout,
  SelectMapObjectsLike,
} from '../../../bindings/ed-maptools/selection'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import { item } from '../ui/menus'
import { copyText, run } from '../ui/shared.svelte'
import { choicesOf, grids, nextGrid } from './state.svelte'

export type SelectionDialog = 'matching' | 'grid'

export function selectionActions(api: ProjectApi, view: () => number, open: (dialog: SelectionDialog) => void) {
  /** With the row that was just clicked. */
  const after = (act: () => Promise<unknown>) => run(afterSelecting(act))
  return {
    like: (like: SelectMapObjectsLike) => after(() => api.call('map/selection/like', { view: view(), like })),
    partners: () => after(() => api.call('map/selection/add-partners', { view: view() })),
    toGrid: (grid: GridKind) => after(() => api.call('map/selection/adjust-to-grid', { view: view(), grid })),
    nextGrid: () => {
      const choices = choicesOf(api.id, view())
      choices.grid = nextGrid(choices.grid)
    },
    copyNames: () => after(async () => copyText(await api.call('map/selection/names', { view: view() }))),
    createGroup: () => after(() => api.call('map/groups/create', { view: view() })),
    open,
  }
}
export type SelectionActions = ReturnType<typeof selectionActions>

const likes = [
  { like: 'Type', key: 'MapEditor_SelectAll_ObjectType' },
  { like: 'ModelName', key: 'MapEditor_SelectAll_ModelName' },
  { like: 'Layer', key: 'MapEditor_SelectAll_Ceremony' },
] as const satisfies readonly { like: SelectMapObjectsLike; key: KeybindId }[]

export const selectionShortcuts = (act: SelectionActions) =>
  [
    { id: 'MapEditor_SelectAll_Configurable', run: () => act.open('matching') },
    ...likes.map(({ like, key }) => ({ id: key, run: () => act.like(like) })),
    // Each works from both ends
    { id: 'MapEditor_Select_Collision_References', run: act.partners },
    { id: 'MapEditor_Select_Referenced_Collision', run: act.partners },
    ...grids.map((grid) => ({ id: `MapEditor_Move_to_${grid}_Grid` as const, run: () => act.toGrid(grid) })),
    { id: 'MapEditor_Cycle_Selected_Grid_Type', run: act.nextGrid },
    { id: 'MapEditor_Configure_Grid_Placement', run: () => act.open('grid') },
    { id: 'MapEditor_Create_Map_Group_Entry', run: act.createGroup },
  ] satisfies { id: KeybindId; run: () => unknown }[]

/** In the menu of an object. */
export function selectionItems(act: SelectionActions, about: MapSelectionAbout | null | undefined): MenuItem[] {
  const has = { Type: true, ModelName: !!about?.hasModel, Layer: !!about?.hasLayer }
  return [
    {
      label: t('MAPSEL_Select_All'),
      items: [
        item('MAPSEL_By_Matching', () => act.open('matching'), {
          tip: t('MAPSEL_By_Matching_TT'),
          shortcut: 'MapEditor_SelectAll_Configurable',
        }),
        ...likes
          .filter(({ like }) => has[like])
          .map(({ like, key }) =>
            item(`MAPSEL_By_${like}`, () => act.like(like), { tip: t(`MAPSEL_By_${like}_TT`), shortcut: key }),
          ),
      ],
    },
    ...(about?.partner
      ? [
          item(`MAPSEL_Partner_${about.partner}`, act.partners, {
            tip: t(`MAPSEL_Partner_${about.partner}_TT`),
            shortcut:
              about.partner === 'Parts'
                ? 'MapEditor_Select_Collision_References'
                : 'MapEditor_Select_Referenced_Collision',
          }),
        ]
      : []),
    item('MAP_SelectionGroups_Create_Context', act.createGroup, {
      tip: t('MAP_SelectionGroups_Create_Context_TT'),
      shortcut: 'MapEditor_Create_Map_Group_Entry',
    }),
    {
      label: t('MAPSEL_To_Grid'),
      items: grids.map((grid) =>
        item(`MAPSEL_Grid_${grid}`, () => act.toGrid(grid), {
          tip: t('MAPSEL_To_Grid_TT'),
          shortcut: `MapEditor_Move_to_${grid}_Grid`,
        }),
      ),
    },
    item('MAPSEL_Configure_Grid', () => act.open('grid'), {
      tip: t('MAPSEL_Configure_Grid_TT'),
      shortcut: 'MapEditor_Configure_Grid_Placement',
    }),
    '-',
    item('MAPSEL_Copy_Names', act.copyNames, { tip: t('MAPSEL_Copy_Names_TT') }),
  ]
}

/** Gives the objects of the shown map the names that the game's developers had for them. */
async function describe(api: ProjectApi, view: number, language: MapNameLanguage) {
  const answer = await choose({
    title: t('MAPSEL_Names_Title'),
    text: t(`MAPSEL_Names_${language}_Confirm`),
    choices: [{ id: 'yes', label: t('INTERFACE_Message_Box_Yes') }],
  })
  if (answer) await api.startTask('map/names/describe', { view, language }).done
}

/** In the menu of the map. */
export const nameItems = (api: ProjectApi, view: number): MenuItem => ({
  label: t('MAPSEL_Names_Title'),
  tip: t('MAPSEL_Names_Title_TT'),
  items: (['Japanese', 'English'] as const).map((language) =>
    item(`MAPSEL_Names_${language}`, () => run(describe(api, view, language))),
  ),
})
