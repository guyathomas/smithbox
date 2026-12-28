import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the Cutscene Editor, from the project to the saved file. The files are made by
// crates/ed-cutscene/tests/ui.rs
const project = editorProject({
  name: 'script-cutscene-ui',
  editor: 'cutscene',
  files: '../../crates/ed-cutscene/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableCutsceneEditor: true },
})

test('from a project to the saved cutscene', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const list = project.panel(page, 'list')
  const timeline = project.panel(page, 'timeline')
  const properties = project.panel(page, 'properties')
  const tools = page.locator('[data-panel^="cutscene/tools"]')
  const button = (name: string) => properties.getByRole('button', { name, exact: true })

  await project.row(page, 'list', 's10_00_0010').click()
  await expect(project.row(page, 'list', 'cut0010')).toBeVisible()
  await expect(properties.getByText('cut0010 (28 frames)')).toBeVisible()
  await expect(timeline.getByText(/^0 \/ 27/)).toBeVisible()
  await project.picture(page, '1-cut')

  // It plays and stops
  await timeline.getByRole('button', { name: 'Loop' }).click()
  await timeline.getByRole('button', { name: 'Play', exact: true }).click()
  await expect(timeline.getByRole('slider')).toHaveValue('27')
  await timeline.getByRole('button', { name: 'Go back to the first frame of the cut.' }).click()
  await expect(timeline.getByRole('slider')).toHaveValue('0')

  // A camera with keys
  await properties.getByRole('button', { name: 'first' }).click()
  await expect(properties.getByText('Camera Clip', { exact: true })).toBeVisible()
  await button('Convert to Keys (every N frames)').click()
  await expect(properties.getByText('3 keys')).toBeVisible()
  await properties.getByRole('button', { name: '15', exact: true }).click()
  await expect(timeline.getByRole('slider')).toHaveValue('15')
  await expect(properties.getByText('Key at frame 15')).toBeVisible()
  const fov = properties.getByRole('textbox', { name: 'FOV (°)' })
  await fov.fill('60')
  await fov.press('Tab')
  await expect(timeline.getByText(/first.*60/)).toBeVisible()
  await expect(properties.getByText(/^Unsaved changes/).first()).toBeVisible()
  await project.picture(page, '2-camera')

  // Back to the cut, with one step for the key and one for the event
  // Focus without moving the playhead. Docking the viewport can change the timeline width.
  await timeline.getByRole('application').focus()
  await page.keyboard.press('Escape')
  await expect(properties.getByText('Key at frame 15')).toBeHidden()
  await expect(properties.getByText('Camera Clip', { exact: true })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(properties.getByText('cut0010 (28 frames)')).toBeVisible()

  // A subtitle at the playhead
  await timeline.getByRole('button', { name: 'Add Event' }).click()
  await page.getByRole('option', { name: 'Subtitle' }).click()
  await expect(properties.getByText('Subtitle (27)')).toBeVisible()
  await project.picture(page, '3-event')
  await page.keyboard.press('Control+z')

  // The cut somewhere else
  await tools.getByRole('button', { name: 'Cut Placement' }).click()
  const x = tools.getByRole('textbox', { name: 'Position X' })
  await expect(x).toHaveValue('-17402.268')
  await x.fill('-17000')
  await x.press('Tab')
  await tools.getByRole('button', { name: 'Apply' }).click()
  await expect(tools.getByText(/^c0000_0000 starts at \(-17000,/)).toBeVisible()
  await project.picture(page, '4-placement')

  // Another actor
  await tools.getByRole('button', { name: 'Actors' }).click()
  await tools.getByRole('radio', { name: 'Character only' }).click()
  await tools.getByRole('combobox', { name: /^Character/ }).click()
  await page.keyboard.type('c2041')
  await page.getByRole('option', { name: /c2041/ }).click()
  await expect(tools.getByRole('combobox', { name: /a000_/ })).toBeVisible()
  await tools.getByRole('button', { name: 'Add Actor', exact: true }).click()
  await expect(tools.getByRole('button', { name: /^Remove c2041/ })).toBeVisible()
  await project.picture(page, '5-actor')

  await page.keyboard.press('Control+s')
  // The small files of the test aren't ones that the game would play
  await page.getByRole('button', { name: 'Save Anyway' }).click()
  await expect.poll(() => existsSync(project.path('cutscene/s10_00_0010.cutscenebnd.dcx'))).toBe(true)
  // The mark goes with the next save, as the cutscene may have changed since the first
  await page.keyboard.press('Control+s')
  await expect(project.row(page, 'list', 's10_00_0010')).not.toContainText('*')
  expect(problems).toEqual([])
})
