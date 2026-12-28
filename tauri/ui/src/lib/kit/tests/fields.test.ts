import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { finishEdits, joinEdits, setTexts } from '..'
import Fields from './Fields.svelte'

setTexts({})
const refuse = (message: string) => Promise.reject(new ApiError({ code: 'Invalid', message, details: null }))

async function setup(props: { kind?: 'text' | 'number' | 'area'; oncommit?: (text: string) => unknown } = {}) {
  const oncommit = vi.fn(props.oncommit ?? (() => {}))
  const onstep = vi.fn()
  const page = await render(Fields, { kind: props.kind, oncommit, onstep })
  const field = page.getByLabelText('Field')
  return { page, field, oncommit, onstep }
}

test('Enter, Tab and a click elsewhere apply', async () => {
  const { page, field, oncommit } = await setup()
  await field.fill('by enter')
  expect(oncommit).not.toHaveBeenCalled()
  await userEvent.keyboard('{Enter}')
  expect(oncommit).toHaveBeenLastCalledWith('by enter', { id: 1 })
  await field.fill('by tab')
  await userEvent.keyboard('{Tab}')
  expect(oncommit).toHaveBeenLastCalledWith('by tab', { id: 1 })
  await field.fill('by click')
  await page.getByRole('button', { name: 'Other' }).click()
  expect(oncommit).toHaveBeenLastCalledWith('by click', { id: 1 })
  expect(oncommit).toHaveBeenCalledTimes(3)
})

test('Escape and a click on Cancel give the text up', async () => {
  const { page, field, oncommit } = await setup()
  await field.fill('gone')
  await userEvent.keyboard('{Escape}')
  await expect.element(field).toHaveValue('one')
  await expect.element(field).not.toHaveFocus()
  await field.fill('gone too')
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect.element(field).toHaveValue('one')
  expect(oncommit).not.toHaveBeenCalled()
  // Neither leaves anything behind that would swallow the next edit
  await field.fill('kept')
  await userEvent.keyboard('{Enter}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('kept', { id: 1 })
})

test('leaving without a change applies nothing', async () => {
  const { field, oncommit } = await setup()
  await field.click()
  await userEvent.keyboard('{Enter}')
  await field.fill('x')
  await field.fill('one')
  await userEvent.keyboard('{Enter}')
  expect(oncommit).not.toHaveBeenCalled()
})

test('a selection that changes while typing: the edit goes to the first object', async () => {
  const { page, field, oncommit } = await setup()
  await field.fill('for one')
  page.component.select(2)
  await expect.element(field).toHaveValue('for one')
  await userEvent.keyboard('{Enter}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('for one', { id: 1 })
  await expect.element(field).toHaveValue('two')
})

test('a list that selects on pointer down: the edit goes to the first object', async () => {
  const { page, field, oncommit } = await setup()
  await field.fill('for one')
  await page.getByRole('option', { name: 'Row 2' }).click()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('for one', { id: 1 })
  await expect.element(field).toHaveValue('two')
})

test('a field that is removed while typing applies', async () => {
  const { page, field, oncommit } = await setup()
  await field.fill('last words')
  page.component.remove()
  await expect.element(field).not.toBeInTheDocument()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('last words', { id: 1 })
})

test('an event does not overwrite what is being typed', async () => {
  const { page, field, oncommit } = await setup()
  await field.fill('mine')
  page.component.set(1, 'theirs')
  await expect.element(field).toHaveValue('mine')
  await userEvent.keyboard('{Escape}')
  await expect.element(field).toHaveValue('theirs')
  expect(oncommit).not.toHaveBeenCalled()
})

test('finishEdits applies and keeps the focus', async () => {
  const { field, oncommit } = await setup()
  await field.fill('before saving')
  finishEdits()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('before saving', { id: 1 })
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  expect(oncommit).toHaveBeenCalledTimes(1)
})

test('an editor of another kind is finished and cancelled with the fields', async () => {
  const { page } = await setup()
  const editor = { finish: vi.fn(), cancel: vi.fn() }
  const leave = joinEdits(editor)
  finishEdits()
  expect(editor.finish).toHaveBeenCalledOnce()
  await page.getByRole('button', { name: 'Other' }).click()
  expect(editor.cancel).not.toHaveBeenCalled()
  await page.getByRole('button', { name: 'Cancel' }).click()
  expect(editor.cancel).toHaveBeenCalledOnce()
  leave()
  finishEdits()
  expect(editor.finish).toHaveBeenCalledOnce()
})

test('Enter that ends an IME composition stays in the field', async () => {
  const { field, oncommit } = await setup()
  await field.fill('漢')
  const input = field.element()
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true }))
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true }))
  expect(oncommit).not.toHaveBeenCalled()
  await expect.element(field).toHaveFocus()
})

