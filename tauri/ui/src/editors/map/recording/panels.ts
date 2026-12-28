import { defineTools } from '$lib/shell'

defineTools({
  'map/camera-recording': {
    title: 'MAP_CameraRecord_Header',
    category: 'EDITOR_ToolCategory_Preview',
    load: () => import('./CameraRecord.svelte'),
  },
})
