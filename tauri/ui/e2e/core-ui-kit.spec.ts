import { expect, test } from '@playwright/test'

test('the gallery of components', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto('/gallery.html')
  const list = page.getByRole('listbox', { name: 'Rows' })
  await expect(list.getByRole('option').first()).toContainText('10000')

  // A real pointer drags a row; vitest can only pretend
  const from = (await list.getByRole('option').nth(1).boundingBox())!
  const to = (await list.getByRole('option').nth(4).boundingBox())!
  await page.mouse.move(from.x + 30, from.y + 5)
  await page.mouse.down()
  await page.mouse.move(from.x + 30, from.y + 30)
  await page.mouse.move(to.x + 30, to.y + to.height - 3)
  await page.mouse.up()
  await expect(page.locator('output')).toHaveText('2 after 10040')

  // A long menu, a list and a picker inside the window, whatever the UI scale
  await page.getByRole('combobox', { name: /^Scale/ }).click()
  await page.getByRole('option', { name: '2', exact: true }).click()
  await page.getByRole('combobox', { name: /^Behaviour/ }).click()
  const popup = (await page.locator('.kit-popup:popover-open').boundingBox())!
  const window = page.viewportSize()!
  expect(popup.y).toBeGreaterThanOrEqual(0)
  expect(popup.y + popup.height).toBeLessThanOrEqual(window.height)
  expect(popup.x + popup.width).toBeLessThanOrEqual(window.width)
  await page.keyboard.press('End')
  await page.keyboard.press('Escape')
  await expect(page.locator('.kit-popup:popover-open')).toHaveCount(0)
  expect(problems).toEqual([])
})
