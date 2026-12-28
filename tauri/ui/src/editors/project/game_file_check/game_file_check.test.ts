import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { startKit } from '$lib/kit'
import { fakeLists, type FakeLists, type FakeRow } from '$lib/kit/testing'
import { saveAll, Shell, shell, startShell } from '$lib/shell'
import { texts } from '$lib/shell/demo/assets'
import { defineDemo } from '$lib/shell/demo/panels'
import { log } from '$lib/shell/log.svelte'
import { unsaved } from '$lib/shell/state.svelte'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { GameReadSaves } from '../../../bindings/sb-gameread/guard'
import own from '../../../../../../src/Smithbox.Data/Assets/Localization/English/Project-GUI-Game-File-Check.json'
import editor from '../../../../../assets/Localization/English/game-file-checks.json'
import './panels'
import { gameFileCheck, known } from './state.svelte'

const SOURCE = 'game-read/findings'
const words = {
  ...texts,
  ...Object.fromEntries([...own.Entries, ...editor.Entries].map(({ Key, Text }) => [Key, Text])),
}

let program: FakeProgram
let lists: FakeLists
let saves: Omit<GameReadSaves, 'version' | 'docs'>
let rows: FakeRow[]
/** Of what the page was told last. Above the versions that the fake lists count. */
let version = 1000
/** What Save Anyway does with these files. */
let write: (files: string[]) => void | Promise<void>
let stops: (() => void)[] = []

const finding = (id: number, severity: 'Fatal' | 'Wrong' | 'Notice', file: string, problem: string): FakeRow => ({
  id,
  cells: [file, problem, severity, `map/m10.msb.dcx > ${file}`, `${problem}\n\nRule: MSB-${id}`],
})

async function start() {
  saves = { isChecked: true, count: 0, held: [], attention: null }
  rows = []
  write = (files) => {
    saves = { ...saves, held: without(files) }
  }
  defineDemo()
  program = fakeProgram({ 'settings/localization': () => ({ language: 'English', texts: words }) })
  lists = fakeLists({ [SOURCE]: rows, npcs: [{ id: 1, cells: ['npc'] }] }, program.mock.emit)
  const { 'list/open': open, 'list/refresh': refresh, ...others } = lists.handlers
  const choose = (args: unknown) => {
    const { showNotes } = args as { showNotes: boolean }
    lists.rows[SOURCE] = rows.filter((row) => showNotes || row.cells[2] !== 'Notice')
  }
  program.mock.use({
    ...others,
    'list/open': (args, context) => {
      if (args.source === SOURCE) choose(args.args)
      return open!(args, context)
    },
    'list/refresh': (args, context) => {
      if (args.args) choose(args.args)
      return refresh!(args, context)
    },
    'game-read/saves': answer,
    'game-read/noticed': (attention) => {
      if (saves.attention !== null && attention >= saves.attention) saves = { ...saves, attention: null }
      return null
    },
    'game-read/drop-held': (files) => {
      const held = without(Array.isArray(files) ? files : files.files)
      saves = { ...saves, count: saves.count - (saves.held.length - held.length), held }
      tell()
      return answer()
    },
    'game-read/save-held': async (files) => {
      await write(Array.isArray(files) ? files : files.files)
      tell()
      return answer()
    },
  })
  program.addProject('One', ['param', 'text'])
  await show()
}

/** Loads the page. */
async function show() {
  const before = calls('game-read/saves').length
  const kit = await startKit()
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(Shell)
  Object.assign((container as HTMLElement).style, { width: '1200px', height: '700px' })
  stops.push(() => void unmount())
  shell.activate('param')
  // The dock exists before its panel has loaded. A previous mount's reads do not count.
  await vi.waitFor(() => expect(panel()?.childElementCount).toBeGreaterThan(0), { timeout: 10_000 })
  await vi.waitFor(() => expect(calls('game-read/saves').length).toBeGreaterThan(before), { timeout: 10_000 })
  await vi.waitFor(() => expect(known.has(1)).toBe(true), { timeout: 10_000 })
}

const answer = (): GameReadSaves => ({ version, docs: [lists.doc], ...saves })
const without = (files: string[]) => saves.held.filter((file) => !files.includes(file))

function tell() {
  const cause = { kind: 'Replace' } as const
  program.mock.emit({ kind: 'doc-changed', project: 1, cause, version: ++version, docs: [lists.doc], ids: 'All' })
}

