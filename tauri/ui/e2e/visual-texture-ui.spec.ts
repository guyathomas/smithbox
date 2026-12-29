import { existsSync, mkdirSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the Texture Editor, from the project to the saved icons. The files are made by
// crates/ed-texture/tests/ui.rs
const project = editorProject({
  name: 'visual-texture-ui',
  editor: 'texture',
  files: '../../crates/ed-texture/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableTextureViewer: true },
})

/** What the next dialog of the system gives. */
async function pick(page: Page, path: string) {
  const args = [{ kind: 'Paths', paths: [path] }]
  const data = { name: 'test/answer-dialogs', project: null, args }
  expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
}

test('from a project to the saved textures', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const tpfs = project.panel(page, 'tpfs')
  const textures = project.panel(page, 'textures')
  const viewer = project.panel(page, 'viewer')
  const tools = page.locator('[data-panel^="texture/tools"]')

  // The icons are of the game, and there is no copy of them in the project yet
  await files.getByRole('combobox', { name: /^Category/ }).click()
  await page.getByRole('option', { name: 'Menu', exact: true }).click()
  await files.getByRole('textbox').fill('02_title')
  await project.row(page, 'files', '/menu/hi/02_title').click()
  await expect(project.row(page, 'tpfs', '02_title')).toHaveAttribute('aria-selected', 'true')
  await project.row(page, 'textures', 'SB_Icons_00').click()
  await expect(viewer.getByText(/512 x 256/)).toBeVisible()
  const canvas = viewer.locator('canvas')
  await expect(canvas).toHaveAttribute('width', '512')
  await project.picture(page, '1-viewer')

  // Zoom with the wheel and the platform modifier.
  await canvas.hover({ position: { x: 200, y: 100 } })
  await page.keyboard.down('ControlOrMeta')
  for (let i = 0; i < 5; i++) await page.mouse.wheel(0, -100)
  await page.keyboard.up('ControlOrMeta')
  await expect(viewer.getByText('150%')).toBeVisible()
  await project.picture(page, '2-zoom')

  // An image of one's own in place of the other
  await project.row(page, 'textures', 'SB_Icons_01').click()
  await expect(viewer.getByText(/^\s*8 x 4/)).toBeVisible()
  await pick(page, join(project.folder(), 'images/big.png'))
  await textures.getByRole('button', { name: /^Replace/ }).click()
  await expect(project.row(page, 'tpfs', '02_title')).toContainText('*')
  await expect(project.row(page, 'files', '/menu/hi/02_title')).toContainText('*')
  await project.picture(page, '3-replaced')

  await textures.getByRole('button', { name: /^Duplicate/ }).click()
  await expect(textures.getByRole('option')).toHaveCount(3)
  await page.keyboard.press('Control+z')
  await expect(textures.getByRole('option')).toHaveCount(2)

  // Files to work on elsewhere
  await tools.getByRole('tab', { name: 'Export' }).click()
  const out = join(project.folder(), 'out')
  mkdirSync(out)
  await tools.getByRole('textbox', { name: 'Export Folder' }).fill(out)
  await tools.getByRole('textbox', { name: 'Export Folder' }).press('Tab')
  await tools.getByRole('combobox').click()
  await page.getByRole('option', { name: 'PNG' }).click()
  await tools.getByRole('button', { name: 'Export Texture' }).click()
  await expect.poll(() => readdirSync(out, { recursive: true }).join()).toContain('.png')
  await project.picture(page, '4-export')

  const saved = project.path('menu/hi/02_title.tpf.dcx')
  expect(existsSync(saved)).toBe(false)
  await textures.getByRole('option').first().click()
  await page.keyboard.press('Control+s')
  await expect.poll(() => existsSync(saved)).toBe(true)
  await expect(project.row(page, 'files', '/menu/hi/02_title')).not.toContainText('*')
  await expect(project.row(page, 'tpfs', '02_title')).not.toContainText('*')
  // It is the project's now, and not as the game has it
  await expect(tpfs.locator('[data-vanilla="Modified"]')).toBeVisible()
  await project.picture(page, '5-saved')
  expect(problems).toEqual([])
})
