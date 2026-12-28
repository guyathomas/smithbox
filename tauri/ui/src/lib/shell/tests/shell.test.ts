import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page, userEvent, type Locator } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { tick } from 'svelte'
import { ApiError } from '$lib/api'
import { fakeLists } from '$lib/kit/testing'
import { setLook, setTexts, startKit } from '$lib/kit'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import {
  asksAboutHeld,
  defineHistory,
  defineMenus,
  defineOverlays,
  definePages,
  definePanels,
  defineSaveCheck,
  defineShortcuts,
  defineTools,
  navigate,
  openTool,
  saveAll,
  Shell,
  shell,
  startShell,
  undo,
} from '..'
import { clearLog, log } from '../log.svelte'
import { texts } from '../demo/assets'
import { histories, overlays, pages, panels, saveChecks, tools, views } from '../define'
import Notice from './Notice.test.svelte'
import { demoViews, defineDemo } from '../demo/panels'
import { inOrder, moved, editors } from '../editors'
import { defaultKeys, fakeProgram, type FakeProgram } from '../testing'
import { setSetting, unsaved } from '../state.svelte'
import { answerPrompt, closeProject, exitProgram, prompt } from '../unsaved.svelte'

let program: FakeProgram
let stops: (() => void)[] = []

async function start(prepare?: (program: FakeProgram) => void, reload = false) {
  if (!reload) {
    sessionStorage.clear()
    defineDemo()
    program = fakeProgram({ 'settings/localization': () => ({ language: 'English', texts }) })
    const npcs = Array.from({ length: 50 }, (_, at) => ({ id: at + 1, cells: [`${at} npc`] }))
    program.mock.use(fakeLists({ npcs }, program.mock.emit).handlers)
  }
  prepare?.(program)
  const kit = await startKit()
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(Shell)
  Object.assign((container as HTMLElement).style, { width: '1200px', height: '700px' })
  stops.push(() => void unmount())
}

const stop = () =>
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
beforeEach(async () => {
  await page.viewport(1200, 700)
})
afterEach(async () => {
  answerPrompt('cancel')
  await vi.waitFor(() => expect(prompt.action).toBeUndefined())
  stop()
  // What is open belongs to one test
  shell.docks.clear()
  shell.logOpen = undefined
  unsaved.failed = []
  panels.delete('param/newer')
  panels.delete('project/more')
  tools.delete('param/designs')
  tools.delete('param/draft')
  overlays.clear()
  saveChecks.clear()
})

const shown = () => document.querySelector<HTMLElement>('[data-editor-shown]')!
const panel = (id: string) => shown()?.querySelector<HTMLElement>(`[data-panel="${id}"]`)
const rail = () => [...document.querySelectorAll<HTMLElement>('[data-rail]')].map((one) => one.dataset.rail)
const show = async (editor: string, first: string) => {
  shell.activate(editor)
  // The panel loads its component on demand, just like the overlays below.
  await vi.waitFor(() => expect(panel(first)?.childElementCount).toBeGreaterThan(0), { timeout: 10_000 })
}
const button = (name: string) => page.getByRole('button', { name, exact: true })

const contains = (locator: Locator, text: string) =>
  // Avoid formatting the entire shell as a missing-element error while the module loads.
  vi.waitFor(() => expect(locator.query()?.textContent ?? '').toContain(text), { timeout: 10_000 })

function press(target: EventTarget, code: string, how: KeyboardEventInit = {}) {
  const event = new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true, composed: true, ...how })
  target.dispatchEvent(event)
  return event
}

test('while a text has the focus, no key of an edit leaves it but Save and the tools', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/fields@0')
  const fields = panel('param/fields@0')!
  await vi.waitFor(() => expect(fields.querySelector('input')).not.toBeNull())
  const input = fields.querySelector('input')!

  const keys = Object.entries(defaultKeys).filter(([, bindings]) => bindings?.some((one) => one.code))
  expect(keys.length).toBeGreaterThan(100)
  const typing: string[] = []
  const missed: string[] = []
  for (const [id, bindings] of keys) {
    const { code, ctrl, shift, alt } = bindings.find((one) => one.code)!
    const how = { ctrlKey: ctrl, shiftKey: shift, altKey: alt }
    // Save and the tools are the shell's own
    if (id === 'Save' || id === 'Toggle_Tools_Menu') continue
    const run = vi.fn()
    const remove = defineShortcuts([{ id: id as KeybindId, context: 'param/fields', run }])
    input.focus()
    press(input, code!, how)
    if (run.mock.calls.length) typing.push(id)
    fields.focus()
    press(fields, code!, how)
    if (run.mock.calls.length !== 1) missed.push(id)
    remove()
  }
  expect(typing).toEqual([])
  expect(missed).toEqual([])

  // The text that is being typed is part of what is saved
  input.focus()
  input.select()
  await userEvent.keyboard('Radahn')
  await userEvent.keyboard('{ControlOrMeta>}s{/ControlOrMeta}')
  await vi.waitFor(() =>
    expect(program.saved).toEqual([{ project: 1, editor: 'param', scope: { kind: 'Current', view: 1 } }]),
  )
  expect(input.value).toBe('Radahn')

  const [tools] = defaultKeys.Toggle_Tools_Menu!
  const how = { ctrlKey: tools!.ctrl, shiftKey: tools!.shift, altKey: tools!.alt }
  expect(panel('param/tools')).not.toBeNull()
  press(input, tools!.code!, how)
  await vi.waitFor(() => expect(panel('param/tools')).toBeNull())
})

