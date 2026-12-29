import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'project-merge',
  editor: 'project',
  files: '../../crates/ed-param/tests/fixtures/upgrader/project',
  game: 8,
  enables: { EnableParamEditor: true },
})

test('review competing files, publish a new mod and keep both sources', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  const first = join(project.folder(), 'first')
  const second = join(project.folder(), 'second')
  const result = join(project.folder(), 'result')
  for (const folder of [first, second]) mkdirSync(join(folder, 'map'), { recursive: true })
  writeFileSync(join(first, 'map/both.bin'), 'first')
  writeFileSync(join(second, 'map/both.bin'), 'second')
  writeFileSync(join(first, 'map/one.bin'), 'one')
  writeFileSync(join(second, 'map/two.bin'), 'two')
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const tools = page.locator('[data-panel^="project/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const set = async (name: string, value: string) => {
    const field = tools.getByRole('textbox', { name, exact: true })
    await field.fill(value)
    await field.press('Tab')
    await expect(field).toHaveValue(value)
  }

  await expect(page.locator('[data-rail=param]')).toBeVisible({ timeout: 120_000 })
  await expect(tools).toBeVisible({ timeout: 30_000 })
  await set('Mod folder 1', first)
  await set('Mod folder 2', second)
  await button('Analyze Mod Folders').click()
  const later = button('Use later · 1')
  await expect(later).toBeVisible({ timeout: 30_000 })
  await expect(tools.getByText('map/both.bin', { exact: true }).first()).toBeVisible()
  const build = button('Build Merged Mod')
  await expect(build).toBeDisabled()
  expect(existsSync(result)).toBe(false)
  await project.picture(page, 'conflict')
  await later.click()
  // Resolving a conflict refreshes the plan and its suggested output folder.
  await expect(build).toBeEnabled({ timeout: 30_000 })
  await set('Output Folder', result)
  await expect(build).toBeEnabled()
  await build.click()
  await expect(tools.getByText(`Wrote the merged mod to: ${result}`)).toBeVisible({ timeout: 30_000 })
  await project.picture(page, 'output')
  const read = (folder: string, name: string) => readFileSync(join(folder, name), 'utf8')
  expect(read(result, 'map/both.bin')).toBe('second')
  expect(read(result, 'map/one.bin')).toBe('one')
  expect(read(result, 'map/two.bin')).toBe('two')
  const report = read(result, 'SMITHBOX_MERGE_REPORT.txt')
  expect(report).toContain('both.bin')
  expect(report).toContain('UseLater')
  expect(read(first, 'map/both.bin')).toBe('first')
  expect(read(second, 'map/both.bin')).toBe('second')
  expect(read(first, 'map/one.bin')).toBe('one')
  expect(read(second, 'map/two.bin')).toBe('two')
  expect(existsSync(join(first, 'map/two.bin'))).toBe(false)
  expect(existsSync(join(second, 'map/one.bin'))).toBe(false)
  expect(problems).toEqual([])
})
