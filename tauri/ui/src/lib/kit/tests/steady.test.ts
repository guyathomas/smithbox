import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { setTexts } from '..'
import Steady from './Steady.svelte'

setTexts({})

async function setup() {
  const onclick = vi.fn()
  const ondragged = vi.fn()
  const page = await render(Steady, { onclick, ondragged })
  return { page, onclick, ondragged, field: page.getByLabelText('Field') }
}

test('what moves while it is pressed is still clicked', async () => {
  for (const [role, name, said] of [
    ['button', 'Press', 'button'],
    ['checkbox', 'Tick', 'box'],
    ['tab', 'B', 'b'],
  ] as const) {
    const { page, onclick, field } = await setup()
    await field.fill('new')
    await page.getByRole(role, { name }).click()
    await expect.element(page.getByText('new', { exact: true })).toBeInTheDocument()
    expect(onclick).toHaveBeenCalledExactlyOnceWith(said)
    await page.unmount()
  }
})

test('a press that moves away is no click', async () => {
  const { page, onclick, field } = await setup()
  await field.fill('new')
  await userEvent.dragAndDrop(page.getByRole('button', { name: 'Press' }), page.getByText('Far away'))
  await expect.element(page.getByText('new', { exact: true })).toBeInTheDocument()
  expect(onclick).not.toHaveBeenCalled()
  await page.getByRole('button', { name: 'Press' }).click()
  expect(onclick).toHaveBeenCalledExactlyOnceWith('button')
})

test('a button that is dragged keeps the pointer', async () => {
  const { page, ondragged } = await setup()
  await userEvent.dragAndDrop(page.getByRole('button', { name: 'Drag' }), page.getByLabelText('Field'))
  expect(ondragged).toHaveBeenCalled()
  expect(ondragged.mock.calls.every(([held]) => held)).toBe(true)
})

test('a text in a label keeps the pointer for itself', async () => {
  const { page } = await setup()
  const inner = page.getByLabelText('Inner')
  const label = inner.element().closest('label')!
  const captured = vi.fn()
  label.addEventListener('gotpointercapture', captured)
  await inner.click()
  await expect.element(inner).toHaveFocus()
  expect(captured).not.toHaveBeenCalled()
})

test('a Cancel that can’t be used doesn’t take the text', async () => {
  const { page, onclick, field } = await setup()
  await field.fill('kept')
  // It is blocked when it is pressed, and leaving the field unblocks it
  await page.getByRole('button', { name: 'Cancel' }).click({ force: true })
  await expect.element(page.getByText('kept', { exact: true })).toBeInTheDocument()
  expect(onclick).toHaveBeenCalledExactlyOnceWith('cancel')
})