test('a key goes to the closest of its actions, in the active view', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  const said: string[] = []
  const add = (name: string, context: string | undefined, result?: false) =>
    defineShortcuts([{ id: 'Copy', context, run: () => (said.push(name), result) }])
  const rows = panel('param/rows@0')!
  const copy = () => {
    said.length = 0
    press(document.activeElement!, 'KeyC', { ctrlKey: true })
    return said.join()
  }
  const removes = [add('all', undefined), add('rows', 'param/rows'), add('param', 'param'), add('text', 'text')]
  rows.focus()
  expect(copy()).toBe('rows')
  panel('param/fields@0')!.focus()
  expect(copy()).toBe('param')
  // One that says it wasn't meant passes it on
  removes.push(add('no', 'param', false))
  expect(copy()).toBe('no,param')
  removes.forEach((remove) => remove())

  // The page can't be loaded again or searched by the browser
  expect(press(rows, 'F5').defaultPrevented).toBe(true)
  expect(press(rows, 'KeyF', { ctrlKey: true }).defaultPrevented).toBe(true)
  expect(press(rows, 'KeyX').defaultPrevented).toBe(false)
})

test('each open panel follows the title setting without remounting its editor', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/fields@0')
  const box = panel('param/fields@0')!
  await vi.waitFor(() => expect(box.querySelector('input')).not.toBeNull())
  const input = box.querySelector('input')
  const header = () => box.querySelector(':scope > h2')
  expect(header()).toBeNull()
  try {
    setLook({ Interface_Display_Title_Headers: true })
    await tick()
    expect(header()?.textContent).toBe(box.getAttribute('aria-label'))
  } finally {
    setLook({ Interface_Display_Title_Headers: false })
  }
  await tick()
  expect(header()).toBeNull()
  expect(box.querySelector('input')).toBe(input)
})

test('the layout survives a restart', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  shell.dock!.close('param/params')
  await shell.dock!.addView()
  shell.dock!.show('param/history')
  await vi.waitFor(() => expect(panel('param/history@1')).not.toBeNull())
  // dockview puts what is in a panel into its place a frame later
  await new Promise((resolve) => setTimeout(resolve, 100))
  const group = panel('param/rows@0')!.getBoundingClientRect()
  await vi.waitFor(() => expect(program.layout).toContain('param/history@1'))
  const keys = [...shell.dock!.open].sort()
  expect(keys).not.toContain('param/params@0')

  stop()
  shell.docks.clear()
  demoViews.open = []
  await start(undefined, true)
  await show('param', 'param/rows@0')
  expect([...shell.dock!.open].sort()).toEqual(keys)
  // The views are new ones, in the old places
  expect(shell.dock!.views.map((view) => [view.slot, view.view])).toEqual([
    [0, 3],
    [1, 4],
  ])
  await vi.waitFor(() => {
    const after = panel('param/rows@0')!.getBoundingClientRect()
    expect(Math.abs(after.width - group.width)).toBeLessThan(3)
    expect(Math.abs(after.left - group.left)).toBeLessThan(3)
  })

  // A panel that came with a newer version is there, one that the user closed isn't
  stop()
  shell.docks.clear()
  definePanels({ 'param/newer': { title: 'Newer', dock: 'bottom', load: () => import('../demo/Note.svelte') } })
  await start(undefined, true)
  await show('param', 'param/newer@0')
  expect(panel('param/params@0')).toBeNull()
  expect(panel('param/newer@0')!.clientHeight).toBeLessThan(300)
  shell.dock!.reset()
  await vi.waitFor(() => expect(panel('param/params@0')).not.toBeNull())
})

test.each([
  { existing: [8], restore: true, expected: ['restore'] },
  { existing: [], restore: true, expected: ['open', 'restore'] },
  { existing: [8], restore: false, expected: ['open'] },
])(
  'a saved slot can preserve a link during layout restoration ($existing, $restore)',
  async ({ existing, restore, expected }) => {
    const calls: string[] = []
    let next = 8 + existing.length
    const add = (action: string) => async () => {
      calls.push(action)
      return next++
    }
    await start((program) => {
      program.addProject('One')
      program.layout = JSON.stringify({ version: 1, editors: { param: { slots: [0, 3] } } })
      const how = views.get('param')!
      how.list = async () => existing
      how.open = add('open')
      if (restore) how.restore = add('restore')
    })
    await navigate('param/select/0/NpcParam/100')
    await show('param', 'param/rows@0')
    const dock = shell.dock!
    expect(dock.views.map(({ slot, view }) => [slot, view])).toEqual([
      [0, 8],
      [3, 9],
    ])
    expect(dock.view).toBe(8)
    expect(calls).toEqual(expected)
    await dock.addView()
    expect(dock.view).toBe(10)
    expect(calls).toEqual([...expected, 'open'])
  },
)

test('the views of an editor can share a history', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  await shell.dock!.addView()
  const view = shell.dock!.view
  expect(view).toBeGreaterThan(0)
  expect(shell.dock!.context.history).toEqual({ editor: 'param', view })
  const own = views.get('param')!
  views.set('param', { ...own, sharedHistory: true })
  expect(shell.dock!.context).toMatchObject({ view, history: { editor: 'param', view: 0 } })
  await undo()
  expect(program.mock.calls.findLast((call) => call.name === 'edit/undo')?.args).toEqual({ editor: 'param', view: 0 })
})

test('an editor can undo in the history of another one', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  defineHistory('param', { editor: 'map', view: 0 })
  try {
    expect(shell.dock!.context).toMatchObject({ editor: 'param', history: { editor: 'map', view: 0 } })
    await undo()
    expect(program.mock.calls.findLast((call) => call.name === 'edit/undo')?.args).toEqual({ editor: 'map', view: 0 })
  } finally {
    histories.delete('param')
  }
})

test('a damaged layout gives the one it begins with', async () => {
  await start((program) => {
    program.addProject('One')
    program.layout = JSON.stringify({ version: 1, editors: { param: { grid: { grid: 1 }, slots: [0] } } })
  })
  await show('param', 'param/rows@0')
  expect(shell.dock!.open.size).toBe(4)
})

