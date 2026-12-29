import { expect, onTestFinished, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { confirm, isDialogOpen, isTextEntry, setTexts } from '..'
import Overlays from './Overlays.svelte'

setTexts({
  KIT_Apply: 'Apply',
  KIT_Close: 'Close',
  INTERFACE_Message_Box_OK: 'OK',
  INTERFACE_Message_Box_Cancel: 'Cancel',
})

async function setup(onapply: (draft: string) => unknown = () => {}) {
  const props = { onapply: vi.fn(onapply), oncancel: vi.fn(), onselect: vi.fn() }
  const page = await render(Overlays, props)
  return { page, ...props, button: (name: string) => page.getByRole('button', { name, exact: true }) }
}

test('dialog: only Apply applies, with what was just typed', async () => {
  const { page, button, onapply } = await setup()
  await button('Open').click()
  expect(isDialogOpen()).toBe(true)
  const name = page.getByLabelText('Name')
  await expect.element(name).toHaveFocus()
  expect(isTextEntry(name.element())).toBe(true)
  await name.fill('new')
  // Apply is still blocked when it is pressed: leaving the field unblocks it
  await button('Apply').click({ force: true })
  expect(onapply).toHaveBeenCalledExactlyOnceWith('new')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  await expect.element(button('Open')).toHaveFocus()
  expect(isDialogOpen()).toBe(false)
})

test('dialog: Enter in a field and moving to the next one apply nothing', async () => {
  const { page, button, onapply } = await setup()
  await button('Open').click()
  await page.getByLabelText('Name').fill('new')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByLabelText('Second')).toHaveFocus()
  await userEvent.keyboard('x{Enter}')
  expect(onapply).not.toHaveBeenCalled()
  await expect.element(page.getByRole('dialog')).toBeVisible()
})

test('dialog: Escape gives up the text first, then the dialog', async () => {
  const { page, button, onapply, oncancel } = await setup()
  await button('Open').click()
  await page.getByLabelText('Name').fill('new')
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByLabelText('Name')).toHaveValue('')
  await expect.element(page.getByRole('dialog')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  expect(oncancel).toHaveBeenCalledOnce()
  expect(onapply).not.toHaveBeenCalled()
})

test('dialog: Escape that ends an IME composition keeps it open', async () => {
  const { page, button, oncancel } = await setup()
  await button('Open').click()
  const name = page.getByLabelText('Name')
  await name.fill('漢')
  // WebKit sends it after the composition, with this code
  name.element().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', keyCode: 229, bubbles: true }))
  await expect.element(name).toHaveValue('漢')
  await expect.element(page.getByRole('dialog')).toBeVisible()
  expect(oncancel).not.toHaveBeenCalled()
})

test('dialog: a failure is shown and the draft stays', async () => {
  const { page, button } = await setup(() => {
    throw new ApiError({ code: 'Conflict', message: 'The name is taken', details: null })
  })
  await button('Open').click()
  await page.getByLabelText('Name').fill('new')
  await button('Apply').click({ force: true })
  await expect.element(page.getByRole('alert').getByText('The name is taken')).toBeVisible()
  await expect.element(page.getByLabelText('Name')).toHaveValue('new')
})

test('confirm waits for the answer, and a dangerous one begins at Cancel', async () => {
  const first = confirm({ title: 'Delete', text: 'Delete it?', danger: true })
  await expect.element(screen.getByText('Cancel')).toBeVisible()
  await userEvent.keyboard('{Enter}')
  expect(await first).toBe(false)
  const second = confirm({ title: 'Save', text: 'Save it?' })
  await expect.element(screen.getByText('Save it?')).toBeVisible()
  await userEvent.keyboard('{Enter}')
  expect(await second).toBe(true)
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()
})

test('a menu opened without browser focus returns to its button and lets an action focus a dialog', async () => {
  const { page, button, onselect } = await setup()
  const field = document.createElement('input')
  document.body.append(field)
  onTestFinished(() => field.remove())
  // Like a click in WebKit, dispatching the click alone leaves the previous field focused.
  const click = (name: string) =>
    button(name)
      .element()
      .dispatchEvent(new MouseEvent('click', { bubbles: true }))
  const copy = page.getByRole('menuitem', { name: 'Copy' })
  field.focus()
  click('Actions')
  await expect.element(copy).toHaveFocus()
  await userEvent.keyboard('{Escape}')
  await expect.element(button('Actions')).toHaveFocus()

  onselect.mockImplementationOnce(() => click('Open'))
  field.focus()
  click('Actions')
  await expect.element(copy).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByLabelText('Name')).toHaveFocus()
  await button('Cancel').click()
  await expect.element(button('Actions')).toHaveFocus()
})