test('a refused text stays with its message until it is corrected', async () => {
  const { page, field, oncommit } = await setup({
    oncommit: (text) => (text === 'bad' ? refuse('not a number') : Promise.resolve()),
  })
  await field.fill('bad')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('alert')).toHaveTextContent('not a number')
  await expect.element(field).toHaveValue('bad')
  await field.click()
  await userEvent.keyboard('{Escape}')
  await expect.element(field).toHaveValue('one')
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()

  await field.fill('bad')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('alert')).toBeInTheDocument()
  // Put back by hand: that is no edit
  await field.fill('one')
  await userEvent.keyboard('{Enter}')
  expect(oncommit).toHaveBeenCalledTimes(2)
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('the message of one object is not shown for another', async () => {
  const { page, field } = await setup({ oncommit: () => refuse('no') })
  await field.fill('bad')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('alert')).toBeInTheDocument()
  page.component.select(2)
  await expect.element(field).toHaveValue('two')
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('TextArea: Enter makes a line, Ctrl+Enter applies, and CRLF stays CRLF', async () => {
  const { page, field, oncommit } = await setup({ kind: 'area' })
  page.component.set(1, 'a\r\nb')
  await expect.element(field).toHaveValue('a\nb')
  await field.click()
  const end = navigator.platform.startsWith('Mac') ? '{Meta>}{ArrowDown}{/Meta}' : '{Control>}{End}{/Control}'
  await userEvent.keyboard(end + '{Enter}c')
  expect(oncommit).not.toHaveBeenCalled()
  await userEvent.keyboard('{ControlOrMeta>}{Enter}{/ControlOrMeta}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('a\r\nb\r\nc', { id: 1 })
})

const pointer = (type: string, x: number, more: PointerEventInit = {}) =>
  new PointerEvent(type, {
    bubbles: true,
    isPrimary: true,
    pointerId: 1,
    clientX: x,
    clientY: 5,
    buttons: type === 'pointerup' ? 0 : 1,
    ...more,
  })

test('NumberField counts the steps of a drag', async () => {
  const { page, field, onstep } = await setup({ kind: 'number' })
  const handle = field.element().closest('.number')!.querySelector('.handle')!
  // A pointer that only exists in the test can't be captured
  handle.setPointerCapture = () => {}
  handle.dispatchEvent(pointer('pointerdown', 100))
  window.dispatchEvent(pointer('pointermove', 105))
  page.component.select(2)
  window.dispatchEvent(pointer('pointermove', 107, { shiftKey: true }))
  await vi.waitFor(() => expect(onstep).toHaveBeenLastCalledWith(25, { id: 1 }, 'live'))
  window.dispatchEvent(pointer('pointerup', 107))
  expect(onstep).toHaveBeenLastCalledWith(25, { id: 1 }, 'done')

  onstep.mockClear()
  handle.dispatchEvent(pointer('pointerdown', 100))
  window.dispatchEvent(pointer('pointermove', 90))
  await userEvent.keyboard('{Escape}')
  expect(onstep).toHaveBeenLastCalledWith(0, { id: 2 }, 'cancel')
  window.dispatchEvent(pointer('pointerup', 90))
  expect(onstep.mock.calls.filter((call) => call[2] === 'done')).toEqual([])
})

test('Ctrl with an arrow steps, after what was typed', async () => {
  const { field, oncommit, onstep } = await setup({ kind: 'number' })
  await field.fill('12')
  await userEvent.keyboard('{ControlOrMeta>}{ArrowUp}{/ControlOrMeta}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('12', { id: 1 })
  expect(onstep).toHaveBeenCalledExactlyOnceWith(1, { id: 1 }, 'done')
  expect(oncommit.mock.invocationCallOrder[0]).toBeLessThan(onstep.mock.invocationCallOrder[0]!)
})

test('Command does the same, as on a Mac Ctrl with an arrow belongs to the system', async () => {
  const { field, onstep } = await setup({ kind: 'number' })
  await field.click()
  await userEvent.keyboard('{Meta>}{ArrowDown}{/Meta}')
  expect(onstep).toHaveBeenCalledExactlyOnceWith(-1, { id: 1 }, 'done')
})
