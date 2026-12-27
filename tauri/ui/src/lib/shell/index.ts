/**
 * The window around the editors (tauri/docs/wave-1.md, core-shell-ui): rail, menu bar, docking, shortcuts, log. An editor
 * registers itself in `src/editors/<editor>/<package>/panels.ts`:
 *
 * ```ts
 * export default definePanels({
 *   'param/rows': { title: 'PARAM_ROWS', dock: 'left', load: () => import('./RowList.svelte') },
 * })
 * ```
 */
export {
  defineHistory,
  defineMenus,
  defineOverlays,
  definePages,
  definePanels,
  defineSaveCheck,
  defineShortcuts,
  defineTools,
  toolsIn,
  defineViews,
  type Context,
  type Menus,
  type Overlay,
  type Panel,
  type SaveCheck,
  type Shortcut,
  type Tool,
  type Views,
} from './define'
export { default as EditorHost } from './EditorHost.svelte'
export { default as FloatingWindow, type Place } from './FloatingWindow.svelte'
export { report } from './report'
export { settingsOf } from './settings.svelte'
export { default as Shell } from './Shell.svelte'
export { default as StepList } from './StepList.svelte'
export {
  activateEditor,
  activeContext,
  asksAboutHeld,
  navigate,
  openPanel,
  openTool,
  redo,
  saveAll,
  saveCurrent,
  saveWith,
  shell,
  undo,
} from './state.svelte'
export { Job } from './job.svelte'
export { keyText } from './shortcuts.svelte'
export { startShell } from './start'
export { closeProject, defineDrafts, exitProgram, reloadProject, removeProject, type Draft } from './unsaved.svelte'
export { useView, type PanelView } from './view'