/** A save finds something, as the guard in Rust tells it. */
function found(what: Partial<typeof saves>, findings: FakeRow[] = rows) {
  rows = findings
  saves = { ...saves, ...what }
  tell()
}

/** The check lists the files as written, and then they are. Gives what ends that. */
function writeSlowly() {
  let end = (_?: Partial<typeof saves>) => {}
  write = (files) => {
    found({ held: without(files) })
    return new Promise<void>((resolve) => {
      end = (what = {}) => {
        saves = { ...saves, ...what }
        resolve()
      }
    })
  }
  return (what?: Partial<typeof saves>) => end(what)
}

const calls = (name: string) => program.mock.calls.filter((call) => call.name === name)
const panel = () => document.querySelector<HTMLElement>('[data-editor-shown] [data-panel="param/rows@0"]')
const dialog = () => page.getByRole('dialog', { name: 'Game File Check' })
const button = (name: string) => dialog().getByRole('button', { name, exact: true })
const box = () => dialog().element().getBoundingClientRect()
const findings = () => [...dialog().element().querySelectorAll('[role=option]')].map((row) => row.textContent.trim())

beforeEach(async () => {
  await page.viewport(1200, 700)
  gameFileCheck.open = gameFileCheck.showNotes = false
  gameFileCheck.place = undefined
  known.clear()
  await start()
})
afterEach(() => {
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
  shell.docks.clear()
})

test('it opens for what is new and leaves the keyboard to the editor', async () => {
  panel()!.focus()
  found({ count: 1 }, [finding(1, 'Notice', 'a.msb', 'Odd')])
  await vi.waitFor(() => expect(calls('game-read/saves').length).toBeGreaterThan(1))
  await expect.element(dialog()).not.toBeInTheDocument()

  found({ count: 1, attention: 1 }, [finding(2, 'Wrong', 'a.msb', 'A part without a model')])
  await expect.element(dialog()).toBeVisible()
  await expect.element(dialog().getByText('1 files were saved with the problems below.')).toBeVisible()
  await expect.element(dialog().getByRole('option')).toHaveTextContent('Looks Wrong a.msb A part without a model')
  expect(document.activeElement).toBe(panel())
  expect(document.querySelector('dialog:modal')).toBeNull()
  await vi.waitFor(() => expect(calls('game-read/noticed').map(({ args }) => args)).toEqual([1]))

  // Closed by the user, it waits for the next new problem
  await button('Close').first().click()
  await expect.element(dialog()).not.toBeInTheDocument()
  const before = calls('game-read/saves').length
  found({})
  await vi.waitFor(() => expect(calls('game-read/saves').length).toBeGreaterThan(before))
  await expect.element(dialog()).not.toBeInTheDocument()
  found({ attention: 2 })
  await expect.element(dialog()).toBeVisible()
})

test('closing it gives the focus back to the editor if it had it', async () => {
  panel()!.focus()
  found({ count: 1, attention: 1 }, [finding(1, 'Wrong', 'a.msb', 'Odd')])
  await dialog().getByText('Summary').click()
  expect(dialog().element().contains(document.activeElement)).toBe(true)
  await button('Close').first().click()
  await expect.element(dialog()).not.toBeInTheDocument()
  expect(document.activeElement).toBe(panel())
})

test('held files are dropped or saved anyway', async () => {
  const held = [finding(1, 'Fatal', 'a.msb', 'It is cut off')]
  found({ count: 2, held: ['map/m10.msb.dcx', 'map/m11.msb.dcx'], attention: 1 }, held)
  await expect
    .element(dialog().getByRole('alert'))
    .toHaveTextContent('Not saved, as the game would refuse or crash on: map/m10.msb.dcx, map/m11.msb.dcx')
  // Beside held files there is no Close but that of the title
  expect(button('Close').elements()).toHaveLength(1)

  await button("Don't Save").click()
  await expect.element(dialog()).not.toBeInTheDocument()
  expect(calls('game-read/drop-held').map(({ args }) => args)).toEqual([['map/m10.msb.dcx', 'map/m11.msb.dcx']])
  expect(calls('game-read/save-held')).toHaveLength(0)

  // One that can't be written keeps the window open
  found({ count: 1, held: ['map/m10.msb.dcx'], attention: 2 }, held)
  write = () => {}
  await button('Save Anyway').click()
  await vi.waitFor(() => expect(calls('game-read/save-held').map(({ args }) => args)).toEqual([['map/m10.msb.dcx']]))
  await expect.element(button('Save Anyway')).not.toHaveAttribute('aria-disabled')

  write = () => {
    throw new ApiError({ code: 'Io', message: 'The disk is full', details: null })
  }
  await button('Save Anyway').click()
  await vi.waitFor(() => expect(log.warnings.some(({ text }) => text.includes('The disk is full'))).toBe(true))
  await expect.element(button('Save Anyway')).toBeVisible()

  write = () => {
    saves = { ...saves, held: [] }
  }
  await button('Save Anyway').click()
  await expect.element(dialog()).not.toBeInTheDocument()
})

