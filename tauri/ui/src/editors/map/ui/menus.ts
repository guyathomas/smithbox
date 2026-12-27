/** The menus of the two lists, and what is in the File and Edit menus. */
import { t, type MenuAction, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { MapOrderDirection, Saved } from '../../../bindings/ed-map/actions'
import type { ChosenMaps, MapListFilter, MapListInfo, SpecialMaps } from '../../../bindings/ed-map/page'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import type { Actions } from './actions'
import type { MapSettings, Shared } from './shared.svelte'

interface More {
  tip?: string | undefined
  /** Why it can't be done now. */
  disabled?: boolean | string
  danger?: boolean
  shortcut?: KeybindId
  /** In place of the text of the key. */
  label?: string
}

export const item = (key: string, onselect: () => unknown, { shortcut, label, ...more }: More = {}): MenuAction => ({
  label: label ?? t(key),
  onselect: () => void onselect(),
  ...more,
  ...(shortcut ? { shortcut: keyText(shortcut) } : {}),
})

const onOff = (
  { values, set }: MapSettings,
  key: Exclude<
    keyof MapSettings['values'],
    | 'MapEditor_MapObjectName_DisplayType'
    | 'MapDataEditor_EntryView_Columns'
    | 'SavedPosition'
    | 'SavedRotation'
    | 'SavedScale'
  >,
  text: string,
  tip = `${text}_TT`,
): MenuAction => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

const toggle = (text: string, checked: boolean, onselect: () => unknown): MenuAction => ({
  label: t(text),
  tip: t(`${text}_TT`),
  checked,
  onselect: () => void onselect(),
})

// ---- The list of maps ----

/** What the list leaves out, beside its search. */
export interface Narrowed {
  filter: string | null
  hiddenVariations: number[]
  onlyVariations: boolean
}

const variations = ['Base', 'Mountaintop', 'Crater', 'Rotted_Woods', 'Forsaken_Hollows', 'Noklateo']

function variationMenu({ hiddenVariations: hidden, onlyVariations }: Narrowed, set: (to: Partial<Narrowed>) => void) {
  const isNarrowed = hidden.length > 0 || onlyVariations
  const every = variations.map((_, digit) => digit)
  return {
    label: t('MAP_List_Variation_Filter'),
    tip: t(isNarrowed ? 'MAP_List_Variation_Filter_Active_TT' : 'MAP_List_Variation_Filter_TT'),
    items: [
      toggle('MAP_List_Variation_Only', onlyVariations, () => set({ onlyVariations: !onlyVariations })),
      '-' as const,
      ...every.map((digit) => ({
        label: t(`MAP_List_Variation_${variations[digit]}`),
        checked: !hidden.includes(digit),
        onselect: () =>
          set({
            hiddenVariations: hidden.includes(digit) ? hidden.filter((one) => one !== digit) : [...hidden, digit],
          }),
      })),
      '-' as const,
      item('MAP_List_Variation_Show_All', () => set({ hiddenVariations: [] })),
      item('MAP_List_Variation_Hide_All', () => set({ hiddenVariations: every })),
    ],
  }
}

export interface FilterActions {
  edit: (filter: MapListFilter | undefined) => void
  remove: (filter: MapListFilter) => void
}

export function mapsCog(
  settings: MapSettings,
  filters: MapListFilter[],
  special: SpecialMaps | null | undefined,
  now: Narrowed,
  set: (to: Partial<Narrowed>) => void,
  { edit, remove }: FilterActions,
): MenuItem[] {
  const isDefault = settings.values.MapEditor_Lights_Default_BTL_Variant_Only
  const none = !filters.length && t('MAP_List_Filter_None')
  const each = (onselect: (filter: MapListFilter) => void): MenuItem[] =>
    filters.map((filter) => ({ label: filter.name, onselect: () => onselect(filter) }))
  const choices = filters.map((filter) => ({
    label: filter.name,
    checked: filter.id === now.filter,
    onselect: () => set({ filter: filter.id }),
  }))
  const part = (name: string, items: MenuItem[]): MenuItem => ({
    label: t(`MAP_Options_ListFilter_Action_${name}`),
    tip: t(`MAP_Options_ListFilter_Action_${name}_TT`),
    disabled: none,
    items,
  })
  return [
    onOff(settings, 'MapEditor_Map_List_Display_Map_Aliases', 'EDITOR_Alias_Display'),
    onOff(settings, 'MapEditor_Map_List_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
    '-',
    {
      label: t('MAP_Options_ListFilter_MenuList_Header'),
      items: [
        part('Select', choices),
        item('MAP_Options_ListFilter_Action_Clear', () => set({ filter: null }), {
          tip: t('MAP_Options_ListFilter_Action_Clear_TT'),
          disabled: now.filter === null,
        }),
        '-',
        item('MAP_Options_ListFilter_Action_Create', () => edit(undefined), {
          tip: t('MAP_Options_ListFilter_Action_Create_TT'),
        }),
        part('Edit', each(edit)),
        part('Delete', each(remove)),
        '-',
        onOff(
          settings,
          'MapEditor_Lights_Default_BTL_Variant_Only',
          'MAP_List_BTL_Default_Only',
          isDefault ? 'MAP_List_BTL_Variant_All_TT' : 'MAP_List_BTL_Variant_Default_TT',
        ),
        ...(special === 'ChaliceDungeons'
          ? [
              onOff(
                settings,
                'MapEditor_Map_List_Display_Chalice_Dungeons',
                'MAP_MapList_GearMenu_ChaliceDungeon_Toggle',
              ),
            ]
          : []),
        ...(special === 'AssetPrefabs'
          ? [onOff(settings, 'MapEditor_Map_List_Display_Asset_Prefabs', 'MAP_MapList_GearMenu_AssetPrefabs_Toggle')]
          : []),
      ],
    },
    ...(special === 'Variations' ? [variationMenu(now, set)] : []),
  ]
}

export interface MapActions {
  load: () => void
  save: (maps: string[]) => void
  unload: (maps: string[]) => void
  unloadAll: () => void
  paste: (map: number) => void
  loadRelated: (maps: string[]) => void
  loadMaps: (maps: string[]) => void
  pin: (maps: string[], pinned: boolean) => void
  clearPins: () => void
  copy: (text: string) => void
  /** In the search of all maps. */
  search: (maps: string[]) => void
}

const directions = ['North', 'North_East', 'East', 'South_East', 'South', 'South_West', 'West', 'North_West']

/** The menu of a map, which is about all selected ones. `clicked` is what it was opened at. */
export function mapMenu(chosen: ChosenMaps, clicked: string, clipboard: Shared['clipboard'], act: MapActions) {
  const { maps, adjacent, related, droppedSteps } = chosen
  const open = maps.filter(({ doc }) => doc !== null)
  const closed = maps.filter(({ doc }) => doc === null)
  const names = (of: typeof maps) => of.map(({ name }) => name)
  /** One map and several have texts of their own. */
  const many = (one: string, several: string, count: number) => ({
    label: count === 1 ? t(one) : t(several, count),
  })
  const waits = t('MAP_List_Wait_For_Load_TT')
  const items: MenuItem[] = []
  if (closed.length) items.push(item('', act.load, many('MAP_List_Load_Map', 'MAP_List_Load_Maps', closed.length)))
  if (open.length) {
    const disabled = open.some(({ isLoading }) => isLoading) && waits
    items.push(
      item('', () => act.save(names(open)), {
        ...many('MAP_List_Save_Map', 'MAP_List_Save_Maps', open.length),
        disabled,
      }),
      item('', () => act.unload(names(open)), {
        ...many('MAP_List_Unload_Map', 'MAP_List_Unload_Maps', open.length),
        tip: droppedSteps ? t('MAP_History_Unload_Map_TT', droppedSteps) : t('MAP_History_Unload_Map_None_TT'),
        disabled,
      }),
      item('MAP_Options_Action_Unload_All', act.unloadAll, {
        tip: t('MAP_Options_Action_Unload_All_TT'),
        disabled: chosen.isLoading && waits,
      }),
    )
  }
  const map = open.find(({ name }) => name === clicked)
  if (map && map.doc !== null && clipboard.count) {
    const doc = map.doc
    items.push({
      label: t('MAP_Clipboard_Paste_Here', clipboard.text),
      tip: t('MAP_Clipboard_Paste_Here_TT', clicked),
      onselect: () => act.paste(doc),
    })
  }
  if (related.length) {
    items.push(item('MAP_List_Load_Related', () => act.loadRelated(related), { tip: t('MAP_List_Load_Related_TT') }))
  }
  if (adjacent) {
    const every = [...new Set(adjacent.flat())]
    const load = (key: string, maps: string[]): MenuItem =>
      item(key, () => act.loadMaps(maps), {
        tip: maps.length ? t('MAP_List_Load_Adjacent_TT', maps.join('\n')) : t('MAP_List_Load_Adjacent_None_TT'),
        disabled: !maps.length,
      })
    items.push({
      label: t('MAP_List_Load_Adjacent'),
      items: [
        ...directions.map((name, at) => load(`MAP_List_Load_Adjacent_${name}`, adjacent[at] ?? [])),
        '-',
        load('MAP_List_Load_Adjacent_All', every),
      ],
    })
  }
  const toPin = names(maps.filter(({ isPinned }) => !isPinned))
  const toUnpin = names(maps.filter(({ isPinned }) => isPinned))
  items.push('-')
  if (toPin.length) {
    items.push(
      item('', () => act.pin(toPin, true), {
        ...many('MAP_List_Pin', 'MAP_List_Pin_Maps', toPin.length),
        tip: t('MAP_List_Pin_TT'),
      }),
    )
  }
  if (toUnpin.length) {
    items.push(item('', () => act.pin(toUnpin, false), many('MAP_List_Unpin', 'MAP_List_Unpin_Maps', toUnpin.length)))
  }
  items.push(
    item('MAP_List_Clear_Pins', act.clearPins, { tip: t('MAP_List_Clear_Pins_TT'), disabled: !chosen.pins }),
    '-',
    item(
      '',
      () => act.copy(names(maps).join('\n')),
      many('MAP_List_Copy_Map_ID', 'MAP_List_Copy_Map_IDs', maps.length),
    ),
    item(
      '',
      () => act.copy(maps.map(({ alias }) => alias).join('\n')),
      many('MAP_List_Copy_Map_Name', 'MAP_List_Copy_Map_Names', maps.length),
    ),
    item('MAPQRY_Add_Map', () => act.search(names(maps)), { tip: t('MAPQRY_Add_Map_TT') }),
  )
  return items
}

/** What is loading, as a line over the list. */
export function loadingOf({ progress: { done, total, loading, queued } }: MapListInfo) {
  if (!loading.length && !queued.length) return undefined
  const names = loading.join(', ')
  if (total > 1) {
    return {
      value: Math.min(done / total, 1),
      label: t('MAP_List_Loading_Batch', total, done),
      tip: t('MAP_List_Loading_Batch_TT', names || '-', queued.length),
    }
  }
  const label = queued.length
    ? t('MAP_List_Loading_Status_Queued', names, queued.length)
    : t('MAP_List_Loading_Status', names)
  return { value: null, label, tip: label }
}

// ---- The contents ----

const names = ['Raw', 'Community', 'Raw_Community', 'Raw_FMG', 'Community_FMG', 'Internal_Community_FMG']

export function contentsCog(
  settings: MapSettings,
  has: { map: boolean; lightAtlases: boolean },
  isFlat: boolean,
  setFlat: (isFlat: boolean) => void,
  show: (visible: boolean) => void,
): MenuItem[] {
  const naming = settings.values.MapEditor_MapObjectName_DisplayType
  const shows = (isAll: boolean): MenuItem => {
    const text = isAll ? 'MAP_Contents_Show_All_Action' : 'MAP_Contents_Hide_All_Action'
    return item(text, () => show(isAll), { tip: t(`${text}_TT`), disabled: !has.map })
  }
  const atlas = (key: 'Adjust' | 'Add' | 'Delete') =>
    onOff(settings, `MapEditor_LightAtlas_Automatic${key}`, `MAP_Options_LightAtlas_Automatic_${key}_Toggle`)
  return [
    shows(true),
    shows(false),
    '-',
    {
      label: t('MAP_Contents_Contents_List'),
      items: [
        toggle('MAP_Options_ContentDisplay_Action_Flat', isFlat, () => setFlat(true)),
        toggle('MAP_Options_ContentDisplay_Action_Tree', !isFlat, () => setFlat(false)),
        '-',
        {
          ...onOff(settings, 'MapEditor_MapContentList_Auto_Open_Tree', 'MAP_Contents_Tree_Open_Behavior'),
          tip: t('MAP_Contents_Tree_Open_TT'),
        },
        onOff(settings, 'MapEditor_Vanilla_Highlight', 'MAP_Vanilla_Highlight'),
        onOff(settings, 'MapEditor_MapContentList_Show_Hidden_Selection', 'MAP_Contents_Show_Hidden_Selection'),
      ],
    },
    {
      label: t('MAP_Contents_Name_Display_Menu'),
      items: [
        ...names.map((name, value) => ({
          label: t(`MAP_Contents_Name_Display_Type_${name}`),
          checked: naming === value,
          onselect: () => settings.set({ MapEditor_MapObjectName_DisplayType: value }),
        })),
        '-',
        onOff(settings, 'MapEditor_Map_Contents_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
      ],
    },
    ...(has.lightAtlases
      ? [{ label: t('MAP_Options_LightAtlas_Header'), items: [atlas('Adjust'), atlas('Add'), atlas('Delete')] }]
      : []),
  ]
}

// ---- The properties ----

export function propertiesCog(
  settings: MapSettings,
  hasObject: boolean,
  { jump, show }: { jump: () => void; show: (visible: boolean) => void },
): MenuItem[] {
  const hasOther = settings.values.MapEditor_Properties_Enable_Commmunity_Names
  const name = (text: string, isOther: boolean): MenuItem => ({
    label: t(`MAP_Properties_GearMenu_Name_Display_${text}`),
    tip: t(`MAP_Properties_Toggle_Community_Names_${text}`),
    checked: hasOther === isOther,
    onselect: () => settings.set({ MapEditor_Properties_Enable_Commmunity_Names: isOther }),
  })
  const act = (text: string, onselect: () => void) =>
    item(`MAP_Properties_GearMenu_${text}`, onselect, {
      tip: t(`MAP_Properties_GearMenu_${text}_TT`),
      disabled: !hasObject,
    })
  const fields = 'MAP_Properties_GearMenu_Display'
  return [
    act('Go_to_in_List', jump),
    act('Show', () => show(true)),
    act('Hide', () => show(false)),
    '-',
    { label: t('MAP_Properties_GearMenu_Name_Display'), items: [name('Internal', false), name('Community', true)] },
    {
      label: t('MAP_Properties_GearMenu_Properties_List'),
      items: [
        onOff(settings, 'MapEditor_Properties_Display_Unknown_Properties', `${fields}_Unknown_Properties`),
        onOff(settings, 'MapEditor_Field_List_Display_Padding', `${fields}_Padding_Properties`),
      ],
    },
  ]
}

/** What a row says about its field. */
export interface FieldAbout {
  name: string
  type: string
  saved: Saved | null
  about: string | null
  /** With the index, as the tool Search finds it. */
  field: string
  /** Null for what has fields or items of its own. */
  value: string | null
}

export function fieldMenu(
  { name, type, saved, field, value }: FieldAbout,
  act: {
    copy: (text: string) => void
    keep: (saved: Saved) => void
    paste: (saved: Saved) => void
    search: (field: string, value: string) => void
    searchField: (field: string) => void
  },
): MenuItem[] {
  const words = saved && [t(`MAP_Properties_${saved}`)]
  return [
    ...(saved && words
      ? [
          item('', () => act.keep(saved), { label: t('MAP_Properties_Copy', ...words) }),
          item('', () => act.paste(saved), { label: t('MAP_Properties_Paste', ...words) }),
          '-' as const,
        ]
      : []),
    item('MAP_SearchTool_Search', () => act.search(field, value ?? ''), {
      tip: t('MAPQRY_Same_Value_TT'),
      disabled: value === null,
    }),
    item('MAP_Properties_Copy_Name', () => act.copy(name)),
    item('MAP_Properties_Copy_Type', () => act.copy(type)),
    item('MAPQRY_Add_Field', () => act.searchField(field), { tip: t('MAPQRY_Add_Field_TT') }),
  ]
}

/** In the File menu. */
export const saveSettings = (settings: MapSettings, check: () => void): MenuItem[] => [
  onOff(settings, 'MapEditor_Allow_Unmodified_Save', 'EDITOR_Menubar_Allow_Unmodified_Save'),
  onOff(settings, 'MapEditor_Allow_Automatic_Save', 'EDITOR_Menubar_Allow_Automatic_Save'),
  '-',
  onOff(settings, 'MapEditor_SaveCheck_Enabled', 'MAP_SaveCheck_Menu_Enabled'),
  {
    ...onOff(settings, 'MapEditor_SaveCheck_Stop_On_Warnings', 'MAP_SaveCheck_Menu_Stop_On_Warnings'),
    disabled: !settings.values.MapEditor_SaveCheck_Enabled,
  },
  item('MAP_SaveCheck_Menu_Check_Now', check, { tip: t('MAP_SaveCheck_Menu_Check_Now_TT') }),
]

export const orders = [
  { to: 'up', key: 'Reorder_Up' },
  { to: 'down', key: 'Reorder_Down' },
  { to: 'top', key: 'Reorder_Top' },
  { to: 'bottom', key: 'Reorder_Bottom' },
] as const satisfies readonly { to: MapOrderDirection; key: KeybindId }[]

export const orderItems = (act: Actions, disabled: false | string): MenuItem[] =>
  orders.map(({ to, key }) => {
    const text = `MAP_Actions_${key}`
    return item(text, () => act.reorder(to), { tip: t(`${text}_TT`), disabled, shortcut: key })
  })

interface Target {
  /** The map that the view shows. */
  map: number | undefined
  name: string | undefined
}

/** To where the copied objects go: the map that is shown, and those they are from. */
export function pasteItems(act: Actions, clipboard: Shared['clipboard'], { map, name }: Target): MenuItem[] {
  const { count, text, maps, open } = clipboard
  const paste = item('MAP_Viewport_Context_Paste', () => act.paste(map), {
    ...(count ? { label: t('MAP_Clipboard_Paste_Count', text) } : {}),
    tip: t('MAP_Clipboard_Paste_Active_TT', name ?? '-', keyText('Paste') ?? ''),
    disabled: !count || map === undefined,
    shortcut: 'Paste',
  })
  if (!count) return [paste]
  const from = maps.join(', ')
  return [
    paste,
    {
      label:
        maps.length === 1
          ? t('MAP_Clipboard_Paste_Source_One', from)
          : t('MAP_Clipboard_Paste_Source_Many', maps.length),
      tip: t(open.length ? 'MAP_Clipboard_Paste_Source_TT' : 'MAP_Clipboard_Paste_Source_Unloaded_TT', from),
      disabled: !open.length,
      onselect: act.pasteBack,
    },
  ]
}

/** What the menu of an object and the Edit menu have. `none`: why nothing can be done with the selection. */
export function editItems(
  act: Actions,
  none: false | string,
  clipboard: Shared['clipboard'],
  target: Target,
): MenuItem[] {
  return [
    item('MAP_Viewport_Context_Copy', act.copy, {
      tip: t('MAP_Clipboard_Copy_Menu_TT'),
      disabled: none,
      shortcut: 'Copy',
    }),
    ...pasteItems(act, clipboard, target),
    '-',
    item('MAP_Actions_Duplicate', act.duplicate, {
      tip: t('MAP_Actions_Duplicate_TT'),
      disabled: none,
      shortcut: 'Duplicate',
    }),
    item('MAP_Actions_Delete', act.remove, {
      tip: t('MAP_Actions_Delete_TT'),
      disabled: none,
      danger: true,
      shortcut: 'Delete',
    }),
    item('MAP_Actions_Duplicate_To_Map', () => act.toMap('duplicate'), {
      tip: t('MAP_Actions_Duplicate_To_Map_TT'),
      disabled: none,
      shortcut: 'MapEditor_Duplicate_To_Map',
    }),
    item('MAP_Actions_Move_To_Map', () => act.toMap('move'), {
      tip: t('MAP_Actions_Move_To_Map_TT'),
      disabled: none,
    }),
  ]
}
