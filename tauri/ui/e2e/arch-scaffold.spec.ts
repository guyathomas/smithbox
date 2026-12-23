import { expect, test } from '@playwright/test'

test('every kind of command, from a component to Rust and back', async ({ page }) => {
  await page.goto('/e2e.html')
  // Other tests may have opened projects in the same program
  await expect(page.getByLabel('Opened')).toHaveText(/\d+/)
  const before = Number(await page.getByLabel('Opened').textContent())
  await page.getByRole('button', { name: 'Open' }).click()
  const number = page.getByLabel('Number', { exact: true })
  await expect(number).toHaveText('5')
  await expect(page.getByLabel('Opened')).toHaveText(String(before + 1))

  await page.getByLabel('New number').fill('12')
  await page.getByRole('button', { name: 'Set' }).click()
  await expect(number).toHaveText('12')

  await page.getByLabel('New number').fill('many')
  await page.getByRole('button', { name: 'Set' }).click()
  await expect(page.getByRole('alert')).toHaveText('Invalid: "many" is not a number')

  await page.getByRole('button', { name: 'Add slowly' }).click()
  await expect(page.getByLabel('Sum')).toHaveText('15')
  await expect(page.getByLabel('Progress')).toHaveText(/^0\.\d+$/)
  await expect(number).toHaveText('15')

  await page.getByRole('button', { name: 'Bytes' }).click()
  await expect(page.getByLabel('Size')).toHaveText('300')
})

test('two projects are kept apart', async ({ page }) => {
  await page.goto('/e2e.html')
  await page.getByRole('button', { name: 'Open' }).click()
  await page.getByRole('button', { name: 'Open' }).click()
  const [first, second] = [page.locator('section').nth(0), page.locator('section').nth(1)]
  await expect(second.getByLabel('Number', { exact: true })).toHaveText('5')
  await first.getByLabel('New number').fill('8')
  await first.getByRole('button', { name: 'Set' }).click()
  await expect(first.getByLabel('Number', { exact: true })).toHaveText('8')
  await expect(second.getByLabel('Number', { exact: true })).toHaveText('5')
})

test('the built page reaches the program', async ({ page }) => {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto('/')
  await expect(page.getByRole('button', { name: 'No project', exact: true })).toBeVisible()
  expect(errors).toEqual([])
})