const summary = () => document.querySelector('.held')?.textContent
const isWaiting = () => expect.element(button('Save Anyway')).toHaveAttribute('aria-disabled', 'true')

test('a file counts as held until it is really written, and the editor gets the focus back', async () => {
  panel()!.focus()
  found({ count: 1, held: ['a.msb'], attention: 1 }, [finding(1, 'Fatal', 'a.msb', 'Bad')])
  const end = writeSlowly()
  const before = calls('game-read/saves').length
  await button('Save Anyway').click()
  await isWaiting()
  // The answer that lists the file as written
  await vi.waitFor(() => expect(calls('game-read/saves').length).toBeGreaterThan(before))
  await expect.element(button("Don't Save")).toHaveAttribute('aria-disabled', 'true')
  expect(summary()).toContain('a.msb')
  expect(document.activeElement).toBe(button('Save Anyway').element())
  end()
  await expect.element(dialog()).not.toBeInTheDocument()
  expect(document.activeElement).toBe(panel())
})

test('a tool retry stays visible and related files are shown before approval', async () => {
  found({
    count: 2,
    held: ['map.bhd', 'model'],
    review: 17,
    companions: ['map.bdt'],
    retry: ['model'],
    attention: 1,
  })
  await expect.element(button('Approve Retry and Save Others')).toBeVisible()
  expect(dialog().element().textContent).toContain('map.bdt')
  expect(dialog().element().textContent).toContain('complete tool action')
  write = () => {
    saves = { ...saves, count: 1, held: [], retry: [], approved: ['model'] }
  }
  await button('Approve Retry and Save Others').click()
  const notice = dialog().getByRole('status')
  await expect.element(notice).toBeVisible()
  expect(notice.element().textContent).toContain('Run the original tool action again')
  expect(calls('game-read/save-held').at(-1)?.args).toEqual({ files: ['map.bhd', 'model'], review: 17 })
  expect(notice.element().textContent).toContain('model')
  await expect.element(button('Save Anyway')).not.toBeInTheDocument()
})

test('an outdated decision refreshes the held revision before a rejection', async () => {
  found({ count: 1, held: ['map'], retry: ['map'], review: 1, attention: 1 })
  write = () => {
    saves = { ...saves, review: 2, retry: [] }
    throw new ApiError({ code: 'Conflict', message: 'Review the new map', details: null })
  }
  await button('Approve Retry').click()
  await expect.element(button('Save Anyway')).toBeVisible()
  expect(calls('game-read/save-held').at(-1)?.args).toEqual({ files: ['map'], review: 1 })
  await button("Don't Save").click()
  await expect.element(dialog()).not.toBeInTheDocument()
  expect(calls('game-read/drop-held').at(-1)?.args).toEqual({ files: ['map'], review: 2 })
})

test('the window comes back when a file could not be written after all', async () => {
  found({ count: 1, held: ['a.msb'], attention: 1 }, [finding(1, 'Fatal', 'a.msb', 'Bad')])
  const end = writeSlowly()
  await button('Save Anyway').click()
  await isWaiting()
  await button('Close').click()
  await expect.element(dialog()).not.toBeInTheDocument()
  end({ held: ['a.msb'], attention: 2 })
  await expect.element(dialog()).toBeVisible()
  expect(summary()).toContain('a.msb')
})

