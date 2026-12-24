/** What the tools put into the menus of the lists and of the editor. */
import type { ProjectApi } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import type { DocId } from '../../../bindings/contract'
import type { TextSyncSources } from '../../../bindings/ed-text/tools'
import type { TextPanel } from '../../../bindings/ed-text/ui'
import { onSelected, run } from '../ui/shared.svelte'
import { dump, exportTexts, importFile, importTexts } from './actions'
import { Filter, Mode, Scope } from './options'
import { exportsOf } from './state.svelte'

type Kind = keyof typeof Scope

const item = (key: string, onselect: () => void): MenuItem => ({ label: t(key), tip: t(`${key}_TT`), onselect })

const exportItems = (api: ProjectApi, view: number, kind: Kind): MenuItem[] => {
  const scope = Scope[kind]
  const name = { Container: 'Container', File: 'Text_File', Entries: 'Text_Entry' }[kind]
  // About entries the text for the other two is another one
  const of = kind === 'Entries' ? '_TextEntry' : ''
  const act = (filter: number) => () => onSelected(() => exportTexts(api, view, { scope, filter }))
  return [
    item(`TEXT_Exporter_Action_Export_${name}`, act(Filter.All)),
    ...(['Modified', 'Unique'] as const).map((filter): MenuItem => ({
      label: t(`TEXT_Exporter_Action_Export_${filter}`),
      tip: t(`TEXT_Exporter_Action_Export_${filter}${of}_TT`),
      onselect: act(Filter[filter]),
    })),
  ]
}

const importItems = (api: ProjectApi, view: number, kind: Kind): MenuItem[] => {
  const stored = exportsOf(api).peek()
  return (['Append', 'Replace'] as const).map((name): MenuItem => {
    const how = { scope: Scope[kind], mode: Mode[name] }
    const act = (what: () => Promise<unknown>) => () => onSelected(what)
    return {
      label: t(`TEXT_Importer_Header_${name}`),
      tip: t(`TEXT_Importer_Header_${name}_TT`),
      items: [
        {
          label: `${t('TEXT_Importer_Action_From_External_File')}...`,
          onselect: act(() => importFile(api, view, how)),
        },
        item(
          'TEXT_Importer_Action_From_Clipboard',
          act(() => importTexts(api, view, { kind: 'Clipboard' }, how)),
        ),
        '-',
        ...(stored.length
          ? stored.map(({ name, path, container, language }): MenuItem => ({
              label: name,
              tip: container
                ? t('TEXT_Importer_Source_TT', container, language ?? t('TEXT_DataTransfer_Source_Unknown'))
                : t('TEXT_Importer_Source_Unknown_TT'),
              onselect: act(() => importTexts(api, view, { kind: 'File', path }, how)),
            }))
          : [{ heading: t('TEXT_Importer_No_Exported_Text') }]),
      ],
    }
  })
}

/** For the menu of a list. */
export const transferMenu = (api: ProjectApi, view: number, kind: Kind): MenuItem[] => [
  '-',
  { label: t('TEXT_Exporter_Header_Export_Text'), items: exportItems(api, view, kind) },
  { label: t('TEXT_Importer_Header_Import_Text'), items: importItems(api, view, kind) },
]

/** Brings texts of another language into the shown container, or into one of its files. */
export const syncMenu = (
  api: ProjectApi,
  view: number,
  all: TextSyncSources[] | undefined,
  target: number | undefined,
  fmg: DocId | null,
): MenuItem[] => {
  const sources = all?.find(({ container }) => container === target)?.sources
  if (target === undefined || !sources?.length) return []
  return [
    {
      label: t('TEXT_LanguageSync_Header_Sync_With'),
      tip: t('TEXT_LanguageSync_Header_Sync_With_TT'),
      items: sources.map(({ container, language, name }): MenuItem => ({
        label: `${language}: ${name}`,
        tip: t('TEXT_LanguageSync_Action_Sync_From_Category_TT', language),
        onselect: () =>
          onSelected(() => api.startTask('text/sync/from', { view, target, source: container, fmg }).done),
      })),
    },
  ]
}

/** The menu Tools. */
export function toolsMenu(api: ProjectApi, view: number, panel: TextPanel | undefined): MenuItem[] {
  const kinds: [Kind, string, boolean][] = [
    ['Container', 'Container', !!panel?.container],
    ['File', 'Text_File', !!panel?.file],
    ['Entries', 'Text_Entry', !!panel?.selected && !panel.deleted],
  ]
  const of = (what: 'Import' | 'Export', items: typeof exportItems): MenuItem => ({
    label: t(what === 'Import' ? 'TEXT_DataTransfer_Header_Import' : 'TEXT_DataTransfer_Menu_Header_Export'),
    items: kinds.map(([kind, name, can]): MenuItem => ({
      label: t(`TEXT_DataTransfer_${what === 'Import' ? 'Header_Import' : 'Menu_Header'}_${name}`),
      tip: t(`TEXT_DataTransfer_${what === 'Import' ? 'Import' : 'Menu_Header'}_${name}_TT`),
      disabled: !can,
      items: can ? items(api, view, kind) : [],
    })),
  })
  return [
    { label: t('TEXT_DataTransfer_Menu_Header'), items: [of('Import', importItems), of('Export', exportItems)] },
    {
      label: `${t('TEXT_Dumper_Header_Text_Dump')}...`,
      tip: t('TEXT_Dumper_Action_Dump_TT'),
      onselect: () => run(dump(api)),
    },
  ]
}
