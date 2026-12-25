import { defineTools } from '$lib/shell'

export default defineTools({
  'file/search': {
    title: 'FILE_Tools_ViewToggle_Binder_Search',
    category: 'EDITOR_ToolCategory_Search',
    load: () => import('./Search.svelte'),
  },
  'file/exporter': {
    title: 'FILE_Tools_ViewToggle_File_Exporter',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Exporter.svelte'),
  },
  'file/unpacker': {
    title: 'FILE_Tools_ViewToggle_File_Unpacker',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./Unpacker.svelte'),
  },
})