test('it stays open for what comes while the files are written', async () => {
  const bad = finding(1, 'Fatal', 'a.msb', 'Bad')
  found({ count: 1, held: ['a.msb'], attention: 1 }, [bad])
  const end = writeSlowly()
  await button('Save Anyway').click()
  await isWaiting()
  found({ count: 2, attention: 2 }, [bad, finding(2, 'Wrong', 'b.msb', 'Odd')])
  await vi.waitFor(() => expect(calls('game-read/noticed').map(({ args }) => args)).toEqual([1, 2]))
  end()
  await expect.element(dialog().getByText('2 files were saved with the problems below.')).toBeVisible()
  // The button that had the focus is gone
  await vi.waitFor(() => expect(document.activeElement).toBe(dialog().element()))

  // A file that is held again with a problem that was seen before calls for no attention
  found({ held: ['a.msb'], attention: 3 })
  const endAgain = writeSlowly()
  await button('Save Anyway').click()
  await isWaiting()
  endAgain({ held: ['b.msb'] })
  await vi.waitFor(() => expect(summary()).toContain('b.msb'))
  await expect.element(button('Save Anyway')).not.toHaveAttribute('aria-disabled')
})

test('another project that is shown while the files are written keeps its window', async () => {
  found({ count: 1, held: ['a.msb'], attention: 1 }, [finding(1, 'Fatal', 'a.msb', 'Bad')])
  const end = writeSlowly()
  await button('Save Anyway').click()
  await isWaiting()
  saves = { isChecked: true, count: 1, held: ['of the second'], attention: 7 }
  program.addProject('Two')
  program.changed()
  await vi.waitFor(() => expect(summary()).toContain('of the second'))
  await expect.element(button('Save Anyway')).not.toHaveAttribute('aria-disabled')
  end()
  await vi.waitFor(() => expect(program.mock.calls.filter(({ name }) => name === 'game-read/noticed')).toHaveLength(2))
  await new Promise((resolve) => setTimeout(resolve, 100))
  expect(summary()).toContain('of the second')
  expect(log.warnings).toEqual([])
})

test('files that are held when the page is loaded again are asked about', async () => {
  const reload = async () => {
    stops
      .splice(0)
      .reverse()
      .forEach((stop) => stop())
    shell.docks.clear()
    known.clear()
    gameFileCheck.open = false
    await show()
  }
  saves = { ...saves, count: 1, held: ['a.msb'] }
  await reload()
  await expect.element(dialog()).toBeVisible()

  // Not each time the project is shown
  await button('Close').click()
  const asked = (project: number) =>
    vi.waitFor(() => expect(calls('game-read/saves').at(-1)!.project).toBe(project), { timeout: 10_000 })
  known.add(program.addProject('Two').id)
  program.changed()
  await asked(2)
  // The effect records the project when it has processed this answer, even on a return visit.
  const processed = vi.spyOn(known, 'add')
  stops.push(() => processed.mockRestore())
  program.selected = 1
  program.changed()
  await asked(1)
  await vi.waitFor(() => expect(processed).toHaveBeenCalledWith(1), { timeout: 10_000 })
  await expect.element(dialog()).not.toBeInTheDocument()

  saves = { ...saves, held: [] }
  await reload()
  await expect.element(dialog()).not.toBeInTheDocument()
})

test('the window asks about held files in place of the box about a save', async () => {
  const save = async () => {
    unsaved.failed = []
    program.setUnsaved(1, [{ editor: 'param', name: 'a.msb', doc: 1 }])
    program.held.add('a.msb')
    await saveAll()
  }
  const box = () => document.querySelector('dialog:modal')
  // No event has come yet, so the window learns of it here
  saves = { ...saves, count: 1, held: ['map/m10.msb.dcx'] }
  await save()
  expect(unsaved.failed).toEqual([])
  await expect.element(dialog()).toBeVisible()
  expect(box()).toBeNull()

  // The user has decided before the save was over
  await button("Don't Save").click()
  await expect.element(dialog()).not.toBeInTheDocument()
  await save()
  expect(unsaved.failed).toEqual([])
  await expect.element(dialog()).not.toBeInTheDocument()

  // Without the window the box says it
  program.mock.use({
    'game-read/saves': () => {
      throw new ApiError({ code: 'Internal', message: 'It crashed', details: null })
    },
  })
  await save()
  await vi.waitFor(() => expect(box()?.textContent).toContain('a.msb was not saved'))
  unsaved.failed = []
})

test('notes are listed when the user wants them, also in the next window', async () => {
  found({ count: 1, attention: 1 }, [finding(1, 'Wrong', 'a.msb', 'Bad'), finding(2, 'Notice', 'b.msb', 'Odd')])
  await vi.waitFor(() => expect(findings()).toHaveLength(1))
  await dialog().getByRole('checkbox', { name: 'Show Notes' }).click()
  await vi.waitFor(() => expect(findings()).toHaveLength(2))
  expect(findings()[1]).toMatch(/Note.*b\.msb.*Odd/)

  await button('Close').first().click()
  found({ attention: 2 })
  await vi.waitFor(() => expect(findings()).toHaveLength(2))
})

