import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 30_000 })

// The maps are made by crates/ed-map/tests/page.rs
test.describe('Map Editor properties', () => {
  const project = editorProject({
    name: 'map-properties',
    editor: 'map',
    files: '../../crates/ed-map/tests/fixtures/page_project',
    game: 8,
    enables: { EnableMapEditor: true },
  })

  test('objects are renamed, connected and changed', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const maps = project.panel(page, 'maps')
    const contents = project.panel(page, 'contents')
    const properties = project.panel(page, 'properties')
    const tree = (name: RegExp) => contents.getByRole('treeitem', { name })
    const field = (path: string) => properties.locator(`[data-path="${path}"]`)
    const summary = properties
      .locator('section')
      .filter({ has: page.getByRole('heading', { name: 'Header', exact: true }) })
    const name = summary.getByRole('textbox', { name: 'Name', exact: true })
    const search = properties.getByRole('textbox', { name: /search/i })
    async function load(map: string) {
      await maps.getByRole('textbox').fill(map)
      await maps.getByRole('option', { name: new RegExp(map) }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
      await expect(tree(new RegExp(`^\\s*${map}`))).toBeVisible({ timeout: 30_000 })
    }

    await expect(properties.getByText('Select an object in Map Contents to see its properties.')).toBeVisible()
    await load('m10_00_00_00')
    await tree(/^Part$/).dblclick()
    await tree(/^Collision$/).dblclick()
    await tree(/^Enemy$/).dblclick()
    await tree(/^\s*c1000_9000/).click()
    await expect(name).toHaveValue('c1000_9000')
    await expect(field('ModelName').getByRole('textbox')).toHaveValue('c1000')
    await project.picture(page, '1-enemy')

    // Bring the reference into the virtual grid before following it.
    await search.fill('CollisionPartName')
    await field('CollisionPartName')
      .getByRole('button', { name: /^h000100/ })
      .click()
    await expect(name).toHaveValue('h000100')
    await search.fill('')
    await properties.getByRole('button', { name: 'Update references when renaming' }).click()
    await expect(properties.getByText('1 references in 1 objects will be updated.')).toBeVisible()
    await name.fill('h000200')
    await name.press('Enter')
    await expect(tree(/^\s*h000200/)).toBeVisible()
    await properties.getByRole('textbox', { name: /^Create Connect/ }).fill('m11_00_00_00')
    await properties.getByRole('button', { name: 'Create Connect', exact: true }).click()
    await expect(name).toHaveValue('h000100_9000')
    await project.picture(page, '2-collision')
    await expect(properties.getByText(/kept|Always works/)).toBeVisible()
    await project.picture(page, '3-connect')
    await tree(/^\s*c1000_9000/).click()
    await expect(name).toHaveValue('c1000_9000')
    await search.fill('CollisionPartName')
    await expect(field('CollisionPartName').getByRole('textbox')).toHaveValue('h000200')

    // A field is found by its name, and one step goes back
    await search.fill('position')
    await expect(field('CollisionPartName')).toHaveCount(0)
    const x = field('Position').getByRole('textbox').first()
    await x.fill('12')
    await x.press('Enter')
    await expect(x).toHaveValue('12')
    await project.picture(page, '4-search')
    await tree(/^\s*c1000_9000/).click()
    await page.keyboard.press('ControlOrMeta+z')
    await expect(x).toHaveValue('0')
    await search.fill('')

    // The shape of a region
    await load('m60_44_50_00')
    await tree(/^\s*Region/).dblclick()
    await tree(/^\s*Other/).dblclick()
    await tree(/^\s*first/).click()
    await expect(name).toHaveValue('first')
    await properties.getByRole('combobox', { name: /^Shape:/ }).click()
    await page.locator('.kit-popup').getByRole('option', { name: 'Sphere' }).click()
    await search.fill('Radius')
    await expect(field('Shape.Radius').getByRole('textbox')).toBeVisible()
    await project.picture(page, '5-region')
    expect(problems).toEqual([])
  })
})
