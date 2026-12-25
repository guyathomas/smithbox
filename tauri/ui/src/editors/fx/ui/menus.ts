/** The menus of the effect list. */
import type { ProjectApi } from '$lib/api'
import { t, type MenuAction, type MenuItem } from '$lib/kit'
import { keyText, navigate, report } from '$lib/shell'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import type { FxLink } from '../../../bindings/ed-fx/edits'
import type { FxRow } from '../../../bindings/ed-fx/ui_list'
import { nameOf, run, type FxSettings } from './shared.svelte'

export interface More {
  tip?: string | undefined
  /** Why it can't be done now. */
  disabled?: boolean | string
  shortcut?: KeybindId
  danger?: boolean
}
export const item = (label: string, onselect: () => unknown, { shortcut, ...more }: More = {}): MenuItem => ({
  label,
  onselect: () => void onselect(),
  ...more,
  ...(shortcut ? { shortcut: keyText(shortcut) } : {}),
})

export const onOff = (
  { values, set }: FxSettings,
  key: keyof FxSettings['values'],
  text: string,
  tip = `${text}_TT`,
): MenuAction => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

export interface ListActions {
  importFile: () => void
  check: () => void
}
/** Why there is no project check, or that there is one. */
export const checkState = (isOlder: boolean) => ({
  tip: t('FX_EffectList_Project_Check_TT'),
  disabled: isOlder && t('FX_Structure_TT'),
})

