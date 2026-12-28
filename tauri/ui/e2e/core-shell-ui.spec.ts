import { readFileSync } from 'node:fs'
import { expect, test, type Page } from '@playwright/test'

/** The left edge and the width of a panel's group. */
const place = async (page: Page, id: string) => {
  const box = (await page.locator(`[data-editor-shown] [data-panel="${id}"]`).boundingBox())!
  return [Math.round(box.x), Math.round(box.width)]
}

async function open(page: Page, query = '') {
  await page.goto(`/shell.html${query}`)
  await page.getByRole('button', { name: 'Param Editor' }).click()
  await expect(page.getByRole('listbox', { name: 'Rows of view 1' }).getByRole('option').first()).toContainText('10000')
}

test('the Mac shell leaves Hide available and still suppresses browser history', async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'platform', { value: 'MacIntel' }))
  await open(page)
  const canceled = await page.evaluate(() => {
    const press = (mods: KeyboardEventInit) => {
      const event = new KeyboardEvent('keydown', { key: 'h', code: 'KeyH', bubbles: true, cancelable: true, ...mods })
      document.body.dispatchEvent(event)
      return event.defaultPrevented
    }
    return { hide: press({ metaKey: true }), history: press({ ctrlKey: true }) }
  })
  expect(canceled).toEqual({ hide: false, history: true })
})

test('tabs and edges are dragged, and the page finds them again', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await open(page)

  // An edge
  const [left] = await place(page, 'param/fields@0')
  await page.mouse.move(left!, 400)
  await page.mouse.down()
  await page.mouse.move(left! + 30, 400)
  await page.mouse.move(left! + 80, 400)
  await page.mouse.up()
  await expect.poll(async () => (await place(page, 'param/fields@0'))[0]).toBeGreaterThan(left! + 70)

  // A tab, under another panel
  const tab = (await page.locator('.dv-tab', { hasText: 'Param List' }).boundingBox())!
  const [rows, width] = await place(page, 'param/rows@0')
  const height = page.viewportSize()!.height
  await page.mouse.move(tab.x + 20, tab.y + 10)
  await page.mouse.down()
  await page.mouse.move(tab.x + 60, tab.y + 40, { steps: 5 })
  await page.mouse.move(rows! + width! / 2, height - 30, { steps: 10 })
  await page.mouse.up()
  await expect
    .poll(async () => (await page.locator('[data-panel="param/params@0"]').boundingBox())!.y)
    .toBeGreaterThan(height / 3)
  // The others keep their widths, and the middle takes what is free
  expect((await place(page, 'param/rows@0'))[1]).toBe(width)
  expect((await place(page, 'param/params@0'))[0]).toBe((await place(page, 'param/rows@0'))[0])

  const all = ['param/params@0', 'param/rows@0', 'param/fields@0', 'param/tools']
  const before = await Promise.all(all.map((id) => place(page, id)))
  await page.reload()
  await expect(page.locator('[data-editor-shown] [data-panel="param/rows@0"]')).toBeVisible()
  // But for the rounding
  await expect
    .poll(async () => {
      const after = await Promise.all(all.map((id) => place(page, id)))
      return Math.max(...after.flat().map((value, at) => Math.abs(value - before.flat()[at]!)))
    })
    .toBeLessThan(2)
  expect(problems).toEqual([])
})

test('the rail is put in another order with the platform modifier', async ({ page }) => {
  await open(page)
  const rail = page.locator('[data-rail]')
  const [first, second] = [(await rail.nth(0).boundingBox())!, (await rail.nth(1).boundingBox())!]
  await page.keyboard.down('ControlOrMeta')
  await page.mouse.move(second.x + 10, second.y + 10)
  await page.mouse.down()
  await page.mouse.move(first.x + 10, first.y + 20, { steps: 4 })
  await page.mouse.move(first.x + 10, first.y + 6, { steps: 4 })
  await page.mouse.up()
  await page.keyboard.up('ControlOrMeta')
  await expect(rail.nth(0)).toHaveAttribute('data-rail', 'text')
  // Without going there
  await expect(page.locator('[data-editor-shown]')).toHaveAttribute('data-editor', 'param')
})

test('the keys of the tests are those the program begins with', async ({ request }) => {
  type Key = { id: string; bindings: unknown[] }
  const answer = await request.post('/api/call', { data: { name: 'settings/keybinds', project: null, args: null } })
  expect(answer.ok()).toBe(true)
  const { keys } = (await answer.json()) as { keys: Key[] }
  const mine = JSON.parse(readFileSync('src/lib/shell/demo/keybinds.json', 'utf8')) as Key[]
  expect(mine).toEqual(keys.map(({ id, bindings }) => ({ id, bindings })))
})
