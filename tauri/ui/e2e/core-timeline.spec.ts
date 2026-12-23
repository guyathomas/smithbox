import { expect, test, type Page } from '@playwright/test'

/** One of the three timelines of the page, by the pixels of UI scale 1. */
async function timeline(page: Page, name: string, look: { gutter: number; first: number; frame: number; row: number }) {
  const element = page.getByRole('application', { name })
  await element.scrollIntoViewIfNeeded()
  const { x, y } = (await element.boundingBox())!
  /** `row` -1 is the ruler. */
  const place = (frame: number, row: number): [number, number] => [
    x + look.gutter + 6 + (frame - look.first) * look.frame,
    row < 0 ? y + 12 : y + 24 + (row + 0.5) * look.row,
  ]
  return {
    element,
    move: (frame: number, row: number) => page.mouse.move(...place(frame, row), { steps: 4 }),
    async drag(from: [number, number], to: [number, number]) {
      await page.mouse.move(...place(...from))
      await page.mouse.down()
      await page.mouse.move(...place(...to), { steps: 6 })
      await page.mouse.up()
    },
    click: (frame: number, row: number) => page.mouse.click(...place(frame, row)),
    /** What the tooltip says there. */
    async expectAt(frame: number, row: number, text: string | RegExp) {
      await page.mouse.move(0, 0)
      await page.mouse.move(...place(frame, row))
      await expect(page.getByRole('tooltip')).toContainText(text)
    },
  }
}

async function open(page: Page) {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1200, height: 1300 })
  await page.goto('/timeline.html')
  await expect(page.getByRole('application')).toHaveCount(3)
  return { problems, said: page.locator('header output') }
}

test('events are dragged as in the Time Act Editor, and undone', async ({ page }) => {
  const { problems, said } = await open(page)
  const acts = await timeline(page, 'Time Act Events', { gutter: 196, first: -14, frame: 10, row: 21 })
  await acts.expectAt(30, 0, 'JumpTable')
  // The one at 52.4 stays beside the frames
  await acts.drag([55, 2], [58, 2])
  await expect(said).toHaveText('Time Act 3000: {"kind":"move","id":5,"by":3,"copy":false}')
  await acts.expectAt(61, 2, 'AttackBehavior')
  // Its end, taken from beside it
  await acts.drag([61.7, 2], [51, 2])
  await expect(said).toContainText('{"kind":"end","id":5,"by":-11}')
  await page.getByRole('button', { name: 'Undo' }).first().click()
  await page.getByRole('button', { name: 'Undo' }).first().click()
  await acts.expectAt(53, 2, 'AttackBehavior')

  // A held arrow key moves what is selected once
  await acts.click(55, 2)
  for (let at = 0; at < 3; at++) await page.keyboard.down('ArrowRight')
  await page.keyboard.up('ArrowRight')
  await expect(said).toContainText('{"kind":"move","id":5,"by":3,"copy":false}')

  // Escape takes back what Rust has shown already
  await acts.move(61, 2)
  await page.mouse.down()
  await acts.move(30, 2)
  await page.keyboard.press('Escape')
  await page.mouse.up()
  await acts.expectAt(61, 2, 'AttackBehavior')
  await expect(said).toContainText('"by":3')

  // Two starts: each stops by itself, the first at -14
  await acts.click(5, 0)
  await page.keyboard.down('Shift')
  await acts.click(28, 0)
  await page.keyboard.up('Shift')
  await acts.drag([20, 0], [-8, 0])
  await expect(said).toContainText('{"kind":"start","id":2,"by":-28}')
  await acts.expectAt(-13.5, 0, 'JumpTable')
  await acts.expectAt(-7.5, 1, 'JumpTable')
  expect(problems).toEqual([])
})