export const listCog = (
  settings: FxSettings,
  { importFile, check }: ListActions,
  extension: string,
  isOlder: boolean,
): MenuItem[] => [
  item(t('FX_Cog_Import'), importFile, { tip: t('FX_EffectList_Import_TT', extension) }),
  item(t('FX_EffectList_Project_Check'), check, checkState(isOlder)),
  '-',
  onOff(settings, 'FxEditor_EffectList_Display_Aliases', 'FX_Cog_Show_Aliases'),
  {
    ...onOff(settings, 'FxEditor_EffectList_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
    disabled: !settings.values.FxEditor_EffectList_Display_Aliases,
  },
  onOff(settings, 'FxEditor_EffectList_Group_By_Binder', 'FX_Cog_Group_By_Binder'),
]

/** In the File menu. */
export const fileMenu = (settings: FxSettings, effect: FxRow | undefined, reload: () => void): MenuItem[] => [
  item(t('FX_Menu_Reload'), reload, { tip: t('FX_Menu_Reload_TT'), disabled: !effect?.isOpen }),
  '-',
  onOff(settings, 'FxEditor_Allow_Automatic_Save', 'EDITOR_Menubar_Allow_Automatic_Save'),
]

/** What the menu of an effect, or of several, does. */
export interface EffectActions {
  copyIds: () => void
  reload: () => void
  duplicate: () => void
  binders: () => void
  remove: () => void
  changeId: () => void
  revert: () => void
  compareVanilla: () => void
  comparePair: () => void
  compareWith: () => void
  favorite: (isFavorite: boolean) => void
  alias: () => void
  exportFiles: () => void
}

export function effectMenu(
  targets: FxRow[],
  extension: string,
  actions: EffectActions,
  uses: { usedBy: MenuItem[]; starts: MenuItem[] },
): MenuItem[] {
  const [first] = targets
  if (!first) return []
  const isSingle = targets.length === 1
  const more = !isSingle
  const versions = targets.some(({ hasVersions }) => hasVersions) && t('FX_EffectList_Versions_TT')
  const canRevert = targets.some(({ canRevert }) => canRevert)
  const areFavorites = targets.every(({ isFavorite }) => isFavorite)
  const text = (key: string, onselect: () => unknown, state: More = {}) =>
    item(t(`FX_EffectList_${key}`), onselect, { tip: t(`FX_EffectList_${key}_TT`), ...state })
  return [
    ...(more ? [{ heading: t('FX_EffectList_Targets', targets.length) }] : []),
    text('Copy_Id', actions.copyIds),
    text('Reload', actions.reload, { disabled: more || !first.isOpen }),
    '-',
    text('Duplicate', actions.duplicate, { disabled: more, shortcut: 'Duplicate' }),
    text('Binders', actions.binders, { disabled: versions }),
    text('Delete', actions.remove, { danger: true, shortcut: 'Delete' }),
    text('Change_Id', actions.changeId, { disabled: more || versions }),
    '-',
    text('Revert', actions.revert, { disabled: !canRevert && t('FX_EffectList_Revert_None_TT') }),
    text('Compare_Vanilla', actions.compareVanilla, { disabled: more || !first.canCompare }),
    targets.length === 2
      ? text('Compare_Pair', actions.comparePair)
      : text('Compare_With', actions.compareWith, { disabled: more }),
    '-',
    ...(isSingle
      ? [
          { label: t('FX_EffectList_Used_By'), tip: t('FX_EffectList_Used_By_TT'), items: uses.usedBy },
          { label: t('FX_EffectList_Starts'), tip: t('FX_EffectList_Starts_TT'), items: uses.starts },
          '-' as const,
        ]
      : []),
    text(areFavorites ? 'Unfavorite' : 'Favorite', () => actions.favorite(!areFavorites), {
      tip: t('FX_EffectList_Favorite_TT'),
    }),
    text('Edit_Alias', actions.alias, { disabled: more }),
    item(t(`FX_EffectList_Export${more ? '_Many' : ''}`, extension), actions.exportFiles, {
      tip: t('FX_EffectList_Export_TT', extension),
    }),
  ]
}

/** As many as a menu has room for. */
const MOST = 50
const none = (): MenuItem => ({ heading: t('FX_EffectList_None') })
function entries<T>(all: T[], entry: (one: T) => MenuItem): MenuItem[] {
  if (!all.length) return [none()]
  const rest = all.length - MOST
  return [...all.slice(0, MOST).map(entry), ...(rest > 0 ? [{ heading: t('FX_EffectList_More', rest) }] : [])]
}

/** What uses an effect, and what it starts. Both are asked for when the menu opens. */
export async function usesOf(
  api: ProjectApi,
  { doc, id }: FxRow,
  go: (id: number) => void,
  scan: { running: boolean; start: () => void },
): Promise<{ usedBy: MenuItem[]; starts: MenuItem[] }> {
  const open = (command: string) => () => run(navigate(command, api.id))
  const link = (link: FxLink): MenuItem => {
    const label = link.doc === null ? t('FX_EffectList_Missing_Effect', link.name) : nameOf(link)
    return { label, disabled: link.doc === null, onselect: () => go(link.id) }
  }
  const [known, references, others] = await Promise.all([
    api.call('fx/lookups/used-by', { doc }),
    api.call('fx/references/info'),
    api.call('fx/references/uses', { id }),
  ])
  const effects: MenuItem[] = known.isScanned
    ? entries(known.startedBy, link)
    : [
        { heading: t(scan.running ? 'FX_List_Scanning' : 'FX_EffectList_Scan_Needed') },
        ...(scan.running ? [] : [item(t('FX_EffectList_Scan'), scan.start)]),
      ]
  return {
    usedBy: [
      { heading: t('FX_EffectList_Used_By_Effects') },
      ...effects,
      '-',
      { heading: t('FX_EffectList_Used_By_Params') },
      ...(known.params
        ? entries(known.params, ({ param, row, rowName, field, command }) => ({
            label: `${param} ${row}${rowName && ` ${rowName}`} : ${field}`,
            onselect: open(command),
          }))
        : [{ heading: t('FX_EffectList_Params_Unavailable') }]),
      '-',
      { heading: t('FX_ReferencesTool_External_Header') },
      ...(references
        ? entries(others, ({ Kind, Label, Command }) => ({
            label: `[${Kind}]  ${Label}`,
            ...(Command === null ? { disabled: t('FX_ReferencesTool_No_Command') } : { onselect: open(Command) }),
          }))
        : [{ heading: t('FX_ReferencesTool_External_Not_Scanned') }]),
    ],
    starts: entries(known.starts, link),
  }
}

export const failedUses = (error: unknown): { usedBy: MenuItem[]; starts: MenuItem[] } => {
  report(error)
  return { usedBy: [none()], starts: [none()] }
}
