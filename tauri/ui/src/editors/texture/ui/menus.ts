/** The menus of the lists: those of their cogs, for what is selected, and those of their rows. */
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { KeybindId, Settings } from '../../../bindings/sb-settings/settings'
import { copyText, type TextureSettings } from './shared.svelte'

type Switch = {
  [K in keyof TextureSettings['values']]-?: TextureSettings['values'][K] extends boolean | undefined ? K : never
}[keyof TextureSettings['values']]

interface More {
  /** Why it can't be done now. */
  disabled?: boolean | string
  shortcut?: KeybindId
  danger?: boolean
  /** Of the tooltip, when it isn't the key with `_TT`. */
  tip?: string
}

export const action = (key: string, onselect: () => void, { shortcut, tip, ...more }: More = {}): MenuItem => ({
  label: t(key),
  tip: tip ?? t(`${key}_TT`),
  onselect,
  ...more,
  ...(shortcut ? { shortcut: keyText(shortcut) } : {}),
})

export const onOff = ({ values, set }: TextureSettings, key: Switch, text: string): MenuItem => ({
  label: t(text),
  tip: t(`${text}_TT`),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] } as Partial<Pick<Settings, Switch>>),
})

/** Where exports go, for tooltips. */
export const exportFolder = ({ values }: TextureSettings) =>
  values.TextureViewerToolbar_ExportTextureLocation || t('TEXVIEW_Export_Asks_Folder')

export interface ContainerActions {
  copyToProject: (path: string) => void
  copyAs: (path: string, name: string) => void
  exportTpfs: (path: string) => void
  exportTextures: (path: string) => void
}
export interface ContainerRow {
  path: string
  name: string
  alias: string
  /** The project has it. */
  isOwn: boolean
  isPacked: boolean
}

export const noCopyToProject = (row: ContainerRow | undefined) =>
  !row ? t('TEXVIEW_Tpfs_No_Container') : row.isOwn && t('TEXVIEW_FileList_Project_File_TT')
const noCopyAs = (row: ContainerRow | undefined) =>
  !row ? t('TEXVIEW_Tpfs_No_Container') : row.isPacked && t('TEXVIEW_Copy_As_Packed')

export function containerMenu(row: ContainerRow, settings: TextureSettings, act: ContainerActions): MenuItem[] {
  const { path, name, alias } = row
  const folder = exportFolder(settings)
  const key = 'TEXVIEW_ContainerList_Context'
  return [
    action(`${key}_Copy_to_Project`, () => act.copyToProject(path), { disabled: noCopyToProject(row) }),
    action(`${key}_Copy_As`, () => act.copyAs(path, name), { disabled: noCopyAs(row) }),
    '-',
    {
      label: t(`${key}_Header_Export`),
      items: [
        action(`${key}_All_TPFs`, () => act.exportTpfs(path), { tip: t(`${key}_All_TPFs_TT`, folder) }),
        action(`${key}_All_Textures`, () => act.exportTextures(path), { tip: t(`${key}_All_Textures_TT`, folder) }),
      ],
    },
    '-',
    action(`${key}_Copy_Path`, () => copyText(path)),
    action(`${key}_Copy_Filename`, () => copyText(name)),
    action(`${key}_Copy_Alias`, () => copyText(alias), { disabled: !alias }),
  ]
}

