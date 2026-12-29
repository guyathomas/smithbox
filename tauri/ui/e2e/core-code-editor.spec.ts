import { expect, test, type Locator } from '@playwright/test'

test('Command+Shift+H opens Replace on macOS and Command+H leaves it closed', async ({ page }) => {
  // Exercise the Mac keymap even on the Linux browser runner. No native menu is present here.
  await page.addInitScript(() => Object.defineProperty(navigator, 'platform', { value: 'MacIntel' }))
  await page.goto('/code-editor.html')
  const text = page.getByRole('textbox', { name: 'AI script' })
  const bar = page.getByRole('search')
  await text.click()
  await text.press('Meta+h')
  await expect(bar).toHaveCount(0)
  await text.press('Meta+Shift+h')
  await expect(bar.getByRole('textbox')).toHaveCount(2)
  await page.keyboard.press('Meta+f')
  await expect(bar.getByRole('textbox')).toHaveCount(1)
  await page.keyboard.press('Meta+Shift+h')
  await expect(bar.getByRole('textbox')).toHaveCount(2)
})

test('the script editor', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto('/code-editor.html')
  const text = page.getByRole('textbox', { name: 'AI script' })
  const shown = page.locator('section', { has: text })
  const line = (part: string) => text.locator('.cm-line', { hasText: part }).first()
  await expect(line('Guard_Activate')).toBeVisible()

  // A real pointer selects by dragging, over the numbers too
  const first = (await line('local dist').locator('.code-function').boundingBox())!
  await page.mouse.move(first.x + 1, first.y + 5)
  await page.mouse.down()
  await page.mouse.move(first.x + first.width / 2, first.y + 5)
  await page.mouse.move(first.x + first.width - 1, first.y + 5)
  await page.mouse.up()
  await page.keyboard.type('SetN')
  await page.keyboard.press('Tab')
  await expect(line('local dist')).toHaveText('    local dist = ai:SetNumber(TARGET_ENE_0)')

  // Leaving by a press applies it; the find bar is not leaving
  await page.keyboard.press('ControlOrMeta+f')
  await page.keyboard.type('dist')
  await expect(shown.getByRole('status')).toHaveText('2 of 3')
  await expect(page.locator('output')).toHaveText('')
  await page.getByRole('textbox', { name: 'Beside it' }).click()
  await expect(page.locator('output')).toHaveText('Applied: guard')

  // What is refused stays, and the next editor of the page gets the keyboard
  await line('return false').locator('.code-keyword').first().click()
  await page.keyboard.press('End')
  await page.keyboard.type(')')
  await page.getByRole('textbox', { name: 'Event script' }).click()
  await expect(shown.getByText('Nothing is open for this ")".')).toBeVisible()
  await expect(line('return false)')).toBeVisible()
  await shown.locator('.code-marker').hover()
  await expect(page.getByRole('tooltip')).toHaveText('Nothing is open for this ")".')

  // Another text takes its place, and that is told
  await page.getByRole('button', { name: 'Change it from outside' }).click()
  await expect(line('Changed by somebody else')).toBeVisible()
  await expect(page.locator('output')).toHaveText('Lost: guard')
  expect(problems).toEqual([])
})

test('its lists and menus are inside of the window, whatever the UI scale', async ({ page }) => {
  await page.goto('/code-editor.html')
  await page.getByRole('combobox', { name: /^Scale/ }).click()
  await page.getByRole('option', { name: '2', exact: true }).click()
  const inside = async (what: Locator) => {
    const box = (await what.boundingBox())!
    const window = page.viewportSize()!
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.y).toBeGreaterThanOrEqual(0)
    expect(box.x + box.width).toBeLessThanOrEqual(window.width)
    expect(box.y + box.height).toBeLessThanOrEqual(window.height)
  }
  const popup = page.locator('.kit-popup:popover-open')
  const text = page.getByRole('textbox', { name: 'AI script' })
  const last = text.locator('.cm-line').nth(9)
  await last.click({ button: 'right' })
  await expect(page.getByRole('menuitem', { name: 'Unfold all' })).toBeVisible()
  await inside(popup)
  await page.keyboard.press('Escape')
  await expect(popup).toHaveCount(0)
  await last.click()
  await page.keyboard.press('Control+Space')
  await expect(popup.getByRole('option').first()).toBeVisible()
  await inside(popup)
  await page.keyboard.press('Escape')
  await expect(popup).toHaveCount(0)
  await expect(text).toBeFocused()
})

test('a text box in a dialog is applied and given up with it', async ({ page }) => {
  await page.goto('/code-editor.html')
  const note = page.getByRole('textbox', { name: 'Note', exact: true })
  const draft = page.getByRole('textbox', { name: 'New note' })
  const open = page.getByRole('button', { name: 'In a dialog...' })
  await open.click()
  await draft.click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Short')
  await page.getByRole('button', { name: 'Apply' }).click()
  await expect(draft).toHaveCount(0)
  await expect(note).toHaveText('Short')

  await open.click()
  await expect(draft).toHaveText('Short')
  await draft.click()
  await page.keyboard.type('Not ')
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(draft).toHaveCount(0)
  await expect(note).toHaveText('Short')

  // The first Escape gives up what was typed, the second one closes the dialog
  await open.click()
  await draft.click()
  await page.keyboard.type('Not ')
  await page.keyboard.press('Escape')
  await expect(draft).toHaveText('Short')
  await page.keyboard.press('Escape')
  await expect(draft).toHaveCount(0)
})
