import { startAppTask } from '$lib/api'
import { t } from '$lib/kit'
import { defineMenus, definePanels, report } from '$lib/shell'
import type { Saved } from '../../../bindings/ed-project/preferences_ui'
import { resetPreferences, resetShortcuts } from './store.svelte'

/** They are saved a second after each change anyway. */
const save = (what: Saved) => () => void startAppTask('settings/save', what).done.catch(report)

defineMenus({
  editor: 'settings',
  file: () => [
    { label: t('SETTINGS_Action_Save_Preferences'), icon: 'FloppyO', onselect: save('Preferences') },
    { label: t('SETTINGS_Action_Save_Shortcuts'), icon: 'FloppyO', onselect: save('Shortcuts') },
    '-',
    {
      label: t('SETTINGS_Action_Revert_Preferences'),
      tip: t('PREF_Action_Revert_All_TT'),
      onselect: () => void resetPreferences().catch(report),
    },
    { label: t('SETTINGS_Action_Revert_Shortcuts'), onselect: () => void resetShortcuts().catch(report) },
  ],
})

export default definePanels({
  'settings/help': {
    title: 'PROGRAM_Menu_Header_Help',
    dock: 'left',
    size: 0.2,
    load: () => import('./Help.svelte'),
  },
  'settings/preferences': {
    title: 'PREF_Window_Preferences',
    closable: false,
    load: () => import('./Preferences.svelte'),
  },
  'settings/keybinds': {
    title: 'INPUT_Window_Shortcuts',
    dock: 'right',
    size: 0.35,
    load: () => import('./Shortcuts.svelte'),
  },
})
