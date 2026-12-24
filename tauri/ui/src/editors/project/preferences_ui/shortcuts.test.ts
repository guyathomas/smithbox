import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { setTexts, startKit } from '$lib/kit'
import { startShell } from '$lib/shell'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { BindingInfo, KeybindInfo } from '../../../bindings/sb-settings/settings'
import Shortcuts from './Shortcuts.svelte'
import { texts } from '$lib/settings/testing'

const binding = (code: string | null, text: string, more: Partial<BindingInfo> = {}): BindingInfo => ({
  key: 1,
  code,
  ctrl: false,
  shift: false,
  alt: false,
  text,
  ...more,
})

function info<Id extends string>(id: Id, bindings: BindingInfo[], more: Partial<KeybindInfo<Id>> = {}) {
  const category = { category: 'Common', categoryTitle: 'INPUT_Category_Common' }
  return { id, ...category, title: `KEY_${id}`, help: '', hidden: false, bindings, defaults: bindings, ...more }
}

let program: FakeProgram
let stops: (() => void)[] = []

const own: Record<string, string> = {
  ...texts,
  INPUT_Category_Common: 'Common',
  CATEGORY_Map: 'Map things',
  KEY_Save: 'Save',
  KEY_Undo: 'Undo',
  KEY_Redo: 'Redo',
  KEY_Copy: 'Copy',
  KEY_MoveForward: 'Move forward',
  HELP_Forward: 'Moves the camera',
  KEY_Select: 'Select',
  KEY_Pan: 'Pan',
}

beforeEach(async () => {
  await page.viewport(1000, 700)
  program = fakeProgram({
    'settings/localization': () => ({ language: 'English', texts: own }),
    'settings/keybinds': () => ({
      keys: [
        info('Save', [binding('KeyS', 'Ctrl+S', { ctrl: true })]),
        info('Undo', []),
        info('Redo', [binding(null, 'Ctrl+Unknown', { key: 0, ctrl: true })]),
        info('Copy', [binding('KeyC', 'Ctrl+C', { ctrl: true })], { hidden: true }),
        info('MoveForward', [binding('KeyW', 'W'), binding('ArrowUp', 'Up')], {
          category: 'MapEditor',
          categoryTitle: 'CATEGORY_Map',
          help: 'HELP_Forward',
        }),
      ] as never,
      mouse: [
        info('Select', [binding(null, 'Left', { key: 0 })]),
        info('Pan', [binding(null, 'Shift+99', { key: 99, shift: true })]),
      ] as never,
    }),
    'settings/set-binding': () => null,
    'settings/clear-bindings': () => null,
    'settings/reset-bindings': () => null,
  })
  const kit = await startKit()
  setTexts(own)
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(Shortcuts)
  Object.assign((container as HTMLElement).style, { display: 'flex', width: '700px', height: '600px' })
  stops.push(() => void unmount())
  await expect.element(action('Save')).toBeVisible()
})
afterEach(() => {
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
})

const action = (name: string) => page.getByRole('group', { name, exact: true })
const key = (name: string, text: string) => action(name).getByRole('button', { name: text, exact: true })
const waiting = () => page.getByRole('button', { name: own.INPUT_Action_Press_Combo!, exact: true })
const calls = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)

test('the next key takes the place of the one that was clicked', async () => {
  await key('Save', 'Ctrl+S').click()
  await expect.element(waiting()).toBeVisible()
  // Only holding these isn't a shortcut yet
  await userEvent.keyboard('{Control>}{Shift>}')
  await expect.element(waiting()).toBeVisible()
  await userEvent.keyboard('k{/Shift}{/Control}')
  await expect.element(waiting()).not.toBeInTheDocument()
  expect(calls('settings/set-binding')).toEqual([
    { action: 'Save', index: 0, pressed: { kind: 'Key', code: 'KeyK' }, ctrl: true, shift: true, alt: false },
  ])
})

test('while it waits, the key does nothing else', async () => {
  const heard = vi.fn()
  window.addEventListener('keydown', heard)
  await key('Move forward', 'Up').click()
  await userEvent.keyboard('{Escape}')
  window.removeEventListener('keydown', heard)
  expect(heard).not.toHaveBeenCalled()
  // Escape is a key like the others
  expect(calls('settings/set-binding')).toEqual([
    {
      action: 'MoveForward',
      index: 1,
      pressed: { kind: 'Key', code: 'Escape' },
      ctrl: false,
      shift: false,
      alt: false,
    },
  ])
})

