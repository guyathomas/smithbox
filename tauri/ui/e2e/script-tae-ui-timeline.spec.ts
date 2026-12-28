import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user from an animation through its events, with the timeline and the properties. The files are those of
// crates/ed-tae/tests/fixtures/tae_data/er.json, written by tests/ui.rs
const project = editorProject({
  name: 'script-tae-ui-timeline',
  editor: 'tae',
  files: '../../crates/ed-tae/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableTimeActEditor: true },
})

test('the events of an animation', async ({ page }) => {
  test.setTimeout(600_000)
  await page.setViewportSize({ width: 1700, height: 900 })
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const row = (list: string, text: string) => project.row(page, list, text)
  const menu = (name: string | RegExp) => page.getByRole('menuitem', { name })
  const properties = project.panel(page, 'properties')
  const field = (name: string) => properties.getByRole('textbox', { name })
  const graph = page.getByRole('application', { name: 'Event Graph' })

  await row('sources', 'c3000').click({ timeout: 30_000 })
  await row('time-acts', 'a001').click()
  await row('animations', 'a001_003000').click()
  await expect(graph).toBeVisible()
  const fit = page.getByRole('button', { name: 'Zoom to fit the whole' })
  await fit.click()

  /** Where a frame is once all of them are shown. */
  const place = async (frame: number, row: number) => {
    const { x, y, width } = (await graph.boundingBox())!
    const [left, frames] = [196 + 6, 144]
    return [x + left + ((frame + 12) * (width - left - 14)) / frames, y + 24 + (row + 0.5) * 21] as const
  }
  const click = async (frame: number, row: number, options?: Parameters<typeof page.mouse.click>[2]) =>
    page.mouse.click(...(await place(frame, row)), options)

  // One event, and its end in frames
  await click(45, 0)
  await expect(field('Start Time')).toHaveValue('1 (30f)')
  await project.picture(page, '1-event')
  await field('End Time').fill('60f')
  await field('End Time').press('Enter')
  await expect(field('End Time')).toHaveValue('2 (60f)')
  await page.keyboard.press('Control+z')
  await expect(field('End Time')).toHaveValue('3 (90f)')

  // It is dragged, and moved with the arrows
  await page.mouse.move(...(await place(45, 0)))
  await page.mouse.down()
  await page.mouse.move(...(await place(55, 0)), { steps: 5 })
  await page.mouse.up()
  await expect(field('Start Time')).not.toHaveValue('1 (30f)')
  const dragged = await field('Start Time').inputValue()
  await page.keyboard.press('ArrowLeft')
  await expect(field('Start Time')).not.toHaveValue(dragged)
  await page.keyboard.press('Control+z')
  await page.keyboard.press('Control+z')
  await expect(field('Start Time')).toHaveValue('1 (30f)')

  // Two of a type are edited together
  await click(10, 1)
  await page.keyboard.down('ControlOrMeta')
  await click(45, 2)
  await page.keyboard.up('ControlOrMeta')
  await expect(properties).toContainText('2 events of the same type')
  await project.picture(page, '2-two-events')

  // Added where the right click was, copied and pasted where the playhead is
  await click(100, 6, { button: 'right' })
  await expect(page.getByPlaceholder('Filter...')).toBeFocused()
  await project.picture(page, '3-add')
  await page.keyboard.type('] blend')
  await expect(page.getByRole('option', { name: '[16] Blend' })).toHaveCount(1)
  await page.keyboard.press('Enter')
  await expect(field('Start Time')).toHaveValue(/\((9|10)\df\)/)
  await graph.focus()
  await page.keyboard.press('Control+c')
  await page.keyboard.press('Home')
  await page.keyboard.press('Control+v')
  await expect(field('Start Time')).toHaveValue('0 (0f)')
  await page.keyboard.press('Delete')
  await expect(properties).toContainText('No event is selected.')

  // The tracks
  const { x, y } = (await graph.boundingBox())!
  await page.mouse.click(x + 60, y + 24 + 1.5 * 21, { button: 'right' })
  await project.picture(page, '4-track-menu')
  await menu('Show only this type').click()
  const all = page.getByRole('button', { name: 'Only [5] shown: show all' })
  await expect(all).toBeVisible()
  await project.picture(page, '5-only')
  await all.click()
  await expect(all).toHaveCount(0)

  // To another animation with the same event
  await click(10, 1)
  await properties.getByRole('button', { name: 'Identical Events' }).click()
  await expect(properties).toContainText('8 identical event(s) in 6 animation(s).')
  await project.picture(page, '6-identical')
  await properties.getByRole('button', { name: 'a002_003000' }).first().click()
  await expect(row('animations', 'a002_003000')).toHaveAttribute('aria-selected', 'true')
  await expect(field('Start Time')).toBeVisible()

  // The events of an imported animation can only be edited where they are
  await row('sources', 'c0000').click()
  await row('time-acts', 'a033').click()
  await row('animations', 'a033_003002').click()
  await expect(page.getByText('Read-only: events imported from')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Add Event' })).toBeDisabled()
  await project.picture(page, '7-imported')
  await graph.click({ button: 'right', position: { x: 400, y: 100 } })
  await menu(/^Go to Source Animation/).click()
  await expect(row('animations', 'a033_003000')).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('button', { name: 'Add Event' })).toBeEnabled()
  expect(problems).toEqual([])
})
