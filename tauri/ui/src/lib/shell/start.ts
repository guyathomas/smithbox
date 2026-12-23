import { callApp } from '$lib/api'
import { defineShortcuts } from './define'
import { flushLayout, loadLayout } from './layout'
import { startLog } from './log.svelte'
import { report, reportAll } from './report'
import { redo, saveCurrent, shell, undo } from './shell.svelte'
import { startShortcuts } from './shortcuts.svelte'
import { toolsPanel, panels } from './define'
import { watchClosing } from './unsaved.svelte'

/** What works in every editor. An editor that needs it otherwise defines the same action for its own context. */
function commonShortcuts() {
  return defineShortcuts([
    // The C# program looks for these two before it asks whether a text is being typed
    { id: 'Save', whileTyping: true, run: saveCurrent },
    {
      id: 'Toggle_Tools_Menu',
      whileTyping: true,
      run: () => {
        const { dock } = shell
        const tools = dock && toolsPanel(dock.editor)
        if (!tools || !panels.has(tools)) return false
        dock.toggle(tools)
      },
    },
    { id: 'Undo', run: undo },
    { id: 'Redo', run: redo },
    { id: 'Undo_Repeat', repeat: true, run: undo },
    { id: 'Redo_Repeat', repeat: true, run: redo },
  ])
}

/** Rust loads the page again when it hears nothing for a while. */
function stayAlive() {
  const tell = () => {
    callApp('page/alive', { visible: document.visibilityState === 'visible' }).catch(() => {})
  }
  tell()
  const timer = setInterval(tell, 2000)
  document.addEventListener('visibilitychange', tell)
  return () => {
    clearInterval(timer)
    document.removeEventListener('visibilitychange', tell)
  }
}

/** Loads what the shell shows. After `startKit()` and before `<Shell />`. Returns what ends it, for tests. */
export async function startShell(): Promise<() => void> {
  const stops = [reportAll(), stayAlive(), commonShortcuts(), watchClosing()]
  addEventListener('pagehide', flushLayout)
  stops.push(() => removeEventListener('pagehide', flushLayout))
  // First, as the others may have something to say
  stops.push(await startLog())
  await loadLayout().catch(report)
  stops.push(...(await Promise.all([startShortcuts(), shell.start()])))
  return () => stops.reverse().forEach((stop) => stop())
}