test('holding the key doesn’t begin again', async () => {
  for (const name of ['{ }', '{Enter}']) {
    const hold = name.replace('}', '>3}')
    await key('Save', 'Ctrl+S').click()
    await expect.element(waiting()).toBeVisible()
    await userEvent.keyboard(hold + name.replace('{', '{/'))
    await expect.element(waiting()).not.toBeInTheDocument()
  }
  await userEvent.keyboard('{Tab}')
  expect(calls('settings/set-binding')).toHaveLength(2)
  // The next press is one like any other
  await userEvent.keyboard('{Shift>}{Tab}{/Shift}{Enter}')
  await expect.element(waiting()).toBeVisible()
})

test('an action without a key has a place for one', async () => {
  await expect.element(key('Redo', '...')).toBeVisible()
  await key('Undo', '...').click()
  await userEvent.keyboard('z')
  await vi.waitFor(() => expect(calls('settings/set-binding')).toHaveLength(1))
  expect(calls('settings/set-binding')[0]).toMatchObject({ action: 'Undo', index: 0 })
})

test('a click elsewhere, or on the button again, ends the waiting', async () => {
  await key('Save', 'Ctrl+S').click()
  await waiting().click()
  await expect.element(waiting()).not.toBeInTheDocument()
  await key('Save', 'Ctrl+S').click()
  await action('Undo').getByText('Undo').click()
  await expect.element(waiting()).not.toBeInTheDocument()
  await key('Save', 'Ctrl+S').click()
  await key('Move forward', 'W').click()
  await expect.element(action('Move forward').getByText(own.INPUT_Action_Press_Combo!)).toBeVisible()
  expect(calls('settings/set-binding')).toEqual([])
})

test('a mouse button is taken with what is held, and Escape gives up', async () => {
  await page.getByRole('tab', { name: own.INPUT_Tab_Mousebinds! }).click()
  await expect.element(key('Pan', '...')).toBeVisible()
  await key('Select', 'Left').click()
  await expect.element(waiting()).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(waiting()).not.toBeInTheDocument()
  await key('Select', 'Left').click()
  await waiting().click({ button: 'right', modifiers: ['Alt'] })
  await expect.element(waiting()).not.toBeInTheDocument()
  expect(calls('settings/set-binding')).toEqual([
    { action: 'Select', index: 0, pressed: { kind: 'Button', button: 2 }, ctrl: false, shift: false, alt: true },
  ])
  // The click that was taken doesn't begin another
  await expect.element(waiting()).not.toBeInTheDocument()
  // And the next ones work again
  await key('Select', 'Left').click()
  await expect.element(waiting()).toBeVisible()
})

test('the mouse button for back doesn’t leave the page', async () => {
  await page.getByRole('tab', { name: own.INPUT_Tab_Mousebinds! }).click()
  await key('Select', 'Left').click()
  await expect.element(waiting()).toBeVisible()
  const target = waiting().element()
  const press = { button: 3, bubbles: true, cancelable: true }
  // Taking this one would hide the others from the page, and the browser would go back
  expect(target.dispatchEvent(new PointerEvent('pointerdown', press))).toBe(true)
  target.dispatchEvent(new PointerEvent('pointerup', press))
  for (const name of ['mousedown', 'mouseup', 'auxclick']) {
    expect(target.dispatchEvent(new MouseEvent(name, press))).toBe(false)
  }
  await vi.waitFor(() => expect(calls('settings/set-binding')).toHaveLength(1))
  expect(calls('settings/set-binding')).toMatchObject([{ action: 'Select', pressed: { kind: 'Button', button: 3 } }])
})

test('one is put back or removed', async () => {
  await action('Save').getByRole('button', { name: own.INPUT_Action_Revert_Binding! }).click()
  await action('Save').getByRole('button', { name: own.INPUT_Action_Clear_Binding! }).click()
  expect(calls('settings/reset-bindings')).toEqual([{ device: 'Keyboard', action: 'Save' }])
  expect(calls('settings/clear-bindings')).toEqual([{ device: 'Keyboard', action: 'Save' }])
})

test('the search looks at names, explanations and keys. What is hidden stays hidden', async () => {
  await expect.element(action('Copy')).not.toBeInTheDocument()
  const search = page.getByRole('textbox', { name: own.INPUT_Keybinds_Filter_Hint! })
  await search.fill('CAMERA')
  await expect.element(action('Save')).not.toBeInTheDocument()
  await expect.element(action('Move forward')).toBeVisible()
  await search.fill('ctrl+')
  await expect.element(action('Save')).toBeVisible()
  await expect.element(action('Move forward')).not.toBeInTheDocument()
  await expect.element(action('Copy')).not.toBeInTheDocument()
})
