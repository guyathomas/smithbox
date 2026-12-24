import { t, type MenuItem } from '$lib/kit'
import { defineMenus, defineShortcuts, defineTools, keyText, report } from '$lib/shell'
import { keptOf } from './state.svelte'

defineShortcuts(
  (['ParamEditor_Reload_All_Params', 'ParamEditor_Reload_Selected_Param'] as const).map((id) => ({
    id,
    context: 'param',
    run: ({ api, view }) => {
      // A key that does nothing here is free for another
      if (!api || keptOf(api).supported === false) return false
      keptOf(api)
        .reload(view, id === 'ParamEditor_Reload_All_Params')
        .catch(report)
      return true
    },
  })),
)

defineMenus({
  editor: 'param',
  more: [
    {
      label: 'PARAM_Tools_Header_Tools',
      items: ({ api, view }) => {
        if (!api) return []
        const kept = keptOf(api)
        const item = (
          text: string,
          id: 'ParamEditor_Reload_All_Params' | 'ParamEditor_Reload_Selected_Param',
          all: boolean,
        ): MenuItem => ({
          label: t(text),
          tip: t(`${text}_TT`, keyText(id)),
          shortcut: keyText(id),
          disabled: kept.unavailable ?? kept.busy,
          onselect: () => void kept.reload(view, all).catch(report),
        })
        const items = [
          item('PARAM_Tools_Reloader_Action_Current_Param', 'ParamEditor_Reload_Selected_Param', false),
          item('PARAM_Tools_Reloader_Action_All_Params', 'ParamEditor_Reload_All_Params', true),
        ]
        const reloader: MenuItem = {
          label: t('PARAM_Tools_Reloader_Header'),
          items,
          disabled: !kept.supported && t('PARAM_Tools_Reloader_No_Actions'),
        }
        return [{ label: t('PARAM_Tools_Header_Memory'), items: [reloader] }]
      },
    },
  ],
})

export default defineTools({
  'param/reloader': {
    title: 'PARAM_Tools_Reloader_Header',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('./Reloader.svelte'),
    available: (api) => api.call('param/reloader/panel', { view: 0 }).then(({ isSupported }) => isSupported),
  },
  'param/give': {
    title: 'PARAM_Tools_Give_Header',
    category: 'EDITOR_ToolCategory_Game_Memory',
    load: () => import('./Give.svelte'),
    available: (api) =>
      api.call('param/give/panel', { view: 0 }).then(({ items, spEffects }) => !!(items ?? spEffects)),
  },
})
