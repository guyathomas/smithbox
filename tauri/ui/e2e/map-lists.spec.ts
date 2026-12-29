import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-lists',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('Load List disabled paths, raw edits, save and revert', async ({ page }) => {
  test.setTimeout(150_000)
  await page.setViewportSize({ width: 1850, height: 1250 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  mkdirSync(project.path('other'), { recursive: true })
  const file = project.path('other/ingamestay.loadlist')
  writeFileSync(file, 'map:/a  #note\r\n#map:/b\r\n')
  await project.open(page)
  const tools = page.locator('[data-panel^="map/tools"]')
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) await picker.click()
  await page.getByText('Load Lists', { exact: true }).last().click()
  await tools.getByRole('combobox', { name: /^File:/ }).click()
  await page.getByRole('option', { name: '/other/ingamestay.loadlist', exact: true }).click()
  const paths = tools.getByRole('textbox', { name: 'Path', exact: true })
  await expect(paths.first()).toHaveValue('map:/a')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  await tools.getByRole('checkbox', { name: 'Enabled' }).last().click()
  await expect(paths.last()).toHaveValue('map:/b')
  await page.keyboard.press('Control+z')
  await expect(paths.last()).toHaveValue('')
  await button('Raw text').click()
  const raw = tools.getByRole('textbox', { name: 'Raw text' })
  await expect(raw).toHaveValue('map:/a  #note\n#map:/b\n')
  await raw.fill('other:/c\n#other:/d\n')
  await button('Cancel').click()
  await expect(paths.first()).toHaveValue('map:/a')
  await button('Raw text').click()
  await raw.fill('other:/c\n#other:/d\n')
  await button('Apply').click()
  await expect(paths.first()).toHaveValue('other:/c')
  await project.picture(page, '1-dirty')
  await button('Save file').click()
  await expect(button('Save file')).toBeDisabled()
  await expect.poll(() => readFileSync(file, 'utf8')).toBe('other:/c\r\n#other:/d\r\n')
  await paths.first().fill('map:/discard')
  await paths.first().press('Enter')
  await button('Revert').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Revert', exact: true }).click()
  await expect(paths.first()).toHaveValue('other:/c')
  expect(errors).toEqual([])
})
