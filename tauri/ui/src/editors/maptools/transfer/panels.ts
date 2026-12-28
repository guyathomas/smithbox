import type { ProjectApi } from '$lib/api'
import { defineTools } from '$lib/shell'

const category = 'EDITOR_ToolCategory_Data'
const files = (api: ProjectApi) => api.call('map/transfer/files')
export default defineTools({
  'map/piece-port': {
    category,
    title: 'MAP_MapPiecePort_Status_Header',
    available: async (api) => (await files(api)).pieces,
    load: () => import('./Piece.svelte'),
  },
})
