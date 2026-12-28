import { copyFileSync, mkdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { test, expect, type Page, type Locator } from '@playwright/test'
import { editorProject } from './editor-project'
import { gparamProject } from './gparam'

function projectFor(editor: string, setting: string, game = 8) {
  return editorProject({
    name: editor + '-file-checks',
    editor,
    files: '../../crates/ed-' + editor + '/tests/fixtures/ui_project',
    game,
    enables: { [setting]: true },
  })
}

async function openChecks(page: Page, editor: string, title: string) {
  const tools = page.locator('[data-panel^="' + editor + '/tools"]')
  const dropdown = tools.getByRole('combobox', { name: 'The tool to show. Tools are grouped by category.' })
  const button = tools.getByRole('button', { name: title, exact: true })
  await expect(dropdown.or(button)).toBeVisible({ timeout: 60_000 })
  if (await dropdown.isVisible()) {
    await dropdown.click()
    await page.getByRole('option', { name: title }).click()
  } else {
    await button.click()
  }
  await expect(tools.getByText(/Live game reload is unavailable/)).toBeVisible()
  return tools
}

async function check(tools: Locator, name: string, file: RegExp) {
  await tools.getByRole('button', { name, exact: true }).click()
  const report = tools.getByRole('status').filter({ hasText: name })
  await expect(report).toContainText(/Files [1-9]\d* · Errors 0/, { timeout: 30_000 })
  await expect(tools.locator('.file').filter({ hasText: file }).first()).toContainText(/[1-9]\d* bytes/)
}

test.describe('Text file checks', () => {
  const project = projectFor('text', 'EnableTextEditor', 5)
  test('checks unsaved text and reads the original without replacing the edit', async ({ page }) => {
    test.setTimeout(180_000)
    await project.open(page)
    await project.row(page, 'containers', 'Item').click()
    await project.row(page, 'files', 'Weapons').click()
    await project.row(page, 'entries', 'Dagger').click()
    const contents = project.panel(page, 'contents')
    const title = contents.getByRole('textbox', { name: 'Title' })
    await title.fill('Edited dagger')
    await contents.getByRole('textbox', { name: 'Summary' }).click()
    await expect(project.row(page, 'files', 'Weapons*')).toBeVisible()
    const tools = await openChecks(page, 'text', 'FMG file checks')
    await check(tools, 'Check selection', /item/i)
    await expect(tools.getByText('Unsaved', { exact: true })).toBeVisible()
    await expect(tools.getByText(/IDs \d+ to \d+/)).toBeVisible()
    await check(tools, 'Check container', /item/i)
    await check(tools, 'Check original', /item/i)
    await expect(tools.getByText('Unsaved', { exact: true })).toHaveCount(0)
    await expect(title).toHaveValue('Edited dagger')
    await expect(project.row(page, 'files', 'Weapons*')).toBeVisible()
  })
})

test.describe('GPARAM file checks', () => {
  const project = gparamProject('gparam-file-checks')
  test('checks the selected draw parameters', async ({ page }) => {
    test.setTimeout(180_000)
    await project.open(page)
    await project.row(page, 'files', 'm11_00_0000').click()
    const tools = await openChecks(page, 'gparam', 'GPARAM file checks')
    await check(tools, 'Check selection', /m11_00_0000/)
  })
})

test.describe('Material file checks', () => {
  const project = projectFor('material', 'EnableMaterialEditor')
  test('checks both project and game MATBIN files', async ({ page }) => {
    test.setTimeout(180_000)
    await project.open(page)
    await page.getByRole('tab', { name: 'MATBIN' }).click()
    await project.row(page, 'containers', 'allmaterial').first().click()
    await project.row(page, 'files', 'M[AMSN]_Rock').click()
    const tools = await openChecks(page, 'material', 'Material file checks')
    await check(tools, 'Check selection', /Rock/i)
    await check(tools, 'Check original', /Rock/i)
  })
})

test.describe('Effect file checks', () => {
  const project = projectFor('fx', 'EnableFxEditor')
  test('checks an effect used by two binders', async ({ page }) => {
    test.setTimeout(180_000)
    await project.open(page)
    await project.row(page, 'effects', 'f000000300').click()
    const tools = await openChecks(page, 'fx', 'Effect file checks')
    await check(tools, 'Check selection', /300/)
  })
})

test.describe('Scaleform file checks', () => {
  const project = projectFor('texture', 'EnableTextureViewer')
  test('checks a project movie without rewriting it', async ({ page }) => {
    test.setTimeout(180_000)
    const file = 'menu/01_000_fe.gfx'
    mkdirSync(project.path('menu'), { recursive: true })
    copyFileSync(join(project.folder(), 'game', file), project.path(file))
    const bytes = readFileSync(project.path(file))
    await project.open(page)
    const files = project.panel(page, 'files')
    await files.getByRole('combobox', { name: /^Mode/ }).click()
    await page.getByRole('option', { name: 'GFX' }).click()
    await files.getByText('/' + file).click()
    await expect(project.panel(page, 'tpfs').getByRole('treeitem')).toHaveCount(3)
    const tools = await openChecks(page, 'texture', 'Scaleform file checks')
    await check(tools, 'Check selection', /01_000_fe/)
    expect(readFileSync(project.path(file)).equals(bytes)).toBe(true)
  })
})
