import { definePanels, defineTools, defineViews } from '$lib/shell'

defineViews('text', {
  list: async (api) => (await api.call('text/views')).views,
  open: (api) => api.call('text/view/open'),
  close: (api, view) => api.call('text/view/close', { view }),
  onactive: (api, view) => api.call('text/view/activate', { view }),
})

defineTools({
  'text/history': {
    title: 'TEXT_Tools_Undo_History',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./History.svelte'),
  },
  'text/creator': {
    title: 'TEXT_Tools_Header_Text_Entry_Creator',
    category: 'EDITOR_ToolCategory_Authoring',
    load: () => import('./Creator.svelte'),
  },
})

export default definePanels({
  'text/containers': {
    title: 'TEXT_Window_Container_List',
    dock: 'left',
    size: 0.17,
    closable: false,
    load: () => import('./ContainerList.svelte'),
  },
  'text/files': {
    title: 'TEXT_Window_File_List',
    dock: 'left',
    size: 0.17,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'text/entries': {
    title: 'TEXT_Window_Text_Entries',
    dock: 'center',
    size: 0.3,
    closable: false,
    load: () => import('./EntryList.svelte'),
  },
  'text/contents': {
    title: 'TEXT_Window_Text_Content',
    dock: 'center',
    closable: false,
    load: () => import('./Contents.svelte'),
  },
})