test('menu by keyboard', async () => {
  const { page, button, onselect } = await setup()
  const item = (name: string) => page.getByRole('menuitem', { name })
  button('Actions').element().focus()
  await userEvent.keyboard('{ArrowDown}')
  await expect.element(item('Copy')).toHaveFocus()
  // A blocked entry can be reached, so that it can say why, but not chosen
  await userEvent.keyboard('{ArrowDown}{Enter}')
  await expect.element(item('Paste')).toHaveFocus()
  expect(onselect).not.toHaveBeenCalled()
  // A switch leaves the menu open
  await userEvent.keyboard('{ArrowDown} ')
  await expect.element(page.getByRole('menuitemcheckbox')).toHaveAttribute('aria-checked', 'true')
  await userEvent.keyboard('m{ArrowRight}')
  await expect.element(item('Inner')).toHaveFocus()
  await userEvent.keyboard('{ArrowLeft}')
  await expect.element(item('More')).toHaveFocus()
  await expect.element(item('Inner')).not.toBeInTheDocument()
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(item('Inner')).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  expect(onselect).toHaveBeenCalledExactlyOnceWith('Inner')
  await expect.element(item('Copy')).not.toBeInTheDocument()
  await expect.element(button('Actions')).toHaveFocus()

  await userEvent.keyboard('{Enter}')
  await expect.element(item('Copy')).toHaveFocus()
  await userEvent.keyboard('{Escape}')
  await expect.element(button('Actions')).toHaveFocus()
})

test('menu bar: the arrows go from menu to menu', async () => {
  const { page } = await setup()
  const item = (name: string) => page.getByRole('menuitem', { name, exact: true })
  await item('File').click()
  await expect.element(item('Copy')).toHaveFocus()
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(item('Undo')).toHaveFocus()
  await expect.element(item('Copy')).not.toBeInTheDocument()
  await userEvent.keyboard('{Escape}')
  await expect.element(item('Edit')).toHaveFocus()
})

test('context menu', async () => {
  const { page, onselect } = await setup()
  await page.getByText('Place').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Copy' }).click()
  expect(onselect).toHaveBeenCalledExactlyOnceWith('Copy')
  await page.getByText('Place').click({ button: 'right' })
  await expect.element(page.getByRole('menu')).toBeVisible()
  document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
  await expect.element(page.getByRole('menu')).not.toBeInTheDocument()
})

test('Shift+F10 opens one menu even when the browser supplies only a key event', async () => {
  const { page, onselect } = await setup()
  const target = page.getByText('Place').element()
  const key = new KeyboardEvent('keydown', { key: 'F10', shiftKey: true, bubbles: true, cancelable: true })
  target.dispatchEvent(key)
  expect(key.defaultPrevented).toBe(true)
  await page.getByRole('menuitem', { name: 'Copy' }).click()
  expect(onselect).toHaveBeenCalledExactlyOnceWith('Copy')
})

test('a disabled button says why and does nothing', async () => {
  const { page, button, onselect } = await setup()
  await button('Blocked').click({ force: true })
  expect(onselect).not.toHaveBeenCalled()
  await button('Open').hover()
  await button('Blocked').hover()
  await expect.element(page.getByRole('tooltip')).toHaveTextContent('Not now.')
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByRole('tooltip')).not.toBeInTheDocument()
})

test('tabs by keyboard', async () => {
  const { page, onselect } = await setup()
  const tab = (name: string) => page.getByRole('tab', { name })
  await tab('A').click()
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(tab('B')).toHaveFocus()
  await expect.element(page.getByRole('tabpanel')).toHaveTextContent('Page b')
  await userEvent.keyboard('{Delete}')
  expect(onselect).toHaveBeenCalledExactlyOnceWith('close b')
  await userEvent.keyboard('{End}{ArrowRight}')
  await expect.element(page.getByRole('tabpanel')).toHaveTextContent('Page a')
})

test('the bars of Splitter and Table move', async () => {
  const { page, onselect } = await setup()
  const bar = page.getByRole('separator', { name: 'Bar' })
  await expect.element(bar).toHaveAttribute('aria-valuenow', '50')
  bar.element().focus()
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(bar).toHaveAttribute('aria-valuenow', '52')
  await userEvent.dragAndDrop(bar, page.getByText('one'), { targetPosition: { x: 100, y: 5 } })
  expect(Number(bar.element().getAttribute('aria-valuenow'))).toBeLessThan(45)

  page.getByRole('separator', { name: 'X' }).element().focus()
  await userEvent.keyboard('{ArrowLeft}')
  const shares = JSON.parse(onselect.mock.lastCall![0]) as { x: number; y: number }
  expect(shares.x).toBeLessThan(1)
  expect(shares.x + shares.y).toBeCloseTo(2)
})

test('a title of a Table sorts by its column, and again the other way round', async () => {
  const { page, onselect } = await setup()
  const title = page.getByRole('columnheader', { name: 'Sorted X' })
  await expect.element(title).toHaveAttribute('aria-sort', 'none')
  await title.getByRole('button').click()
  await expect.element(title).toHaveAttribute('aria-sort', 'ascending')
  await title.getByRole('button').click()
  await expect.element(title).toHaveAttribute('aria-sort', 'descending')
  await page.getByRole('columnheader', { name: 'Sorted Y' }).getByRole('button').click()
  await expect.element(title).toHaveAttribute('aria-sort', 'none')
  expect(onselect).toHaveBeenLastCalledWith('{"id":"y","descending":false}')
})
