/** What can be chosen in the tools. The numbers are those of the settings. */
import { t } from '$lib/kit'
import type { TextSearchIn, TextSearchMatch } from '../../../bindings/ed-text/tools'
import type { TextLanguageName } from '../../../bindings/ed-text/ui'

/** `ExportType` and `FmgImportType` */
export const Scope = { Container: 0, File: 1, Entries: 2 } as const
/** `ExportModifier` */
export const Filter = { All: 0, Modified: 1, Unique: 2 } as const
/** `ImportBehavior` */
export const Mode = { Append: 0, Replace: 1 } as const

const optionsOf = (names: Record<string, string>) =>
  Object.entries(names).map(([value, key]) => ({ value, label: t(key) }))

export const scopeOptions = () =>
  optionsOf({
    [Scope.Container]: 'TEXT_ENUM_TransferScope_Container',
    [Scope.File]: 'TEXT_ENUM_TransferScope_Text_File',
    [Scope.Entries]: 'TEXT_ENUM_TransferScope_Text_Entries',
  })
export const filterOptions = () =>
  optionsOf({
    [Filter.All]: 'TEXT_ENUM_ExportModifier_All',
    [Filter.Modified]: 'TEXT_ENUM_ExportModifier_Modified_Only',
    [Filter.Unique]: 'TEXT_ENUM_ExportModifier_Unique_Only',
  })
export const modeOptions = () =>
  optionsOf({ [Mode.Append]: 'TEXT_ENUM_ImportBehavior_Append', [Mode.Replace]: 'TEXT_ENUM_ImportBehavior_Replace' })
export const nameOf = (options: { value: string; label: string }[], value: number) =>
  options.find((option) => option.value === String(value))?.label ?? ''

export const withinOptions = () =>
  optionsOf({
    PrimaryLanguage: 'TEXT_ENUM_SearchFilterType_Primary_Category',
    AllLanguages: 'TEXT_ENUM_SearchFilterType_All_Categories',
  } satisfies Record<TextSearchIn, string>)
export const byOptions = () =>
  optionsOf({
    All: 'TEXT_ENUM_SearchMatchType_All',
    Id: 'TEXT_ENUM_SearchMatchType_ID',
    Text: 'TEXT_ENUM_SearchMatchType_Text',
  } satisfies Record<TextSearchMatch, string>)

export const languageOptions = (languages: TextLanguageName[]) =>
  languages.map(({ category, name }) => ({ value: String(category), label: name }))
