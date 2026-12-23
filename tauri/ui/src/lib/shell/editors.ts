/** The editors in the order of the rail, as `EditorRegistry.cs` has them. */
import type { EditorInfo } from './define'

export const PROJECT = 'project'
export const SETTINGS = 'settings'

/** The first and the last button of the rail. They need no project. */
export const projectEditor: EditorInfo = { id: PROJECT, title: 'PROJECT_Editor_Title', icon: 'Home', category: '' }
export const settingsEditor: EditorInfo = { id: SETTINGS, title: 'SETTINGS_Editor_Title', icon: 'Cog', category: '' }

export const editors: readonly EditorInfo[] = [
  { id: 'file', title: 'FILE_FileBrowser_Stub', icon: 'FolderOpen', category: 'Project' },
  { id: 'map', title: 'MAP_Editor_Stub', icon: 'Map', category: 'World' },
  { id: 'model', title: 'MODEL_Window_Model_Editor', icon: 'Cube', category: 'Assets' },
  { id: 'material', title: 'MAT_Editor_Stub', icon: 'PaintBrush', category: 'Assets' },
  { id: 'texture', title: 'TEXVIEW_Texture_Viewer_Stub', icon: 'PictureO', category: 'Assets' },
  { id: 'fx', title: 'FX_Window_Fx_Editor', icon: 'Magic', category: 'Assets' },
  { id: 'hkx', title: 'HAVOK_Window_Havok_Editor', icon: 'Cogs', category: 'Assets' },
  { id: 'tae', title: 'TAE_Editor_Title', icon: 'HourglassHalf', category: 'Animation' },
  { id: 'cutscene', title: 'CUTSCENE_Window_Cutscene_Editor', icon: 'VideoCamera', category: 'Animation' },
  { id: 'animation', title: 'ANIM_Window_Animation_Editor', icon: 'Male', category: 'Animation' },
  { id: 'behavior', title: 'BHV_Editor_Stub', icon: 'Sitemap', category: 'Animation' },
  { id: 'param', title: 'PARAM_Window_Param_Editor', icon: 'Table', category: 'Data' },
  { id: 'projectile', title: 'PROJECTILE_Window_Projectile_Editor', icon: 'Rocket', category: 'Data' },
  { id: 'facegen', title: 'FACEGEN_Window_FaceGen_Editor', icon: 'User', category: 'Data' },
  { id: 'text', title: 'TEXT_Window_TextEditor', icon: 'Font', category: 'Data' },
  { id: 'gparam', title: 'GPARAM_Editor_Stub', icon: 'SunO', category: 'Data' },
  { id: 'emevd', title: 'EMEVD_Editor_Stub', icon: 'Code', category: 'Scripting' },
  { id: 'esd', title: 'ESD_Editor_Stub', icon: 'Hashtag', category: 'Scripting' },
  { id: 'lua', title: 'LUA_Editor_Stub', icon: 'FileCodeO', category: 'Scripting' },
  { id: 'sound', title: 'SOUND_Editor_Stub', icon: 'VolumeUp', category: 'Audio' },
]

export const editorInfo = (id: string): EditorInfo | undefined =>
  [projectEditor, ...editors, settingsEditor].find((editor) => editor.id === id)

/** `order` first, then those it doesn't have, in the order above. */
export function inOrder(shown: readonly EditorInfo[], order: readonly string[]): EditorInfo[] {
  const rank = (editor: EditorInfo) => {
    const at = order.indexOf(editor.id)
    return at < 0 ? order.length : at
  }
  // The sort is stable
  return [...shown].sort((a, b) => rank(a) - rank(b))
}

/**
 * The whole order after `id` was moved over `target`. Editors that this project doesn't show keep their places for others.
 */
export function moved(order: readonly string[], id: string, target: string): string[] {
  const all = inOrder(editors, order).map((editor) => editor.id)
  const from = all.indexOf(id)
  const to = all.indexOf(target)
  if (from < 0 || to < 0 || from === to) return all
  all.splice(from, 1)
  all.splice(to, 0, id)
  return all
}