test('panels keep their widths when one is put in or taken out', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  const width = (id: string) => Math.round(panel(id)?.getBoundingClientRect().width ?? 0)
  const before = ['param/params@0', 'param/rows@0', 'param/fields@0'].map(width)
  expect(before[1]).toBeGreaterThan(before[0]! + 30)
  for (let round = 0; round < 3; round++) {
    shell.dock!.toggle('param/tools')
    shell.dock!.toggle('param/tools')
  }
  await vi.waitFor(() => expect(['param/params@0', 'param/rows@0', 'param/fields@0'].map(width)).toEqual(before))
})

test('panels begin under others', async () => {
  const load = () => import('../demo/Note.svelte')
  definePanels({
    'text/first': { title: 'First', dock: 'left', size: 0.2, load },
    'text/second': { title: 'Second', dock: 'left', below: 'text/first', size: 0.2, load },
    'text/third': { title: 'Third', dock: 'left', below: 'text/second', size: 0.5, load },
    'text/main': { title: 'Main', dock: 'center', load },
  })
  try {
    await start((program) => program.addProject('One', ['text']))
    await show('text', 'text/main@0')
    const box = (id: string) => panel(`text/${id}@0`)!.getBoundingClientRect()
    // Between two tops are the first one and the tabs of the second
    const share = (id: string, next: string) => (box(next).top - box(id).top) / box('main').height
    await vi.waitFor(() => expect(share('first', 'second')).toBeCloseTo(0.3, 1))
    expect(share('second', 'third')).toBeCloseTo(0.2, 1)
    for (const id of ['second', 'third']) {
      expect(box(id).left).toBe(box('first').left)
      expect(box(id).width).toBe(box('first').width)
    }
    // The middle has two of the shell's tests
    expect(box('first').width / (2 * box('main').width + box('first').width)).toBeCloseTo(0.2, 1)
    // One comes back to its place
    shell.dock!.close('text/second')
    shell.dock!.show('text/second')
    await vi.waitFor(() => expect(box('second').top).toBeGreaterThan(box('first').top))
    expect(box('second').left).toBe(box('first').left)
  } finally {
    stop()
    for (const id of ['first', 'second', 'third', 'main']) panels.delete(`text/${id}`)
  }
})

test('it asks about unsaved files before a project is closed and before it ends', async () => {
  await start((program) => {
    const one = program.addProject('One')
    // Projects may have the same name
    const two = program.addProject('One')
    program.setUnsaved(one.id, [{ editor: 'param', name: 'NpcParam', doc: 1 }])
    program.setUnsaved(two.id, [
      { editor: 'param', name: 'Bullet', doc: 2 },
      { editor: 'param', name: 'Magic', doc: 3 },
    ])
  })
  await expect.element(page.getByRole('button', { name: 'Param Editor' })).toBeVisible()
  const dialog = page.getByRole('dialog', { name: 'Unsaved Changes' })
  const [one, two] = shell.open

  let done = closeProject(two!)
  await contains(dialog, 'Bullet')
  await userEvent.keyboard('{Escape}')
  expect(await done).toBe(false)
  expect(program.open.length).toBe(2)

  // One file can't be saved: it asks again and says why
  program.broken.add('Magic')
  done = closeProject(two!)
  await button('Save All').click()
  await contains(dialog, 'Magic')
  await vi.waitFor(() => expect(dialog.element().textContent).not.toContain('Bullet'))
  await expect.element(dialog.getByRole('alert')).toBeVisible()
  await dialog.getByRole('button', { name: /Without Saving/ }).click()
  expect(await done).toBe(true)
  expect(program.open.map(({ id }) => id)).toEqual([one!.id])

  // The window's own button
  program.broken.clear()
  program.mock.emit({ kind: 'close-requested' })
  await contains(dialog, 'NpcParam')
  // Again while it asks: still one question
  program.mock.emit({ kind: 'close-requested' })
  expect(await exitProgram()).toBe(false)
  await button('Save All').click()
  await vi.waitFor(() => expect(program.exited).toBe(true))
  expect(program.unsaved[one!.id]).toEqual([])
})

test('the unsaved question explains both saving and cancelling', async () => {
  await start((program) => program.addProject('One'))
  program.unsaved[1] = [{ editor: 'param', name: 'NpcParam', doc: 1 }]
  const done = exitProgram()
  const dialog = page.getByRole('dialog', { name: 'Unsaved Changes' })
  await contains(dialog, 'NpcParam')
  for (const key of ['Save_All', 'Cancel']) {
    const action = dialog.getByRole('button', { name: texts[`UNSAVED_Action_${key}`], exact: true })
    await action.hover()
    await vi.waitFor(() => {
      const tip = document.getElementById(action.element().getAttribute('aria-describedby') ?? '')
      expect(tip?.matches(':popover-open')).toBe(true)
      expect(tip?.textContent).toBe(texts[`UNSAVED_Action_${key}_TT`])
    })
  }
  await button('Cancel').click()
  expect(await done).toBe(false)
  expect(program.unsaved[1]).toHaveLength(1)
})

test('nothing unsaved needs no question, and an edit between question and answer isn’t lost', async () => {
  await start((program) => program.addProject('One'))
  const late = [{ editor: 'param', name: 'Late', doc: 1 }]
  let rounds = 0
  program.mock.use({
    'files/unsaved': () => {
      const files = rounds++ ? program.unsaved[1]! : []
      program.unsaved[1] = late
      return { files, saving: false }
    },
  })
  rounds = 0
  program.unsaved[1] = late
  const done = closeProject(shell.open[0]!)
  await contains(page.getByRole('dialog', { name: 'Unsaved Changes' }), 'Late')
  await button('Cancel').click()
  expect(await done).toBe(false)
  expect(program.open.length).toBe(1)
})

