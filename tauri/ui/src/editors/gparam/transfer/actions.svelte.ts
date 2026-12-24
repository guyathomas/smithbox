import { mount, unmount } from 'svelte'
import { ApiError, platform, type ProjectApi } from '$lib/api'
import { confirm, isDialogOpen, t, type MenuItem } from '$lib/kit'
import { keyText, type Shortcut } from '$lib/shell'
import type {
  GparamDataSource,
  GparamLoaded,
  GparamTransferCheck,
  GparamTransferKind,
  GparamTransferPlace,
} from '../../../bindings/ed-gparam/transfer'
import type { GparamPanel } from '../../../bindings/ed-gparam/ui'
import { run, settingsOf } from '../ui/shared.svelte'
import { describeModes, modeSettings } from './modes'

const files = { filters: [{ name: 'JSON', extensions: ['json'] }], place: 'gparam-transfer' }

export const pickImport = () => platform.pickFile({ ...files, title: t('GPARAM_Transfer_Dialog_Import') })
export const pickExport = (fileName?: string) =>
  platform.pickSavePath({ ...files, title: t('GPARAM_Transfer_Dialog_Export'), ...(fileName ? { fileName } : {}) })

export const load = (api: ProjectApi, view: number, place: GparamTransferPlace, from: GparamDataSource) =>
  api.startTask('gparam/transfer/load', { view, place, from }).done

/**
 * Puts what was loaded into the selection. Asks first when that replaces everything in a file, and gives false when the user
 * doesn't want it.
 */
export async function apply(
  api: ProjectApi,
  view: number,
  place: GparamTransferPlace,
  { id }: GparamLoaded,
  { error, question }: GparamTransferCheck,
  mode: number | null = null,
): Promise<boolean> {
  if (error !== null) throw new ApiError({ code: 'Refused', message: error, details: null })
  if (question !== null) {
    const yes = await confirm({
      title: t('GPARAM_Transfer_Confirm_Title'),
      text: question,
      accept: t('GPARAM_Transfer_Confirm_Apply'),
      cancel: t('GPARAM_Transfer_Confirm_Cancel'),
      danger: true,
    })
    if (!yes) return false
  }
  await api.call('gparam/transfer/apply', { view, place, id, mode })
  return true
}

/** Shows a dialog that is gone when it is closed. */
async function openDialog(api: ProjectApi, view: number, loaded: GparamLoaded, isImport: boolean) {
  const { default: PasteDialog } = await import('./PasteDialog.svelte')
  const shown = mount(PasteDialog, {
    target: document.body,
    // After the dialog gave the focus back
    props: { api, view, loaded, isImport, onclose: () => setTimeout(() => void unmount(shown)) },
  })
}

export interface TransferActions {
  copy: () => void
  paste: () => void
  /** Asks how. */
  pasteSpecial: () => void
  export: () => void
  import: () => void
  canCopy: boolean
  canPaste: boolean
  /** What Paste does with each kind of data. */
  pasteTip: string
}

/** Copy and Paste for one of the lists of a view. Paste goes by what the clipboard holds, and not by the list. */
export function useTransfer(
  api: ProjectApi,
  view: { readonly view: number },
  kind: GparamTransferKind,
  panel: () => GparamPanel | undefined,
): TransferActions {
  const settings = settingsOf(modeSettings)

  async function paste() {
    const loaded = await load(api, view.view, 'Paste', { kind: 'Clipboard' })
    const check = await api.call('gparam/transfer/check', { view: view.view, place: 'Paste', mode: null })
    await apply(api, view.view, 'Paste', loaded, check)
  }

  async function importFile() {
    const path = await pickImport()
    if (path === null) return
    await openDialog(api, view.view, await load(api, view.view, 'Paste', { kind: 'File', path }), true)
  }

  async function exportFile() {
    const now = panel()
    const part = { Gparam: now?.file?.name, Group: now?.group?.key, Field: now?.field?.key, Values: now?.field?.key }
    // A key can have what the name of a file can't
    const path = await pickExport(`${(part[kind] ?? '').replace(/[<>:"/\\|?*]/g, '_')}.json`)
    if (path !== null) await api.startTask('gparam/transfer/export', { view: view.view, kind, path }).done
  }

  return {
    copy: () => run(api.startTask('gparam/transfer/copy', { view: view.view, kind }).done),
    paste: () => run(paste()),
    pasteSpecial: () =>
      run(
        load(api, view.view, 'Paste', { kind: 'Clipboard' }).then((loaded) =>
          openDialog(api, view.view, loaded, false),
        ),
      ),
    export: () => run(exportFile()),
    import: () => run(importFile()),
    get canCopy() {
      const now = panel()
      if (now?.doc == null) return false
      return { Gparam: true, Group: !!now.group, Field: !!now.field, Values: now.rows.length > 0 }[kind]
    },
    get canPaste() {
      return panel()?.doc != null
    },
    get pasteTip() {
      return t('GPARAM_Transfer_Paste_Action_TT', describeModes(settings.values))
    },
  }
}

/** Paste, Paste Special and Import, which aren't about a list. */
export const pasteItems = (act: TransferActions): MenuItem[] => [
  {
    label: t('GPARAM_Transfer_Paste_Action'),
    tip: act.pasteTip,
    shortcut: keyText('Paste'),
    disabled: !act.canPaste,
    onselect: act.paste,
  },
  {
    label: t('GPARAM_Transfer_Paste_Special_Action'),
    tip: t('GPARAM_Transfer_Paste_Special_Action_TT'),
    disabled: !act.canPaste,
    onselect: act.pasteSpecial,
  },
  {
    label: t('GPARAM_Transfer_Import_Action'),
    tip: t('GPARAM_Transfer_Import_Action_TT'),
    disabled: !act.canPaste,
    onselect: act.import,
  },
]

/** For the menu of a list. On a row the menu can open before the panel follows the click, so there it can always be copied. */
export function transferMenu(kind: GparamTransferKind, isRow: boolean, act: TransferActions): MenuItem[] {
  if (!isRow) return ['-', ...pasteItems(act)]
  const [paste, special, importFile] = pasteItems(act) as [MenuItem, MenuItem, MenuItem]
  // Paste is about the selection, which is what was clicked by then
  const enabled = (item: MenuItem): MenuItem => (typeof item === 'string' ? item : { ...item, disabled: false })
  return [
    '-',
    {
      label: t(`GPARAM_Transfer_Copy_Action_${kind}`),
      tip: t('GPARAM_Transfer_Copy_Action_TT'),
      shortcut: keyText('Copy'),
      onselect: act.copy,
    },
    enabled(paste),
    enabled(special),
    '-',
    {
      label: t(`GPARAM_Transfer_Export_Action_${kind}`),
      tip: t('GPARAM_Transfer_Export_Action_TT'),
      onselect: act.export,
    },
    enabled(importFile),
  ]
}

/** Copy and Paste for where the focus is. */
export function transferShortcuts(context: string, act: TransferActions): Shortcut[] {
  const when = (can: () => boolean, run: () => void) => () => (can() && !isDialogOpen() ? run() : false)
  return [
    { id: 'Copy', context, run: when(() => act.canCopy, act.copy) },
    { id: 'Paste', context, run: when(() => act.canPaste, act.paste) },
  ]
}
