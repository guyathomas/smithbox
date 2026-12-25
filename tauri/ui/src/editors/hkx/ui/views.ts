import type { Views } from '$lib/shell'
import type { HavokEditorId } from '../../../bindings/ed-havok/editor_ui'

export const viewsOf = (editor: HavokEditorId): Views => ({
  list: (api) => api.call('havok/views', { editor }),
  open: (api) => api.call('havok/view/open', { editor }),
  close: (api, view) => api.call('havok/view/close', { editor, view }),
  onactive: (api, view) => api.call('havok/view/activate', { editor, view }),
})
