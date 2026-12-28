import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { startHeadless } from './headless'

// A program of its own: the settings are for all of it, and the other tests must not see them change
let folder: string
let server: ReturnType<typeof startHeadless> | undefined
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'core-preferences-ui-'))
  server = startHeadless(folder, false)
  url = await server.address
})

test.afterAll(async () => {
  await server?.stop()
  if (folder) rmSync(folder, { recursive: true, force: true })
})

const openSettings = (page: Page) => page.getByRole('button', { name: 'Settings', exact: true }).click()

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test core-preferences-ui`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

const saved = (name: string) => {
  const path = join(folder, 'Configuration', name)
  return existsSync(path) ? (JSON.parse(readFileSync(path, 'utf8')) as Record<string, unknown>) : {}
}

test('settings, themes and shortcuts are changed, and kept', async ({ page }) => {
  test.setTimeout(180_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(`${url}/index.html`)
  await openSettings(page)

  await expect(page.getByText('Ignore Read Asserts', { exact: true })).toBeVisible()
  await picture(page, 'preferences-system')
  await page.getByRole('checkbox', { name: 'Ignore Read Asserts', exact: true }).click()
  await expect.poll(() => saved('Configuration.json').System_Ignore_Read_Asserts).toBe(true)

  // The size of the program follows at once
  const size = () => page.evaluate(() => getComputedStyle(document.documentElement).fontSize)
  await page.getByRole('tab', { name: 'Interface', exact: true }).click()
  const before = parseFloat(await size())
  await page.getByRole('textbox', { name: 'Interface Scale', exact: true }).fill('1.5')
  await page.keyboard.press('Enter')
  await expect.poll(async () => parseFloat(await size())).toBeCloseTo(before * 1.5, 1)
  await page.getByRole('textbox', { name: 'Interface Scale', exact: true }).fill('1')
  await page.keyboard.press('Enter')
  await expect.poll(async () => parseFloat(await size())).toBeCloseTo(before, 1)
  // An absolute font path goes through the settings service, even for a face bundled with the app.
  const font = join(import.meta.dirname, '../../../src/Smithbox.Data/Assets/Fonts/RobotoMono-Light.ttf')
  const customFace = () =>
    page.evaluate(() =>
      [...document.fonts].some((face) => face.family.includes('Smithbox English_Font') && face.status === 'loaded'),
    )
  const english = page.getByRole('textbox', { name: 'English Font', exact: true })
  await english.fill(font)
  await english.press('Enter')
  await expect.poll(() => saved('Configuration.json').English_Font).toBe(font)
  await expect.poll(customFace, { timeout: 30_000 }).toBe(true)
  await picture(page, 'preferences-interface')

  // So does its theme
  const background = () =>
    page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--ImGui_MainBg'))
  const dark = await background()
  await page.getByRole('combobox', { name: /^Theme Selection/ }).click()
  await page.getByRole('option', { name: 'Parchment' }).click()
  await expect.poll(background).not.toBe(dark)
  await picture(page, 'preferences-theme')
  await page
    .getByRole('button', { name: /^Main Background: #/ })
    .first()
    .click()
  await page.getByRole('dialog').getByRole('textbox').fill('#102030FF')
  await page.getByRole('tab', { name: 'Interface', exact: true }).click()
  await expect(page.getByRole('combobox', { name: 'Theme Selection: Your own colours' })).toBeVisible()

  // A shortcut
  const action = page.getByRole('group', { name: 'Save', exact: true })
  await action.getByRole('button', { name: 'Ctrl+S', exact: true }).click()
  await page.keyboard.press('Control+Shift+K')
  await expect(action.getByRole('button', { name: 'Ctrl+Shift+K', exact: true })).toBeVisible()
  await action.getByRole('button', { name: 'Clear the binding.' }).click()
  await expect(action.getByRole('button', { name: '...', exact: true })).toBeVisible()
  await picture(page, 'preferences-shortcuts')

  // It is all still there after the page is loaded again
  await page.reload()
  await openSettings(page)
  await expect(action.getByRole('button', { name: '...', exact: true })).toBeVisible()
  await expect(page.getByRole('checkbox', { name: 'Ignore Read Asserts', exact: true })).toBeChecked()
  await expect.poll(customFace, { timeout: 30_000 }).toBe(true)
  expect(await background()).toContain('6.')
  await action.getByRole('button', { name: 'Reset the binding to its default.' }).click()
  await expect(action.getByRole('button', { name: 'Ctrl+S', exact: true })).toBeVisible()

  // And gone once it is reset
  await page.getByRole('menuitem', { name: 'File' }).click()
  await page.getByRole('menuitem', { name: 'Revert Preferences' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'OK', exact: true }).click()
  await expect(page.getByRole('checkbox', { name: 'Ignore Read Asserts', exact: true })).not.toBeChecked()
  await expect.poll(customFace).toBe(false)
  await expect(page.getByText('Smithbox Version: 3.0.0')).toBeVisible()
  expect(problems).toEqual([])
})