test('a check that fails doesn’t keep the program open', async () => {
  await start((program) => program.addProject('One'))
  program.mock.use({
    'files/unsaved': () => {
      throw new ApiError({ code: 'Internal', message: 'No answer', details: null })
    },
  })
  const dialog = page.getByRole('dialog', { name: 'Exit' })
  program.mock.emit({ kind: 'close-requested' })
  await contains(dialog, 'No answer')
  // Still one question
  expect(await exitProgram()).toBe(false)
  await button('Cancel').click()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(program.exited).toBe(false)
  const exited = exitProgram()
  await dialog.getByRole('button', { name: texts.UNSAVED_Action_Discard_Exit }).click()
  expect(await exited).toBe(true)
  expect(program.exited).toBe(true)
})

test('an older list of projects doesn’t close what was opened meanwhile', async () => {
  await start()
  const answers: (() => void)[] = []
  const old = { projects: [], open: [], selected: null, loading: null }
  program.mock.use({
    'project/list': () =>
      new Promise((resolve) => {
        const now = answers.length ? { ...old, open: program.open, selected: program.selected } : old
        answers.push(() => resolve(now))
      }),
  })
  const first = shell.refreshProjects()
  await vi.waitFor(() => expect(answers).toHaveLength(1))
  const { id } = program.addProject('One')
  program.changed()
  await vi.waitFor(() => expect(answers).toHaveLength(2))
  answers[1]!()
  await vi.waitFor(() => expect(shell.available).toHaveLength(1))
  await show('param', 'param/rows@0')
  answers[0]!()
  await first
  expect(shell.open.map((project) => project.id)).toEqual([id])
  expect(panel('param/rows@0')).not.toBeNull()
})

test.each(['settings', 'another project', 'the current project'])(
  'a delayed cross-project link yields to %s',
  async (later) => {
    await start((program) => {
      program.addProject('One', ['param', 'text'])
      program.addProject('Two', ['param', 'text'])
      program.addProject('Three')
    })
    await show('param', 'param/rows@0')
    const [one, two, three] = shell.open
    let release!: () => void
    const gate = new Promise<void>((resolve) => (release = resolve))
    program.mock.use({
      'project/select': async ({ project }) => {
        program.selected = project
        if (project === one!.id) await gate
        return null
      },
    })
    await navigate('text/select/1', one!.id)
    await vi.waitFor(() => expect(program.selected).toBe(one!.id))
    const target = later === 'settings' ? one! : later === 'another project' ? two! : three!
    const selected = later === 'settings' ? shell.activate('settings') : shell.select(target.id)
    release()
    await selected
    await vi.waitFor(() => expect(shell.selected).toBe(target.id))
    expect(program.selected).toBe(target.id)
    expect(shell.editor).toBe(later === 'settings' ? 'settings' : 'param')
  },
)

test.each(['closed', 'reloading', 'replaced'])(
  'a late project selection cannot bring a %s project back to the front',
  async (change) => {
    await start((program) => {
      program.addProject('One')
      program.addProject('Two')
    })
    const [one, two] = shell.open
    let release!: () => void
    const gate = new Promise<void>((resolve) => (release = resolve))
    program.mock.use({
      'project/select': async ({ project }) => {
        program.selected = project
        // A reply can arrive after newer project events, even if the original event was missed.
        if (change === 'replaced') program.changed()
        await gate
        return null
      },
    })
    const pending = shell.select(one!.id)
    try {
      await vi.waitFor(() => expect(program.selected).toBe(one!.id))
      if (change === 'replaced') {
        await vi.waitFor(() => expect(shell.selected).toBe(one!.id))
        program.addProject('Three')
      } else {
        program.open = change === 'closed' ? [two!] : [{ ...one!, state: 'Loading' }, two!]
        program.selected = two!.id
      }
      program.changed()
      // The automatic project/list refresh waits on the in-flight edit, while events arrive directly.
      expect(shell.selected).toBe(program.selected)
    } finally {
      release()
    }
    await pending
    expect(shell.selected).toBe(program.selected)
    expect(shell.open.some(({ id, state }) => id === shell.selected && state === 'Loaded')).toBe(true)
  },
)

test('two projects are open at once, each with its own panels', async () => {
  await start((program) => {
    program.addProject('One', ['param', 'text'])
    program.addProject('Two')
  })
  const [one, two] = shell.open
  expect(shell.selected).toBe(two!.id)
  await show('param', 'param/rows@0')
  await vi.waitFor(() => expect(panel('param/rows@0')!.querySelector('[role=listbox]')).not.toBeNull())
  panel('param/rows@0')!.focus()
  press(document.activeElement!, 'KeyD', { ctrlKey: true })
  await vi.waitFor(() => expect(panel('param/rows@0')!.textContent).toContain(`of ${two!.id}`))
  const first = panel('param/rows@0')

  // The Text Editor is only in the first
  expect(rail()).toEqual(['param'])
  await shell.select(one!.id)
  await vi.waitFor(() => expect(rail()).toEqual(['param', 'text']))
  await vi.waitFor(() => expect(panel('param/rows@0')?.querySelector('[role=listbox]')).toBeTruthy())
  expect(panel('param/rows@0')).not.toBe(first)
  panel('param/rows@0')!.focus()
  press(document.activeElement!, 'KeyD', { ctrlKey: true })
  await vi.waitFor(() => expect(panel('param/rows@0')!.textContent).toContain(`of ${one!.id}`))

  await shell.select(two!.id)
  await vi.waitFor(() => expect(panel('param/rows@0')).toBe(first))
  expect(first!.isConnected).toBe(true)

  // A link into the other one shows it
  await navigate('text/select/1', one!.id)
  await vi.waitFor(() => expect([shell.selected, shell.editor]).toEqual([one!.id, 'text']))
  // One without the editor shows the projects, and going back finds the editor again
  await shell.select(two!.id)
  expect(shell.editor).toBe('project')
  await shell.select(one!.id)
  expect(shell.editor).toBe('text')

  await closeProject(two!)
  await vi.waitFor(() => expect(first!.isConnected).toBe(false))
})

