/** The menus of a row of the properties, and what the panel gives to the parts in the rows. */
import type { ProjectApi, PropertyRow, VanillaStatus } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import type { EntryList } from '../../../bindings/ed-material/edit'
import { copyText, run, type Shared } from './shared.svelte'
import { copyEntry, pasteEntry } from './transfer'

/** The decoration `material-entry`. */
export interface EntryMark {
  list: EntryList
  index: number
  name: string
  vanilla: VanillaStatus
}

export const TEXTURES = Symbol('material-textures')
export interface TexturePart {
  readonly showsPictures: boolean
  readonly hasScan: boolean
  readonly shared: Shared
  /** Opens the list of textures for the row with this path. */
  pick: (path: string, name: string) => void
}

const dataOf = (row: PropertyRow, name: string): unknown =>
  row.decorations.find((item) => item.kind === 'Custom' && item.name === name && 'data' in item && item.data !== null)
const custom = <T>(row: PropertyRow, name: string): T | undefined =>
  (dataOf(row, name) as { data: T } | undefined)?.data

const isEntryList = (path: string): path is EntryList => ['Params', 'Samplers', 'Textures'].includes(path)

/** Copies and pastes params, samplers and textures. The list itself takes one at its end. */
export function entryMenu(row: PropertyRow, place: { api: ProjectApi; view: number; file: number }): MenuItem[] {
  const { api, view, file } = place
  const paste = (list: EntryList, index: number, over: boolean) =>
    run(pasteEntry(api, { view, file, list, index, over }))
  if (isEntryList(row.path)) {
    const list = row.path
    return [
      {
        label: t('MAT_Entry_Paste_End'),
        tip: t('MAT_Entry_Paste_TT'),
        onselect: () => paste(list, row.children, false),
      },
    ]
  }
  const type = custom<string>(row, 'material-type')
  const copyType: MenuItem[] = type
    ? [
        {
          label: t('MAT_Properties_Action_Copy_Property_Type'),
          tip: t('MAT_Properties_Action_Copy_Property_Type_TT'),
          onselect: () => copyText(type),
        },
      ]
    : []
  const mark = custom<EntryMark>(row, 'material-entry')
  if (!mark) return copyType
  const { list, index } = mark
  return [
    {
      label: t('MAT_Entry_Copy'),
      tip: t('MAT_Entry_Copy_TT'),
      onselect: () => run(copyEntry(api, file, list, index)),
    },
    {
      label: t('MAT_Entry_Paste_After'),
      tip: t('MAT_Entry_Paste_TT'),
      onselect: () => paste(list, index + 1, false),
    },
    {
      label: t('MAT_Entry_Paste_Over'),
      tip: t('MAT_Entry_Paste_Over_TT'),
      onselect: () => paste(list, index, true),
    },
    ...copyType,
  ]
}

interface TextureActions {
  shared: Shared
  hasScan: boolean
  pick: TexturePart['pick']
  scan: () => void
  scanLabel: string
  copy: (text: string) => void
  open: (link: string) => void
}

/** For the path of a sampler or texture (`MaterialTextureLink.cs`). */
export function textureMenu(row: PropertyRow, act: TextureActions): MenuItem[] {
  const name = custom<string>(row, 'material-texture')
  if (name === undefined) return []
  const { shared, hasScan } = act
  const link = shared.textures.get(name)?.link ?? null
  return [
    {
      label: t('MAT_Texture_Pick'),
      disabled: hasScan ? false : t('MAT_Texture_Pick_Needs_Scan_TT'),
      onselect: () => act.pick(row.path, name),
    },
    {
      label: t('MAT_Texture_Open_In_Viewer'),
      disabled: link === null,
      onselect: () => link !== null && act.open(link),
    },
    { label: t('MAT_Texture_Copy_Name'), disabled: !name, onselect: () => act.copy(name) },
    {
      label: t('MAT_Texture_Reload_Preview'),
      tip: t('MAT_Texture_Reload_Preview_TT'),
      disabled: !shared.textures.get(name)?.containers.length,
      onselect: () => void shared.reloads.set(name, (shared.reloads.get(name) ?? 0) + 1),
    },
    '-',
    {
      label: act.scanLabel,
      tip: t('MAT_Texture_Scan_TT'),
      disabled: shared.textureScan.running,
      onselect: act.scan,
    },
  ]
}
