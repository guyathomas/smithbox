import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the layout of an icon sheet, from its cells to the saved binder. The files are made by
// crates/ed-texture/tests/ui.rs
const project = editorProject({
  name: 'visual-texture-layout',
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

test('from the cells of a sheet to its saved layout', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const viewer = project.panel(page, 'viewer')
  const layout = project.panel(page, 'layout')

  await files.getByRole('combobox', { name: /^Category/ }).click()
  await page.getByRole('option', { name: 'Menu', exact: true }).click()
  await files.getByRole('textbox').fill('01_common')
  await project.row(page, 'files', '/menu/hi/01_common').click()
  await project.row(page, 'textures', 'SB_Icons_00').click()
  await page.getByRole('tab', { name: 'Layout' }).click()
  await expect(layout.getByText('7 cells, sheet 512 x 256')).toBeVisible()
  await expect(layout.getByText(/^1 cells aren't in the low sheet: MENU_ItemIcon_00007/)).toBeVisible()
  await project.picture(page, '1-cells')

  // Dragged on the picture, and back with the shortcut
  const canvas = viewer.locator('canvas')
  const box = (await canvas.boundingBox())!
  const to = (x: number, y: number) => [box.x + x, box.y + y] as const
  await page.mouse.click(...to(100, 30))
  const name = layout.getByRole('textbox', { name: 'Name', exact: true })
  const y = layout.getByRole('textbox', { name: 'Y', exact: true })
  await expect(name).toHaveValue('MENU_ItemIcon_00002.png')
  await page.mouse.move(...to(100, 30))
  await page.mouse.down()
  await page.mouse.move(...to(100, 60))
  await page.mouse.move(...to(100, 94))
  await project.picture(page, '2-dragging')
  await page.mouse.up()
  await expect(y).toHaveValue('64')
  await expect(layout.getByText(/^Unsaved changes/)).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(y).toHaveValue('0')
  await page.keyboard.press('Shift+ArrowDown')
  await expect(y).toHaveValue('10')
  await page.keyboard.press('Control+z')
  await expect(y).toHaveValue('0')

  // A cell of one's own, from an image
  await layout.getByRole('button', { name: 'Draw mode' }).click()
  await page.mouse.move(...to(64, 128))
  await page.mouse.down()
  await page.mouse.move(...to(100, 160))
  await page.mouse.move(...to(128, 192))
  await page.mouse.up()
  await expect(name).toHaveValue('MENU_ItemIcon_00008.png')
  await layout.getByRole('button', { name: 'Draw mode' }).click()
  await pick(page, join(project.folder(), 'images/big.png'))
  await layout.getByRole('button', { name: 'Replace Cell Image' }).click()
  await expect(viewer.getByRole('status')).toBeVisible()
  await project.picture(page, '3-replaced')

  await layout.getByRole('button', { name: 'Add Missing Cells to Low Sheet' }).click()
  await expect(layout.getByText('Every cell of this sheet is in the low sheet.')).toBeVisible()
  await project.picture(page, '4-low')

  const saved = ['hi', 'low'].flatMap((folder) =>
    ['tpf', 'sblytbnd'].map((kind) => project.path(`menu/${folder}/01_common.${kind}.dcx`)),
  )
  const old = saved.map((path) => readFileSync(path))
  await page.keyboard.press('Control+s')
  await expect.poll(() => saved.every((path, index) => !readFileSync(path).equals(old[index]!))).toBe(true)
  await expect(layout.getByText(/^Unsaved changes/)).toBeHidden()
  await project.picture(page, '5-saved')
  expect(problems).toEqual([])
})
