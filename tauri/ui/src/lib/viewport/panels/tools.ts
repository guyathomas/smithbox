import { callApp } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { defineTools, openTool } from '$lib/shell'

const controls = [
  ['rendering', 'VIEWPORT_Rendering_Tool_Header', () => import('./rendering/Tool.svelte')],
  ['camera', 'VIEWPORT_Editor_Camera', () => import('./CameraTool.svelte')],
  ['grids', 'VIEWPORT_Editor_Grids', () => import('./GridTool.svelte')],
  ['resources', 'VIEWPORT_Editor_Resources', () => import('./ResourcesTool.svelte')],
] as const

/** The editors with a grid set in sb_viewport::GridEditor. */
const grids = new Set(['map', 'model', 'tae', 'gparam', 'fx', 'lua', 'animation'])

function toolsFor(editor: string) {
  return controls.filter(([name]) => name !== 'grids' || grids.has(editor))
}

const developerTool = (editor: string, name: string) => name === 'resources' && (editor === 'map' || editor === 'model')

const developerEnabled = async () =>
  !!(await callApp('settings/get', { keys: ['Developer_Enable_Tools'] })).Developer_Enable_Tools

export function viewportTools(editor: string) {
  for (const [name, title, load] of toolsFor(editor)) {
    const category = name === 'rendering' ? 'EDITOR_ToolCategory_Rendering' : 'EDITOR_ToolCategory_Viewport'
    const tool = developerTool(editor, name)
      ? { title: 'REND_Tool_Resource_Monitor', category, load, available: developerEnabled }
      : { title, category, load }
    // Main used short IDs for these tools. Saved links should reach the same instance.
    const aliases = (editor === 'map' || editor === 'model') && name !== 'camera' ? [`${editor}/${name}`] : []
    defineTools({ [`${editor}/viewport-${name}`]: { ...tool, aliases } })
  }
}

export function controlMenu(editor: string, developer = false): MenuItem[] {
  return toolsFor(editor)
    .filter(([name]) => developer || !developerTool(editor, name))
    .map(([name, title]) => ({
      label: t(developerTool(editor, name) ? 'REND_Tool_Resource_Monitor' : title),
      onselect: () => {
        openTool(`${editor}/viewport-${name}`)
      },
    }))
}