test('only the rows on screen exist, and a tooltip has the whole text', async () => {
  const many = Array.from({ length: 5000 }, (_, at) => finding(at + 1, 'Wrong', `f${at}.flver`, `Problem ${at}`))
  found({ count: 1, attention: 1 }, many)
  await vi.waitFor(() => expect(findings().length).toBeGreaterThan(3))
  expect(findings().length).toBeLessThan(60)

  await dialog().getByText('Problem 0', { exact: true }).hover()
  await expect.element(page.getByRole('tooltip')).toHaveTextContent('Problem 0 Rule: MSB-1')
  await dialog().getByText('f1.flver', { exact: true }).hover()
  await expect.element(page.getByRole('tooltip')).toHaveTextContent('map/m10.msb.dcx > f1.flver')
  await dialog().getByText('Looks Wrong', { exact: true }).nth(1).hover()
  await expect
    .element(page.getByRole('tooltip'))
    .toHaveTextContent("The game loads the file, but something in it won't work as intended.")
})

test('it is moved and resized, and stays on the screen', async () => {
  found({ count: 1, attention: 1 }, [finding(1, 'Wrong', 'a.msb', 'Odd')])
  await expect.element(dialog()).toBeVisible()
  const pull = (target: Element, x: number, y: number, dx: number, dy: number, last = 'pointerup') => {
    const send = (type: string, at: [number, number], on: EventTarget = window) =>
      on.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          button: 0,
          buttons: type === 'pointerup' ? 0 : 1,
          isPrimary: true,
          pointerId: 1,
          clientX: at[0],
          clientY: at[1],
        }),
      )
    send('pointerdown', [x, y], target)
    send('pointermove', [x + dx, y + dy])
    if (last === 'Escape') window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    else send(last, [x + dx, y + dy])
  }
  // The pointer is made up, so nothing can keep it
  const capture = vi.spyOn(Element.prototype, 'setPointerCapture').mockImplementation(() => {})
  stops.push(() => capture.mockRestore())
  const inside = (selector: string) => dialog().element().querySelector(selector)!
  const first = box()
  expect(first.width).toBeCloseTo(896)

  pull(inside('h2'), 300, 110, -100, 60)
  await vi.waitFor(() => expect(box().left).toBeCloseTo(first.left - 100))
  expect(box().top).toBeCloseTo(first.top + 60)
  pull(inside('.corner'), 1000, 600, -150, -120)
  await vi.waitFor(() => expect(box().width).toBeCloseTo(first.width - 150))
  expect(box().height).toBeCloseTo(first.height - 120)
  pull(inside('.right'), 900, 300, 40, 90)
  await vi.waitFor(() => expect(box().width).toBeCloseTo(first.width - 110))
  expect(box().height).toBeCloseTo(first.height - 120)
  const kept = box()
  pull(inside('.bottom'), 300, 500, 0, 50, 'Escape')
  await vi.waitFor(() => expect(box().height).toBeCloseTo(kept.height))

  // The title can always be reached
  pull(inside('h2'), 300, 110, 5000, 5000)
  await vi.waitFor(() => expect(box().left).toBeLessThan(1200 - 60))
  expect(box().top).toBeLessThan(700 - 20)
  ;(button('Close').last().element() as HTMLElement).click()
  const place = { ...gameFileCheck.place }
  found({ attention: 2 })
  await expect.element(dialog()).toBeInTheDocument()
  expect(gameFileCheck.place).toEqual(place)
})

test('a project whose game has no rules shows nothing, and another one its own', async () => {
  found({ count: 1, attention: 1 }, [finding(1, 'Wrong', 'a.msb', 'Odd')])
  await expect.element(dialog()).toBeVisible()
  saves = { isChecked: false, count: 0, held: [], attention: null }
  program.addProject('Two')
  program.changed()
  await expect.element(dialog()).not.toBeInTheDocument()

  // The window was open, as in the C# program
  saves = { isChecked: true, count: 0, held: [], attention: null }
  program.addProject('Three')
  program.changed()
  await expect
    .element(dialog().getByText('No problems found in the files saved since the project was loaded.'))
    .toBeVisible()
  await expect.element(dialog().getByText('Problems', { exact: true })).not.toBeInTheDocument()
  expect(calls('game-read/saves').at(-1)!.project).toBe(3)
})