test('an editor has other pages for some games', async () => {
  const load = () => import('../demo/Note.svelte')
  definePages('text', 'words', [9])
  definePanels({ 'words/all': { title: 'All Words', load } })
  defineTools({ 'words/count': { title: 'Count Words', load } })
  try {
    await start((program) => {
      program.addProject('One', ['text'], 8)
      program.addProject('Two', ['text'], 9)
    })
    const [one, two] = shell.open
    await show('text', 'words/all@0')
    expect(shell.dock!.context).toMatchObject({ editor: 'text', history: { editor: 'text', view: 0 } })
    expect([...shell.dock!.open]).toEqual(['words/all@0', 'words/tools'])
    expect(shell.toolsOf('text', two!.id).map(([id]) => id)).toEqual(['words/count'])
    shell.dock!.close('words/tools')
    expect(openTool('words/count')).toBe(true)
    await vi.waitFor(() => expect(shell.dock!.isOpen('words/tools')).toBe(true))
    // The other game keeps those of the editor, and its own layout
    await shell.select(one!.id)
    await show('text', 'text/entries@0')
    expect([...shell.dock!.open]).toEqual(['text/entries@0'])
    expect(shell.toolsOf('text', one!.id)).toEqual([])
    await vi.waitFor(() => expect(Object.keys(JSON.parse(program.layout!).editors)).toContain('words'))
  } finally {
    // The other project's hidden panels still depend on this registration.
    stop()
    pages.clear()
    tools.delete('words/count')
    for (const id of ['words/all', 'words/tools']) panels.delete(id)
  }
})

test('views have their own panels, and the tools follow the active one', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  await shell.dock!.addView()
  await vi.waitFor(() => expect(panel('param/rows@1')?.querySelector('[role=listbox]')).toBeTruthy())
  await vi.waitFor(() => expect(panel('param/tools')!.textContent).toContain('View 2'))
  panel('param/rows@0')!.focus()
  await vi.waitFor(() => expect(panel('param/tools')!.textContent).toContain('View 1'))
  // Only the active view's component gets the key
  press(document.activeElement!, 'KeyD', { ctrlKey: true })
  await vi.waitFor(() => expect(panel('param/rows@0')!.textContent).toContain('duplicate in 1'))
  expect(panel('param/rows@1')!.textContent).not.toContain('duplicate')
  // Rust may open and close them too
  program.mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view: 2, change: 'Closed' })
  await vi.waitFor(() => expect(panel('param/rows@1')).toBeNull())
  program.mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view: 9, change: 'Opened' })
  await vi.waitFor(() => expect(shell.dock!.view).toBe(9))

  expect(openTool('param/csv')).toBe(true)
  await vi.waitFor(() => expect(panel('param/tools')!.querySelector('input')).toBeTruthy())
  expect(openTool('param/none')).toBe(false)
})

test('a tool that only some projects have', async () => {
  const has = new Map<number, () => Promise<boolean>>()
  await start((program) => {
    defineTools({
      'param/designs': {
        title: 'Designs',
        load: () => import('../demo/Note.svelte'),
        available: (api) => has.get(api.id)!(),
      },
    })
    for (const name of ['One', 'Two', 'Three']) program.addProject(name)
  })
  let answer = (_: boolean) => {}
  has.set(3, () => new Promise((resolve) => (answer = resolve)))
  has.set(2, async () => true)
  has.set(1, async () => {
    throw new ApiError({ code: 'Refused', message: 'No answer', details: null })
  })
  const names = () => shell.toolsOf('param', shell.selected!).map(([id]) => id)
  const others = ['param/mass-edit', 'param/csv', 'param/find']
  const said = vi.fn()
  const remove = defineShortcuts([
    { id: 'Copy', run: said },
    { id: 'Copy', context: 'param', run: () => openTool('param/designs') },
  ])
  const copy = () => press(panel('param/rows@0')!, 'KeyC', { ctrlKey: true })

  // None is shown before it is known which there are
  await show('param', 'param/rows@0')
  expect(names()).toEqual([])
  answer(false)
  await vi.waitFor(() => expect(names()).toEqual(others))
  copy()
  expect(said).toHaveBeenCalledOnce()

  await shell.select(2)
  await vi.waitFor(() => expect(names()).toEqual([...others, 'param/designs']))
  await vi.waitFor(() => expect(panel('param/rows@0')?.childElementCount).toBeGreaterThan(0))
  copy()
  expect(said).toHaveBeenCalledOnce()
  await vi.waitFor(() => expect(panel('param/tools')!.textContent).toContain('Designs'))

  await shell.select(1)
  await vi.waitFor(() => expect(names()).toEqual(others))
  expect(log.warnings.at(-1)?.text).toBe('No answer')
  remove()
})

test('a tool stays as it is while another editor or project is shown', async () => {
  await start((program) => {
    defineTools({
      'param/draft': { title: 'Draft', load: () => import('./Draft.test.svelte') },
      'param/designs': {
        title: 'Designs',
        load: () => import('../demo/Note.svelte'),
        available: async () => (await new Promise((resolve) => setTimeout(resolve, 5)), false),
      },
    })
    for (const name of ['One', 'Two']) program.addProject(name)
  })
  await show('param', 'param/rows@0')
  openTool('param/draft')
  const draft = () => panel('param/tools')?.querySelector<HTMLInputElement>('[aria-label=Draft]')
  await vi.waitFor(() => expect(draft()).toBeTruthy())
  const before = draft()!
  before.value = 'half a text'
  const asked = () => new Promise((resolve) => setTimeout(resolve, 60))
  shell.activate('project')
  await asked()
  await show('param', 'param/rows@0')
  await asked()
  expect(draft()).toBe(before)
  await shell.select(1)
  await asked()
  await shell.select(2)
  await asked()
  expect(draft()).toBe(before)
})

