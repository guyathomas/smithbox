import type { ProjectApi } from '$lib/api'
import { defineTools } from '$lib/shell'
import type { ListKind } from '../../../bindings/ed-maptools/lists'

const available = (kind: ListKind) => async (api: ProjectApi) =>
  (await api.call('map/lists/files', { kind })).length > 0
const category = 'EDITOR_ToolCategory_Data'
export default defineTools({
  'map/load-list': {
    title: 'MAP_FileTool_Load',
    category,
    load: () => import('./Load.svelte'),
    available: available('Load'),
  },
  'map/entry-file-list': {
    title: 'MAP_FileTool_Entry',
    category,
    load: () => import('./Entry.svelte'),
    available: available('Entry'),
  },
  'map/parts-token-id-list': {
    title: 'MAP_FileTool_Tokens',
    category,
    load: () => import('./Tokens.svelte'),
    available: available('Tokens'),
  },
  'map/ai-thread-info': {
    title: 'MAP_FileTool_Threads',
    category,
    load: () => import('./Threads.svelte'),
    available: available('Threads'),
  },
})
