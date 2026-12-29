import { copyFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'script-cutscene-viewport',
  editor: 'cutscene',
  files: '../../crates/ed-cutscene/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableCutsceneEditor: true },
})

test.beforeAll(() => {
  // The same generated standalone character as the Rust lease test.
  const chr = project.path('chr')
  mkdirSync(chr, { recursive: true })
  copyFileSync(
    join(import.meta.dirname, '../../crates/ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx'),
    join(chr, 'c0000.chrbnd.dcx'),
  )
})

test('frames an actor and authors a key from the free camera at the playhead', async ({ page }) => {
  test.setTimeout(600_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1900, height: 1040 })
  await project.open(page)
  const view = project.panel(page, 'viewport')
  const timeline = project.panel(page, 'timeline')
  const properties = project.panel(page, 'properties')
  const quick = (name: string) => view.getByRole('button', { name, exact: true })
  const property = (name: string) => properties.getByRole('button', { name, exact: true })
  const toggle = async (name: string, on: boolean) => {
    const control = quick(name)
    await expect(control).toBeVisible({ timeout: 120_000 })
    if ((await control.getAttribute('aria-pressed')) !== String(on)) await control.click()
    await expect(control).toHaveAttribute('aria-pressed', String(on))
  }

  await project.row(page, 'list', 's10_00_0010').click()
  await expect(properties.getByText('cut0010 (28 frames)')).toBeVisible()
  await expect(view.locator('canvas').first()).toBeVisible({ timeout: 120_000 })
  await toggle('Map', false)
  await expect(quick('Map Assets')).toBeDisabled()
  await expect(quick('Map Characters')).toBeDisabled()
  await toggle('Map', true)
  await expect(quick('Map Assets')).toBeEnabled()
  await toggle('Map', false)
  await toggle('Actor Models', true)
  await expect(properties.getByText('Loaded', { exact: true }).first()).toBeVisible({ timeout: 120_000 })
  // The actor enters the shot two frames into this cut.
  await toggle('Look Through Camera', false)
  const forward = timeline.getByRole('button', { name: 'Go forward one frame.' })
  for (let step = 1; step <= 4; step++) {
    await forward.click()
    await expect(timeline.getByRole('slider')).toHaveValue(String(step))
  }
  const frame = quick('Frame all')
  await expect(frame).toBeEnabled()
  await frame.click()
  await project.picture(page, '1-actor')
  await timeline.getByRole('button', { name: 'Go back to the first frame of the cut.' }).click()
  await expect(timeline.getByRole('slider')).toHaveValue('0')

  await toggle('Look Through Camera', true)
  await expect(frame).toBeDisabled()
  await properties.getByRole('button', { name: 'first' }).click()
  await property('Convert to Keys (every N frames)').click()
  await expect(properties.getByText('3 keys')).toBeVisible()
  const key = property('Key From View')
  await expect(key).toBeDisabled()
  await timeline.getByRole('button', { name: 'Go forward one frame.' }).click()
  await expect(timeline.getByRole('slider')).toHaveValue('1')
  await toggle('Look Through Camera', false)
  await expect(key).toBeEnabled({ timeout: 120_000 })
  await key.click()
  await expect(properties.getByText('4 keys')).toBeVisible()
  await expect(properties.getByText('Key at frame 1', { exact: true })).toBeVisible()
  await property('Rotate').click()
  await expect(property('Rotate')).toHaveAttribute('aria-pressed', 'true')
  await property('Translate').click()
  await expect(property('Translate')).toHaveAttribute('aria-pressed', 'true')
  await project.picture(page, '2-camera-key')
  // Deselect applies throughout the editor, even with focus on a
  // properties button. The camera event survives the first Escape.
  await page.keyboard.press('Escape')
  await expect(properties.getByText('Key at frame 1', { exact: true })).toBeHidden()
  await expect(properties.getByText('4 keys')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(properties.getByText('3 keys')).toBeVisible()
  expect(errors).toEqual([])
})
