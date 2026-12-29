import { expect, test } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import Panel from '../../map/Panel.test.svelte'
import Character from './Character.test.svelte'

setTexts({
  CHRSCALE_Mode_New_Id: 'New ID',
  CHRSCALE_Mode_In_Place: 'In place',
  CHRSCALE_Scale_Header: 'Factor',
  CHRSCALE_Confirm: 'Scale character',
  CHRSCALE_Part_Clips: 'Clips ({0})',
  CHRSCALE_Part_Body_Params: 'Body parameters',
  CHRSCALE_Part_Body_Params_TT: 'Scale body measurements',
  CHRSCALE_Part_Body_Params_Off_TT: 'Load NpcParam to scale body measurements',
  CHRSCALE_Copy_Place_Note: 'Place {0} with its new NpcParam row and check sound and effects',
  CHRSCALE_Refuse_Scale_Invalid: 'Positive scale required',
  CHRSCALE_Scale_Extreme: 'Scale out of range',
  CHRSCALE_Done_Copy: 'Scaled {1} from {0}',
  CHRSCALE_Files_Copy_Params: 'Copy {0} rows ({1})',
  CHRSCALE_Files_Copies: 'Fork {0} rows',
  CHRSCALE_Done_Copies: 'Copied {0} rows ({1})',
  CHRSCALE_Done_Params: 'Scaled {0} rows ({1})',
  CHRSCALE_Prompt_New_Id: 'Copy {0} to {1}',
  CHRSCALE_Prompt: 'Replace {0}',
  CHRSCALE_Open_Copy: 'Open {0}',
  CHRSCALE_Save_Params: 'Save params',
  MAP_Variant_Saved: 'Saved {0}',
})

let project = 3900
const button = (name: string) => page.getByRole('button', { name, exact: true })
const apply = button('Scale character')
// The C# character-scale/params.json fixture has five rows in two behavior variations.
const stats = (copy: boolean) => ({
  body: copy ? 2 : 3,
  bodyIds: copy ? [] : [12340000, 12340001, 98760001],
  attacks: 3,
  attackForks: copy ? 3 : 2,
  variationForks: copy ? 2 : 1,
  behaviorCopies: copy ? 5 : 2,
  cameras: 1,
  cameraForks: 1,
  spacing: 0,
  npcCopies: copy ? 2 : 0,
  thinkCopies: copy ? 1 : 0,
  notes: [],
})
function setup(extra: MockHandlers = {}, hasParams = true) {
  const backend = mockBackend({
    'settings/get': () => ({
      ModelEditor_CharacterScale_Last_Scale: 1.75,
      ModelEditor_CharacterScale_Scale_Mass: false,
    }),
    'settings/set': () => null,
    'model/character-scale/preview': (r) => ({
      token: JSON.stringify(r),
      source: 'c1234',
      character: r.target === null ? 'c1234' : r.target || 'c1235',
      animations: 'c1234',
      contents: { models: 1, clips: 3, physics: 1, cloth: 0, behavior: 1, timeActs: 1, skeleton: true },
      files: [['source.bnd', 'output.bnd']],
      hasParams,
      params: stats(r.target !== null),
      shared: [],
      notes: [],
      refusals: r.target === null && r.clips ? ['Clips in use'] : [],
    }),
    'model/character-scale/apply': ({ token, request }) => {
      expect(JSON.parse(token)).toEqual(request)
      return {
        character: request.target || 'c1235',
        written: ['output.bnd'],
        models: 1,
        vertices: 8,
        skeletonBones: 4,
        clips: 3,
        exact: 3,
        worstClip: null,
        worstErrorRatio: 0,
        behaviorFiles: 0,
        behaviorValues: 0,
        physicsFiles: 0,
        physicsValues: 0,
        clothFiles: 0,
        clothValues: 0,
        timeActFiles: 0,
        timeActValues: 0,
        warnings: [],
        params: stats(request.target !== null),
        paramsChanged: true,
        copyContainer: 12,
      }
    },
    'model/view/choose': () => 101,
    'files/save': () => ({ saved: ['regulation.bin'], failed: [], warnings: [] }),
    ...extra,
  })
  render(Panel, { of: Character, project: ++project })
  return (name: string) => backend.calls.filter((c) => c.name === name).map((c) => c.args)
}

test('a copy uses the previewed plan and can save rows and open the new model', async () => {
  const sent = setup()
  await expect.element(page.getByText('Copy c1234 to c1235')).toBeVisible()
  const id = page.getByRole('textbox', { name: 'New ID' })
  await id.fill('c2345')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('Copy c1234 to c2345')).toBeVisible()
  const details = 'NpcParam ×2, NpcThinkParam ×1, BehaviorParam ×5, AtkParam_Npc ×3, LockCamParam ×1'
  await expect.element(page.getByText('Copy 12 rows (' + details + ')')).toBeVisible()
  await apply.click()
  await expect.element(page.getByText('Scaled c2345 from c1234')).toBeVisible()
  await expect
    .element(page.getByText('Place c2345 with its new NpcParam row and check sound and effects'))
    .toBeVisible()
  await expect.element(page.getByText('Copied 12 rows (' + details + ')')).toBeVisible()
  expect(sent('model/character-scale/apply')).toMatchObject([
    { request: { view: 3, doc: 42, scale: 1.75, scaleMass: false, target: 'c2345' } },
  ])
  await button('Save params').click()
  await expect.element(page.getByText('Saved 1')).toBeVisible()
  await button('Open c2345').click()
  await expect.poll(() => sent('model/view/choose')).toEqual([{ view: 3, file: 12, load: { kind: 'first' } }])
  expect(sent('files/save')).toEqual([{ editor: 'param', scope: { kind: 'All' } }])
})

test('refuses shared clips until unselected and rejects extreme scales', async () => {
  const sent = setup()
  await button('In place').click()
  await expect.element(page.getByText('Clips in use')).toBeVisible()
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('checkbox', { name: 'Clips (3)' }).click()
  await expect.element(page.getByText('Replace c1234')).toBeVisible()
  const factor = page.getByRole('textbox', { name: 'Factor' })
  await factor.fill('30')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('Scale out of range')).toBeVisible()
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  expect(sent('model/character-scale/apply')).toHaveLength(0)
  await factor.fill('0.65')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('Replace c1234')).toBeVisible()
  await expect.element(page.getByText('Fork 5 rows')).toBeVisible()
  await apply.click()
  await expect
    .element(page.getByText('Copied 5 rows (BehaviorParam ×2, AtkParam_Npc ×2, LockCamParam ×1)'))
    .toBeVisible()
  await expect.element(page.getByText('Scaled 3 rows (12340000, 12340001, 98760001)')).toBeVisible()
  expect(page.getByText(/Place .* with its new NpcParam row/).query()).toBeNull()
  await expect
    .poll(() => sent('model/character-scale/apply'))
    .toMatchObject([{ request: { target: null, scale: 0.65, clips: false } }])
})

test('unavailable parameters explain why body scaling is disabled', async () => {
  setup({}, false)
  const body = page.getByRole('checkbox', { name: 'Body parameters' })
  await expect.element(body).toHaveAttribute('aria-disabled', 'true')
  await body.hover()
  await expect
    .poll(() => page.getByRole('tooltip').element().textContent)
    .toBe('Load NpcParam to scale body measurements')
})

test('a failed plan cannot apply a previously previewed request', async () => {
  const sent = setup({
    'model/character-scale/preview': () => {
      throw new Error('Unsaved character')
    },
  })
  await expect.element(page.getByText('Unsaved character')).toBeVisible()
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  expect(sent('model/character-scale/apply')).toHaveLength(0)
})
