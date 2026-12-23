/** Editors that stand in for the real ones, which are written against the same functions. */
import { definePanels, defineTools, defineViews } from '..'

export const demoViews = { open: [] as number[], next: 1 }

export function defineDemo() {
  demoViews.open = []
  demoViews.next = 1
  definePanels({
    'param/params': {
      title: 'PARAM_ParamWindow_ParamList',
      dock: 'left',
      size: 0.18,
      load: () => import('./Params.svelte'),
    },
    'param/rows': { title: 'Rows', dock: 'left', size: 0.26, load: () => import('./RowList.svelte') },
    'param/fields': { title: 'Fields', dock: 'center', load: () => import('./Fields.svelte') },
    'param/history': {
      title: 'PARAM_EditHistory_Menu',
      dock: 'right',
      open: false,
      load: () => import('./Note.svelte'),
    },
    'text/entries': { title: 'Entries', load: () => import('./Note.svelte') },
    'project/projects': { title: 'PROJECT_Editor_Title', load: () => import('./Note.svelte') },
    'settings/pages': { title: 'SETTINGS_Editor_Title', load: () => import('./Note.svelte') },
  })
  defineTools({
    'param/mass-edit': {
      title: 'Mass Edit',
      category: 'EDITOR_ToolCategory_Data',
      load: () => import('./Note.svelte'),
    },
    'param/csv': {
      title: 'Import and Export',
      category: 'EDITOR_ToolCategory_Data',
      load: () => import('./Fields.svelte'),
    },
    'param/find': { title: 'Find Rows', category: 'EDITOR_ToolCategory_Search', load: () => import('./Note.svelte') },
  })
  defineViews('param', {
    open: async () => {
      const view = demoViews.next++
      demoViews.open.push(view)
      return view
    },
    close: async (_, view) => void (demoViews.open = demoViews.open.filter((one) => one !== view)),
  })
}
