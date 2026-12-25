/** What the menus of the lists have in common. */
import { t, type MenuItem } from '$lib/kit'
import type { Settings } from '../../../bindings/sb-settings/settings'
import type { FileSettings } from './shared.svelte'

interface More {
  label?: string
  /** Of the tooltip, when it isn't the key with `_TT`. Null: there is none. */
  tip?: string | null
  /** Why it can't be done now. */
  disabled?: boolean | string
}

export const action = (
  key: string,
  onselect: () => unknown,
  { label, tip, disabled = false }: More = {},
): MenuItem => ({
  label: label ?? t(key),
  onselect: () => void onselect(),
  disabled,
  ...(tip === null ? {} : { tip: tip ?? t(`${key}_TT`) }),
})

/** In the order of their numbers in the settings. */
const TYPES = ['DDS', 'PNG', 'BMP', 'TGA', 'TIFF', 'JPEG', 'WEBP']
export const textureTypes = () => TYPES.map((type) => t(`TEXVIEW_TexExport_Type_${type}`))

export const SWITCHES = [
  ['FileBrowser_Export_Overwrite', 'FILE_FileExporter_Overwrite'],
  ['FileBrowser_Export_Keep_Container_Path', 'FILE_FileExporter_Keep_Container_Path'],
  ['FileBrowser_Export_Decompress', 'FILE_FileExporter_Decompress'],
] as const satisfies readonly (readonly [keyof Settings, string])[]

/** The options of the tool, in a menu of a list. */
export const exportOptions = ({ values, set }: FileSettings): MenuItem => ({
  label: t('FILE_Cog_Export_Options'),
  tip: t('FILE_Cog_Export_Options_TT'),
  items: [
    ...SWITCHES.map(([key, text]) => ({
      label: t(text),
      tip: t(`${text}_TT`),
      checked: values[key] ?? false,
      onselect: () => set({ [key]: !values[key] }),
    })),
    {
      label: t('FILE_FileExporter_Texture_Format'),
      tip: t('FILE_FileExporter_Texture_Format_TT'),
      items: textureTypes().map((label, index) => ({
        label,
        checked: (values.FileBrowser_Export_Texture_Type ?? 0) === index,
        onselect: () => set({ FileBrowser_Export_Texture_Type: index }),
      })),
    },
  ],
})
