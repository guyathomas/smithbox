import { onEvent } from '$lib/api'
import { defineTools } from '$lib/shell'
import { sendSearch } from './shared.svelte'

onEvent('navigate', ({ command, project }) => {
  const [editor, action, field, value] = command.split('/')
  if (editor === 'map' && action === 'propsearch' && field) {
    sendSearch(project, field, value && value !== 'selectFirstResult' ? value : '')
  }
})

export default defineTools({
  'map/local-search': {
    title: 'MAP_Query_Local',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Local.svelte'),
  },
  'map/global-search': {
    title: 'MAP_Query_Global',
    category: 'EDITOR_ToolCategory_General',
    load: () => import('./Global.svelte'),
  },
  'map/mass-preview': {
    title: 'MAP_Query_Mass_Preview',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./MassEdit.svelte'),
  },
})