export function containerCog(
  row: ContainerRow | undefined,
  settings: TextureSettings,
  act: ContainerActions,
): MenuItem[] {
  const folder = exportFolder(settings)
  const none = row ? false : t('TEXVIEW_Tpfs_No_Container')
  const key = 'TEXVIEW_Cog_Container'
  const list = 'TEXVIEW_ContainerList_Context'
  const aliases = `${key}_Aliases`
  return [
    action(`${list}_Copy_to_Project`, () => row && act.copyToProject(row.path), { disabled: noCopyToProject(row) }),
    action(`${key}_Copy_As`, () => row && act.copyAs(row.path, row.name), {
      disabled: noCopyAs(row),
      tip: t(`${list}_Copy_As_TT`),
    }),
    action(`${key}_Export_TPFs`, () => row && act.exportTpfs(row.path), {
      disabled: none,
      tip: t(`${list}_All_TPFs_TT`, folder),
    }),
    action(`${key}_Export_Textures`, () => row && act.exportTextures(row.path), {
      disabled: none,
      tip: t(`${list}_All_Textures_TT`, folder),
    }),
    '-',
    onOff(settings, 'TextureViewer_File_List_Display_Low_Detail_Entries', `${key}_Show_Low_Detail`),
    {
      label: t(aliases),
      items: [
        onOff(settings, 'TextureViewer_File_List_Display_Character_Aliases', `${aliases}_Characters`),
        onOff(settings, 'TextureViewer_File_List_Display_Asset_Aliases', `${aliases}_Assets`),
        onOff(settings, 'TextureViewer_File_List_Display_Part_Aliases', `${aliases}_Parts`),
        '-',
        onOff(settings, 'TextureViewer_File_List_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
      ],
    },
  ]
}

export interface TpfActions {
  add: () => void
  duplicate: () => void
  rename: () => void
  remove: () => void
  addTextures: () => void
  replaceFolder: () => void
  paste: () => void
  export: () => void
  exportTextures: () => void
}
/** Why something can't be done with a TPF. */
export interface TpfBlocks {
  /** TPFs can't be added, removed or renamed. */
  tpfs: string | false
  /** Its textures can't be changed. */
  textures: string | false
  isImporting: boolean
  copied: number
  /** There is nothing to export. */
  unreadable: boolean
}

export function tpfMenu(name: string | undefined, blocks: TpfBlocks, settings: TextureSettings, act: TpfActions) {
  const key = 'TEXVIEW_InternalFileList_Context'
  const folder = exportFolder(settings)
  const none = name === undefined ? t('TEXVIEW_TexImport_No_TPF') : false
  const noImport = blocks.textures || blocks.isImporting
  const noExport = none || (blocks.unreadable && t('TEXVIEW_Tpf_Unreadable_TT'))
  const items: MenuItem[] = [
    action(`${key}_Add_TPF`, act.add, { disabled: blocks.tpfs }),
    action(`${key}_Duplicate_TPF`, act.duplicate, { disabled: blocks.tpfs || none, shortcut: 'Duplicate' }),
    action(`${key}_Rename_TPF`, act.rename, { disabled: blocks.tpfs || none }),
    action(`${key}_Delete_TPF`, act.remove, { disabled: blocks.tpfs || none, shortcut: 'Delete', danger: true }),
    '-',
    action(`${key}_Add_Texture`, act.addTextures, { disabled: noImport }),
    action(`${key}_Replace_Folder`, act.replaceFolder, {
      disabled: noImport,
      tip: t('TEXVIEW_TexImport_Replace_Folder_TT'),
    }),
    action(`${key}_Paste_Textures`, act.paste, {
      disabled: blocks.textures || (blocks.copied === 0 && t('TEXVIEW_Nothing_Copied')),
      shortcut: 'Paste',
    }),
    '-',
    action('TEXVIEW_Cog_Tpf_Export_TPF', act.export, { disabled: noExport, tip: t(`${key}_TPF_TT`, folder) }),
    action('TEXVIEW_Cog_Tpf_Export_Textures', act.exportTextures, {
      disabled: noExport,
      tip: t(`${key}_All_Textures_TT`, folder),
    }),
  ]
  if (name === undefined) return items
  return [
    ...items,
    '-' as const,
    action(`${key}_Copy_Path`, () => copyText(name)),
    action(`${key}_Copy_Filename`, () => copyText(name.split(/[\\/]/).pop()!)),
  ]
}

export interface TextureActions {
  add: () => void
  replace: () => void
  copy: () => void
  paste: () => void
  duplicate: () => void
  remove: () => void
  export: () => void
}

export function textureMenu(
  name: string | undefined,
  blocks: TpfBlocks,
  settings: TextureSettings,
  act: TextureActions,
): MenuItem[] {
  const key = 'TEXVIEW_TextureList_Context_Action'
  const none = name === undefined ? t('TEXVIEW_No_Texture') : false
  const noEdit = blocks.textures || none
  return [
    action('TEXVIEW_InternalFileList_Context_Add_Texture', act.add, {
      disabled: blocks.textures || blocks.isImporting,
    }),
    action(`${key}_Replace`, act.replace, { disabled: noEdit || blocks.isImporting }),
    action(`${key}_Copy`, act.copy, { disabled: noEdit, shortcut: 'Copy' }),
    action(`${key}_Paste`, act.paste, {
      disabled: blocks.textures || (blocks.copied === 0 && t('TEXVIEW_Nothing_Copied')),
      shortcut: 'Paste',
    }),
    action(`${key}_Duplicate`, act.duplicate, { disabled: noEdit, shortcut: 'Duplicate' }),
    action(`${key}_Delete`, act.remove, { disabled: noEdit, shortcut: 'Delete', danger: true }),
    '-',
    action(`${key}_Export`, act.export, { disabled: none, tip: t(`${key}_Export_TT`, exportFolder(settings)) }),
    action(`${key}_Copy_Name`, () => copyText(name!), { disabled: none }),
  ]
}