test('keys are moved, copied and scaled as in the Animation Editor', async ({ page }) => {
  const { problems, said } = await open(page)
  const box = (await page.getByRole('application', { name: 'Animation' }).boundingBox())!
  const frame = (box.width - 126 - 12) / 180
  const keys = await timeline(page, 'Animation', { gutter: 126, first: 0, frame, row: 18 })
  // The second key of the pelvis, at frame 36, in the row of all keys too
  await keys.expectAt(36, 3, 'Pelvis at frame 36')
  await keys.drag([36, 3], [30, 3])
  await expect(said).toHaveText('a000_003000: {"kind":"move","id":"3/36","by":-6,"copy":false}')
  await keys.expectAt(30, 3, 'Pelvis at frame 30')
  await keys.expectAt(30, 1, '2 keys at frame 30')

  await page.keyboard.down('Alt')
  await keys.drag([30, 3], [50, 3])
  await page.keyboard.up('Alt')
  await expect(said).toContainText('{"kind":"move","id":"3/30","by":20,"copy":true}')
  await keys.expectAt(50, 3, 'Pelvis at frame 50')
  await keys.expectAt(30, 3, 'Pelvis at frame 30')

  // All of them on one frame: Rust refuses, and they are back
  await keys.drag([60, 2], [4, 6.9])
  await page.keyboard.down('Shift')
  await keys.drag([50, 3], [0.2, 3])
  await page.keyboard.up('Shift')
  await expect(said).toHaveText(/would land on the same frame; the change was not applied/)
  await keys.expectAt(50, 3, 'Pelvis at frame 50')
  expect(problems).toEqual([])
})

test('the end of a cut and its tree, as in the Cutscene Editor', async ({ page }) => {
  const { problems, said } = await open(page)
  const box = (await page.getByRole('application', { name: 'Cutscene' }).boundingBox())!
  const inside = await page.getByRole('application', { name: 'Cutscene' }).evaluate((element) => {
    return [...element.querySelectorAll('div')].find((div) => getComputedStyle(div).overflowY === 'auto')!.clientWidth
  })
  const frame = (inside - 238 - 12) / 421
  const cut = await timeline(page, 'Cutscene', { gutter: 238, first: 0, frame, row: 21 })
  await cut.expectAt(80, 7, 'Frames 45 - 120')
  await cut.drag([120, 7], [100, 7])
  await expect(said).toContainText('{"kind":"end","id":7,"by":-20}')
  await cut.expectAt(80, 7, 'Frames 45 - 100')
  // Another one is picked and dragged at once, whatever the modifiers: only one can be selected
  await cut.click(100, 3)
  await page.keyboard.down('Shift')
  await cut.drag([60, 7], [70, 7])
  await page.keyboard.up('Shift')
  await expect(said).toContainText('{"kind":"move","id":7,"by":10,"copy":false}')
  await cut.expectAt(80, 7, 'Frames 55 - 110')
  await page.getByRole('button', { name: 'Undo' }).last().click()
  await cut.expectAt(80, 7, 'Frames 45 - 100')
  // Folding moves the rows up, and the event is still the same
  await page.mouse.click(box.x + 10, box.y + 24 + 10)
  await cut.expectAt(80, 5, 'Frames 45 - 100')
  // The rows scroll under the ruler
  await cut.move(80, 5)
  await page.mouse.wheel(0, 63)
  await cut.expectAt(80, 2, 'Frames 45 - 100')
  // The pin, by its tip on the left
  await cut.drag([419, -1], [399, -1])
  await expect(said).toHaveText('cut0010: Change Length 401')
  expect(problems).toEqual([])
})

test('it is as sharp as the screen, also when the window moves to another one', async ({ page }) => {
  await open(page)
  const canvas = page.getByRole('application', { name: 'Animation' }).locator('canvas').last()
  const sizes = () =>
    canvas.evaluate((element: HTMLCanvasElement) => {
      const box = element.getBoundingClientRect()
      return [element.width / box.width, element.height / box.height].map((ratio) => Math.round(ratio * 50) / 50)
    })
  await expect.poll(sizes).toEqual([1, 1])
  const session = await page.context().newCDPSession(page)
  for (const ratio of [1.5, 2]) {
    await session.send('Emulation.setDeviceMetricsOverride', {
      // Another size as well: with this command alone the page isn't told that only the ratio has changed
      width: 1200 + ratio * 10,
      height: 1300,
      deviceScaleFactor: ratio,
      mobile: false,
    })
    await expect.poll(sizes).toEqual([ratio, ratio])
  }
})
