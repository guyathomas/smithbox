/** A movie of the Texture Editor: an instance dragged on the stage, undo, its properties, a substitute, and an item icon. */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-texture-gfx-ui',
  editor: 'texture',
  files: '../../crates/ed-texture/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableTextureViewer: true },
})

test('a movie is looked at, edited and saved', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const tree = project.panel(page, 'tpfs').getByRole('tree')
  const images = project.panel(page, 'textures')
  const viewer = project.panel(page, 'viewer')
  const element = project.panel(page, 'properties')

  await files.getByRole('combobox', { name: /^Mode/ }).click()
  await page.getByRole('option', { name: 'GFX' }).click()
  await expect(viewer.getByText('Select a movie in the Container List.')).toBeVisible()
  await files.getByText('/menu/01_000_fe.gfx').click()
  await expect(tree.getByRole('treeitem')).toHaveCount(3)
  await expect(images.getByRole('button', { name: /MENU_Glow\.tga.*not found/ })).toBeVisible()
  await expect(images.getByRole('button', { name: /^MENU_ItemIcon_00001\.tga$/ })).toBeVisible()
  const stage = viewer.getByRole('application')
  await expect(stage).toHaveAccessibleName('Stage')
  await project.picture(page, '1-movie')

  // The stage is 640 x 360 and fits the panel
  const box = (await stage.boundingBox())!
  const zoom = Math.min(box.width / 640, box.height / 360) * 0.95
  const to = (x: number, y: number) =>
    [box.x + box.width / 2 + (x - 320) * zoom, box.y + box.height / 2 + (y - 180) * zoom] as const
  await page.mouse.click(...to(150, 110))
  await expect(stage).toHaveAccessibleName('Stage: Window/Icon')
  await expect(tree.getByRole('treeitem', { name: /Icon/, selected: true })).toBeVisible()
  const x = element.getByRole('textbox', { name: 'X', exact: true })
  await expect(x).toHaveValue('20')
  await page.mouse.move(...to(150, 110))
  await page.mouse.down()
  await page.mouse.move(...to(170, 130))
  await page.mouse.move(...to(190, 150))
  await project.picture(page, '2-dragging')
  await page.mouse.up()
  await expect(x).not.toHaveValue('20')
  await expect(files.getByText('/menu/01_000_fe.gfx *')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(x).toHaveValue('20')
  await page.keyboard.press('Shift+ArrowRight')
  await expect(x).toHaveValue('30')

  // An image for one that isn't found

  const tools = page.locator('[data-panel^="texture/tools"]')
  await tools.getByRole('button', { name: 'Scaleform Configuration' }).click()
  await tools.getByRole('textbox', { name: 'Placeholder' }).fill('MENU_Glow')
  await tools.getByRole('textbox', { name: 'Shown as' }).fill('MENU_ItemIcon_00002')
  await expect(tools.getByText(/^Found: MENU_ItemIcon_00002/)).toBeVisible()
  await tools.getByRole('button', { name: 'Set', exact: true }).click()
  await expect(images.getByRole('button', { name: /^MENU_Glow\.tga$/ })).toBeVisible()
  await project.picture(page, '3-substitute')

  // The text is a definition, which can be edited too
  await page.mouse.click(...to(300, 95))
  await expect(stage).toHaveAccessibleName('Stage: Window/Caption')
  const text = element.getByRole('textbox', { name: 'Initial text' })
  await text.fill('New items')
  await element.getByRole('textbox', { name: 'Font height' }).click()
  await expect(text).toHaveValue('New items')
  await page.keyboard.press('Control+s')
  await expect(files.getByText('/menu/01_000_fe.gfx *')).toHaveCount(0)
  expect(readFileSync(project.path('menu/01_000_fe.gfx')).includes('New items')).toBe(true)
  const config = join(project.folder(), 'project/.smithbox/Project/Scaleform Configuration.json')
  expect(readFileSync(config, 'utf8')).toContain('MENU_ItemIcon_00002')
  expect(problems).toEqual([])
})
