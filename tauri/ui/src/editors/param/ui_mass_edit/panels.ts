import { onEvent } from '$lib/api'
import { definePanels, defineShortcuts, report } from '$lib/shell'

const popup = () => import('./popup')

// Not in the panel, which is closed at first
defineShortcuts([
  {
    id: 'ParamEditor_View_Mass_Edit',
    context: 'param',
    run: ({ api, view }) => (api ? popup().then(({ openPopup }) => openPopup(api, view)) : false),
  },
  {
    id: 'ParamEditor_Apply_Mass_Edit',
    context: 'param',
    run: ({ api, view }) => (api ? popup().then(({ applyInput }) => applyInput(api, view)) : false),
  },
])

onEvent('navigate', (event) => {
  if (!/^param\/menu\/massEditRegex(\/|$)/.test(event.command)) return
  popup()
    .then(({ follow }) => follow(event))
    .catch(report)
})

export default definePanels({
  'param/mass-edit': {
    title: 'PARAM_Tools_Header_Mass_Edit',
    dock: 'right',
    size: 0.28,
    open: false,
    load: () => import('./MassEdit.svelte'),
  },
})
