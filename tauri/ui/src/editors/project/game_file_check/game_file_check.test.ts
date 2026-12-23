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
import './panels'
import { gameFileCheck } from './state.svelte'

const SOURCE = 'game-read/findings'
const words = { ...texts, ...Object.fromEntries(own.Entries.map(({ Key, Text }) => [Key, Text])) }

let program: FakeProgram
let lists: FakeLists
let saves: Omit<GameReadSaves, 'version' | 'docs'>
let rows: FakeRow[]
/** What Save Anyway answers. */
let written: () => boolean | Promise<boolean>
let stops: (() => void)[] = []

const finding = (id: number, severity: 'Fatal' | 'Wrong' | 'Notice', file: string, problem: string): FakeRow => ({
  id,
  cells: [file, problem, severity, `map/m10.msb.dcx > ${file}`, `${problem}\n\nRule: MSB-${id}`],
})

async function start() {
  saves = { isChecked: true, count: 0, held: [], attention: null }
  rows = []
  written = () => {
    saves = { ...saves, held: [] }
    return true
  }
  defineDemo()
  program = fakeProgram({ 'settings/localization': () => ({ language: 'English', texts: words }) })
  lists = fakeLists({ [SOURCE]: rows, npcs: [{ id: 1, cells: ['npc'] }] }, program.mock.emit)
  const { 'list/open': open, 'list/refresh': refresh, ...others } = lists.handlers
  const choose = (args: unknown) => {
    const { showNotes } = args as { showNotes: boolean }
    lists.rows[SOURCE] = rows.filter((row) => showNotes || row.cells[2] !== 'Notice')
  }
  let version = 1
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
    'game-read/saves': () => ({ version: ++version, docs: [lists.doc], ...saves }),
    'game-read/noticed': (attention) => {
      if (saves.attention !== null && attention >= saves.attention) saves = { ...saves, attention: null }
      return null
    },
    'game-read/drop-held': () => {
      saves = { ...saves, count: saves.count - saves.held.length, held: [] }
      lists.changed(program.mock)
      return null
    },
    'game-read/save-held': async () => {
      const all = await written()
      lists.changed(program.mock)
      return all
    },
  })
  program.addProject('One', ['param', 'text'])
  const kit = await startKit()
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(Shell)
  Object.assign((container as HTMLElement).style, { width: '1200px', height: '700px' })
  stops.push(() => void unmount())
  shell.activate('param')
  await vi.waitFor(() => expect(panel()?.childElementCount).toBeGreaterThan(0))
  await vi.waitFor(() => expect(calls('game-read/saves')).not.toHaveLength(0))
}

/** A save finds something, as the guard in Rust tells it. */
function found(what: Partial<typeof saves>, findings: FakeRow[] = rows) {
  rows = findings
  saves = { ...saves, ...what }
  lists.changed(program.mock)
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
  expect(calls('game-read/drop-held')).toHaveLength(1)
  expect(calls('game-read/save-held')).toHaveLength(0)

  // One that can't be written keeps the window open
  found({ count: 1, held: ['map/m10.msb.dcx'], attention: 2 }, held)
  let write = (_: boolean) => {}
  written = () => new Promise<boolean>((resolve) => (write = resolve))
  await button('Save Anyway').click()
  await expect.element(button('Save Anyway')).toHaveAttribute('aria-disabled', 'true')
  await expect.element(button("Don't Save")).toHaveAttribute('aria-disabled', 'true')
  write(false)
  await expect.element(button('Save Anyway')).not.toHaveAttribute('aria-disabled')

  written = () => {
    throw new ApiError({ code: 'Io', message: 'The disk is full', details: null })
  }
  await button('Save Anyway').click()
  await vi.waitFor(() => expect(log.warnings.some(({ text }) => text.includes('The disk is full'))).toBe(true))
  await expect.element(button('Save Anyway')).toBeVisible()

  written = () => {
    saves = { ...saves, held: [] }
    return true
  }
  await button('Save Anyway').click()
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