test('a panel that fails leaves the others alone', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/fields@0')
  await page.elementLocator(panel('param/fields@0')!).getByRole('button', { name: 'Break this panel' }).click()
  await expect.element(page.getByText('The Param Editor stopped because of an error')).toBeVisible()
  await vi.waitFor(() => expect(panel('param/fields@0')!.textContent).toContain('Crash Logs'))
  expect(log.warnings.at(-1)?.text).toContain('behaviorVariationId')
  expect(panel('param/rows@0')!.querySelector('[role=listbox]')).not.toBeNull()
  await button('Retry').click()
  await vi.waitFor(() => expect(panel('param/fields@0')!.querySelector('input')).not.toBeNull())
})

test('the rail follows the order, the state and the unsaved files', async () => {
  const ids = (all: { id: string }[]) => all.map(({ id }) => id).join()
  const known = editors.slice(0, 3)
  expect(ids(inOrder(known, []))).toBe(ids(known))
  const order = moved([], known[2]!.id, known[0]!.id)
  expect(ids(inOrder(known, order))).toBe([known[2]!.id, known[0]!.id, known[1]!.id].join())

  await start((program) => {
    const { id } = program.addProject('One', ['param', 'text'])
    program.editors[id]!.text = { kind: 'Loading' }
  })
  expect(rail()).toEqual(['param', 'text'])
  await button('Text Editor').click()
  await expect.element(page.getByText('Entries')).not.toBeInTheDocument()
  program.editors[1]!.text = { kind: 'Loaded' }
  program.changed()
  await vi.waitFor(() => expect(panel('text/entries@0')).not.toBeNull())
  program.setUnsaved(1, [{ editor: 'param', name: 'NpcParam', doc: 1 }])
  await vi.waitFor(() => expect(document.querySelector('[data-rail=param] .mark')).not.toBeNull())

  // With Ctrl it moves, and that isn't a press
  const [first, second] = [...document.querySelectorAll<HTMLElement>('[data-rail]')].map((one) =>
    one.getBoundingClientRect(),
  )
  const target = document.querySelector('[data-rail=text]')!
  const at = (type: string, y: number, held: PointerEventInit = { ctrlKey: true }) =>
    target.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        pointerId: 1,
        isPrimary: true,
        button: 0,
        buttons: 1,
        ...held,
        clientX: 20,
        clientY: y,
      }),
    )
  at('pointerdown', second!.top + 5)
  at('pointermove', first!.top + 20)
  await tick()
  at('pointermove', first!.top + 5)
  at('pointerup', first!.top + 5)
  await vi.waitFor(() => expect(rail()).toEqual(['text', 'param']))
  const saved = program.settings.Interface_Editor_Rail_Order as string[]
  expect(saved.indexOf('text')).toBeLessThan(saved.indexOf('param'))

  // And with Command, as a Mac makes a right click with Ctrl
  const command = { metaKey: true }
  at('pointerdown', first!.top + 5, command)
  at('pointermove', second!.top - 10, command)
  await tick()
  at('pointermove', second!.top + 5, command)
  at('pointerup', second!.top + 5, command)
  await vi.waitFor(() => expect(rail()).toEqual(['param', 'text']))
})

test('file dictionary warnings can be hidden and restored without losing archive errors', async () => {
  const source = 'sb_project::vfs::file_dictionary'
  await start((program) => {
    program.log({ level: 'Error', source, text: 'Cannot open Data2' })
    program.log({ level: 'Warning', source: 'other', text: 'Duplicate' })
    program.log({ level: 'Warning', source, text: 'Duplicate' })
    program.log({ level: 'Warning', source, text: 'An unlisted file' })
  })
  await vi.waitFor(() => expect(log.warnings).toHaveLength(4))
  await expect.element(page.getByText('Duplicate', { exact: true })).toBeVisible()
  await expect.element(page.getByText('An unlisted file')).not.toBeInTheDocument()
  await page.getByRole('button', { name: /Error Log/ }).click()
  const rows = page.getByRole('log')
  await contains(rows, 'Cannot open Data2')
  await contains(rows, 'Duplicate')
  expect(rows.element().textContent).not.toContain('An unlisted file')
  setSetting({ Logger_Hide_File_Dictionary_Warnings: false })
  await contains(rows, 'An unlisted file')
  expect(rows.element().textContent?.match(/Duplicate/g)).toHaveLength(2)
  setSetting({ Logger_Hide_File_Dictionary_Warnings: true })
  await vi.waitFor(() => expect(rows.element().textContent).not.toContain('An unlisted file'))
  expect(log.warnings).toHaveLength(4)
})

test('the log', async () => {
  await start((program) => {
    program.log({ text: 'Started' })
    program.log({ level: 'Error', priority: 'High', text: 'The project couldn’t be opened' })
  })
  // Also one from before the page was there
  const box = page.getByRole('dialog')
  await contains(box, 'couldn’t be opened')
  await userEvent.keyboard('{Escape}')
  await expect.element(box).not.toBeInTheDocument()

  program.log({ text: 'Same' })
  program.log({ text: 'Same' })
  program.log({ level: 'Debug', text: 'Hidden' })
  program.log({ level: 'Warning', text: 'Careful' })
  await vi.waitFor(() => expect(log.warnings.map((entry) => entry.text)).toContain('Careful'))
  expect(log.actions.map((entry) => [entry.text, entry.count])).toEqual([
    ['Started', 1],
    ['Same', 2],
  ])
  await expect.element(page.getByText('Same (x2)')).toBeVisible()
  await page.getByRole('button', { name: /Error Log/ }).click()
  await contains(page.getByRole('log'), 'Careful')
  clearLog('warnings')
  await vi.waitFor(() => expect(page.getByRole('log').element().textContent).not.toContain('Careful'))

  // A page that is loaded again doesn't show the box again
  stop()
  await start(undefined, true)
  await vi.waitFor(() => expect(log.warnings.length).toBe(2))
  expect(document.querySelector('dialog[open]')).toBeNull()
})

