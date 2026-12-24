import { t } from '$lib/kit'
import type { TextPanel } from '../../../bindings/ed-text/ui'
import { Scope } from './options'

/** Why a scope can't be used with what the view shows, or undefined when it can. */
export function missing(panel: TextPanel | undefined, scope: number): string | undefined {
  if (!panel?.container) return t('TEXT_DataTransfer_Log_No_Container_Selected')
  if (scope !== Scope.Container && !panel.file) return t('TEXT_DataTransfer_Log_No_Text_File_Selected')
  if (scope === Scope.Entries && (!panel.selected || panel.deleted))
    return t('TEXT_DataTransfer_Log_No_Text_Entry_Selected')
  return undefined
}
