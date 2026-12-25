import { definePanels, defineViews } from '$lib/shell'

defineViews('file', {
  list: (api) => api.call('file/views'),
  open: (api) => api.call('file/view/open'),
  close: (api, view) => api.call('file/view/close', { view }),
  onactive: (api, view) => api.call('file/view/activate', { view }),
})

export default definePanels({
  'file/files': {
    title: 'FILE_FileBrowser_File_List',
    dock: 'left',
    size: 0.24,
    closable: false,
    load: () => import('./FileList.svelte'),
  },
  'file/item': {
    title: 'FILE_FileBrowser_Item_Viewer',
    dock: 'center',
    closable: false,
    load: () => import('./Item.svelte'),
  },
})