test('an editor is asked before its files are saved, also at the end', async () => {
  await start((program) => {
    const { id } = program.addProject('One')
    program.setUnsaved(id, [{ editor: 'param', name: 'NpcParam', doc: 1 }])
  })
  const check = vi.fn(async () => false)
  const others = vi.fn(async () => false)
  defineSaveCheck('param', check)
  defineSaveCheck('text', others)
  await saveAll()
  expect(check).toHaveBeenCalledTimes(1)
  expect(check).toHaveBeenLastCalledWith(expect.anything(), null, false)
  expect(program.unsaved[1]!.length).toBe(1)

  // The project stays open when the user goes back
  const done = closeProject(shell.open[0]!)
  await contains(page.getByRole('dialog', { name: 'Unsaved Changes' }), 'NpcParam')
  await button('Save All').click()
  expect(await done).toBe(false)
  expect(check).toHaveBeenLastCalledWith(expect.anything(), null, true)
  expect(program.open.length).toBe(1)
  expect(program.unsaved[1]!.length).toBe(1)

  check.mockResolvedValue(true)
  await saveAll()
  expect(program.unsaved[1]).toEqual([])
  // Nothing of it is unsaved
  expect(others).not.toHaveBeenCalled()
})

test('files that can’t be saved are shown', async () => {
  await start((program) => {
    program.addProject('One')
    program.setUnsaved(1, [{ editor: 'param', name: 'NpcParam', doc: 1 }])
    program.broken.add('NpcParam')
  })
  await show('param', 'param/rows@0')
  await page.getByRole('menuitem', { name: 'File' }).click()
  await page.getByRole('menuitem', { name: 'Save All Modified' }).click()
  await contains(page.getByRole('dialog'), 'Another program has the file open.')
})

test('a held file is in the box about a save only if nothing asks about it', async () => {
  await start((program) => {
    program.addProject('One')
    const names = ['NpcParam', 'Bullet']
    program.setUnsaved(
      1,
      names.map((name, at) => ({ editor: 'param', name, doc: at + 1 })),
    )
    program.held.add('NpcParam')
  })
  await show('param', 'param/rows@0')
  const box = () => document.querySelector('dialog[open]')?.textContent ?? ''
  const save = async () => {
    unsaved.failed = []
    await saveAll()
  }

  await save()
  await vi.waitFor(() => expect(box()).toContain('NpcParam was not saved'))
  // It is still unsaved, so closing the project asks
  expect(shell.unsaved.get(1)?.map(({ name }) => name)).toEqual(['NpcParam'])

  // What asks in another project doesn't count, nor what can't
  const asked = vi.fn(async () => true)
  stops.push(asksAboutHeld(2, asked))
  await save()
  await vi.waitFor(() => expect(box()).toContain('NpcParam was not saved'))
  expect(asked).not.toHaveBeenCalled()
  for (const cannot of [async () => false, () => Promise.reject(new Error('gone'))]) {
    const end = asksAboutHeld(1, cannot)
    await save()
    await vi.waitFor(() => expect(box()).toContain('NpcParam was not saved'))
    end()
  }

  const end = asksAboutHeld(1, asked)
  await save()
  await vi.waitFor(() => expect(asked).toHaveBeenCalledTimes(1))
  await vi.waitFor(() => expect(box()).toBe(''))
  // Others that failed are still shown
  program.setUnsaved(1, [...program.unsaved[1]!, { editor: 'param', name: 'Bullet', doc: 2 }])
  program.broken.add('Bullet')
  await save()
  await vi.waitFor(() => expect(box()).toContain('Another program has the file open.'))
  expect(box()).not.toContain('NpcParam')
  end()
})

test('a view menu with nothing but the layout has no line above it', async () => {
  const load = () => import('../demo/Note.svelte')
  await start(() =>
    // As the Project Editor, whose panels can't be closed
    definePanels({
      'project/projects': { title: 'Projects', closable: false, load },
      'project/more': { title: 'More', closable: false, load },
    }),
  )
  await page.getByRole('menuitem', { name: 'View' }).click()
  const menu = page.getByRole('menu', { name: 'View' })
  await expect.element(menu.getByRole('menuitem')).toHaveTextContent(texts.SHELL_Reset_Layout!)
  await expect.element(menu.getByRole('separator')).not.toBeInTheDocument()
  await userEvent.keyboard('{Escape}')
})

test('tasks and the menus of an editor', async () => {
  await start((program) => program.addProject('One'))
  await show('param', 'param/rows@0')
  const cancelled = vi.fn(() => null)
  program.mock.use({ 'task/cancel': cancelled })
  program.task({ id: 4, title: 'Loading the map', progress: 0.5 })
  program.task({ id: 5, title: '', progress: 0.5 })
  await page.getByRole('button', { name: 'Running tasks' }).click()
  await page.getByRole('dialog', { name: 'Running tasks' }).getByRole('button', { name: 'Cancel' }).click()
  await vi.waitFor(() => expect(cancelled).toHaveBeenCalledWith({ task: 4 }, expect.anything()))
  program.task({ id: 4, title: 'Loading the map', state: 'Cancelled' })
  await expect.element(page.getByRole('button', { name: 'Running tasks' })).not.toBeInTheDocument()

  setTexts({ ...texts, Extra: 'Extra' })
  const run = vi.fn()
  const remove = defineMenus({
    editor: 'param',
    more: [{ label: 'Extra', items: ({ view }) => [{ label: `Item ${view}`, onselect: run }] }],
  })
  await page.getByRole('menuitem', { name: 'Extra' }).click()
  await page.getByRole('menuitem', { name: 'Item 1' }).click()
  expect(run).toHaveBeenCalledOnce()

  // Another package adds to the same menu, one has nothing to add now
  const others = [[], [{ label: 'More', onselect: run }]].map((items) =>
    defineMenus({ editor: 'param', more: [{ label: 'Extra', items: () => items }] }),
  )
  await expect.poll(() => page.getByRole('menuitem', { name: 'Extra' }).elements().length).toBe(1)
  await page.getByRole('menuitem', { name: 'Extra' }).click()
  await expect.element(page.getByRole('menuitem', { name: 'More' })).toBeInTheDocument()
  const parts = page.getByRole('menu').element().querySelectorAll('[role="menuitem"], [role="separator"]')
  expect([...parts].map((part) => part.textContent?.trim())).toEqual(['Item 1', '', 'More'])
  await userEvent.keyboard('{Escape}')
  others.forEach((take) => take())
  shell.activate('project')
  await expect.element(page.getByRole('menuitem', { name: 'Extra' })).not.toBeInTheDocument()
  remove()
})

