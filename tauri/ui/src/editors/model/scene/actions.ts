import type { ProjectApi } from '$lib/api'
import { afterSelecting, t, type MenuItem } from '$lib/kit'
import { item } from '../ui/menus'
import { run } from '../ui/shared.svelte'

/** What can be done with the viewport of a view, from its own menu and that of the contents. */
export function inViewport(api: ProjectApi, viewport: number | undefined) {
  // With the row that was just clicked
  const act = (work: (viewport: number) => Promise<unknown>) => {
    if (viewport !== undefined) run(afterSelecting(() => work(viewport)))
  }
  const frame = () => act((viewport) => api.call('model/viewport/frame', { viewport }))
  const pull = () => act((viewport) => api.call('model/viewport/pull', { viewport }))
  const refresh = () => act((viewport) => api.call('model/viewport/refresh', { viewport }))
  const disabled = viewport === undefined
  const items = (title = 'MODEL_Tools_Action_Frame_Menu_Title'): MenuItem[] => [
    item(title, frame, {
      tip: t('MODEL_Tools_Action_Frame_Menu_TT'),
      disabled,
      shortcut: 'Frame',
    }),
    item('MODEL_Tools_Action_Pull_Title', pull, {
      tip: t('MODEL_Tools_Action_Pull_Menu_TT'),
      disabled,
      shortcut: 'Pull',
    }),
  ]
  return { frame, pull, refresh, items }
}