test('a notice is after the menus of its editor, for the shown project', async () => {
  const load = vi.fn(async () => ({ default: Notice as never }))
  const remove = defineMenus({ editor: 'param', notice: load })
  await start((program) => {
    program.addProject('One')
    program.addProject('Two')
  })
  const notice = (project: number) => page.getByRole('status').filter({ hasText: `Notice for ${project}` })
  expect(load).not.toHaveBeenCalled()
  await show('param', 'param/rows@0')
  await expect.element(notice(2)).toBeVisible()
  // However long it is, the logs can be opened, also beside a task
  program.task({ id: 4, title: 'Loading the map', progress: 0.5 })
  const text = notice(2).element().firstElementChild ?? notice(2).element()
  text.append(' and more'.repeat(100))
  for (const width of [1200, 800]) {
    await page.viewport(width, 700)
    document.querySelector<HTMLElement>('header.bar')!.style.width = `${width}px`
    await vi.waitFor(() => {
      const { left, width, y, height } = document.querySelector('.logs')!.getBoundingClientRect()
      expect(width).toBeGreaterThan(100)
      expect(document.elementFromPoint(left + 5, y + height / 2)?.closest('.logs')).toBeTruthy()
      const task = page.getByRole('button', { name: 'Running tasks' }).element().getBoundingClientRect()
      expect(task.right).toBeLessThanOrEqual(innerWidth)
    })
  }
  await shell.select(1)
  await expect.element(notice(1)).toBeVisible()
  await expect.element(notice(2)).not.toBeInTheDocument()
  shell.activate('project')
  await expect.element(notice(1)).not.toBeInTheDocument()
  remove()
})

test('an overlay lies over every editor and leaves it the keyboard', async () => {
  let arrive = () => {}
  const arrived = new Promise<void>((resolve) => (arrive = resolve))
  await start((program) => {
    program.addProject('One', ['param', 'text'])
    defineOverlays({
      'project/findings': {
        load: async () => {
          await arrived
          return import('../demo/Floating.svelte')
        },
      },
      'project/broken': { load: () => Promise.reject(new Error('An overlay that is missing')) },
    })
  })
  await show('param', 'param/rows@0')
  const rows = panel('param/rows@0')!
  const copy = vi.fn()
  stops.push(defineShortcuts([{ id: 'Copy', context: 'param/rows', run: copy }]))
  rows.focus()

  arrive()
  const overlay = page.getByRole('region', { name: 'Findings' })
  await contains(overlay, 'Project 1')
  expect(document.activeElement).toBe(rows)

  // It gets the mouse, and what is beside it isn't covered
  await button('Look').click()
  press(document.activeElement!, 'KeyC', { ctrlKey: true })
  expect(copy).toHaveBeenCalledTimes(1)
  await page.getByRole('textbox', { name: 'Search', exact: true }).last().click()
  press(document.activeElement!, 'KeyC', { ctrlKey: true })
  expect(copy).toHaveBeenCalledTimes(1)
  const box = rows.getBoundingClientRect()
  const under = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)
  expect(rows.contains(under)).toBe(true)

  await show('text', 'text/entries@0')
  await contains(overlay, 'Project 1')
  program.addProject('Two')
  program.changed()
  await contains(overlay, 'Project 2')
  program.open = []
  program.selected = null
  program.changed()
  await expect.element(overlay).not.toBeInTheDocument()
  expect(log.warnings.some(({ text }) => text.includes('An overlay that is missing'))).toBe(true)
})

test('an overlay that fails starts anew once in each project, and the shell goes on', async () => {
  await start((program) => {
    program.addProject('One')
    program.addProject('Two')
    program.addProject('Three')
    defineOverlays({
      'project/findings': { load: () => import('../demo/Floating.svelte') },
      'project/others': { load: () => import('../demo/Note.svelte') },
      'project/broken': {
        load: () => {
          throw new Error('An overlay that is not even loaded')
        },
      },
    })
  })
  const overlay = page.getByRole('region', { name: 'Findings' })
  const errors = () => log.warnings.map((line) => line.text)
  const goTo = async (project: number) => {
    await shell.select(project)
    await contains(overlay, `Project ${project}`)
    await show('param', 'param/rows@0')
    expect(shell.dock?.api?.id).toBe(project)
  }
  await goTo(3)
  await button('Break it').click()
  await vi.waitFor(() => expect(errors()).toContain('An overlay that fails'))
  await contains(overlay, 'Project 3')
  await button('Break it').click()
  await expect.element(overlay).not.toBeInTheDocument()
  expect(panel('param/rows@0')!.querySelector('[role=listbox]')).not.toBeNull()

  await goTo(2)
  await button('Break it later').click()
  await goTo(1)
  await goTo(3)
  for (const text of ['An overlay that fails when it goes', 'An overlay that is not even loaded']) {
    await vi.waitFor(() => expect(errors()).toContain(text))
  }
})
