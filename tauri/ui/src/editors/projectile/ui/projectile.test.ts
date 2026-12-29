import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps } from '$lib/props/testing'
import { fakeLists } from '$lib/kit/testing'
import type { ShownProjectile } from '../../../bindings/ed-projectile/projectile_sim'
import type { ProjectileStatus } from '../../../bindings/ed-projectile/viewport'
import Filters from './Filters.svelte'
import Panel from './Panel.test.svelte'
import Properties from './Properties.svelte'
import Rows from './Rows.svelte'
import TestProjectile from './TestProjectile.svelte'
import { listed } from './shared.svelte'
import { reroll } from './controls'
import './panels'

setTexts({
  PROJECTILE_List_Count: '{0} of {1}',
  PROJECTILE_Effects_Status: '{0} effects, {1} active, {2} particles',
  PROJECTILE_Effects_Missing: '{0} missing',
})
const bullet = { name: 'Bullet', doc: 7, isSpells: false }
const spell = { name: 'Magic', doc: 8, isSpells: true }
const row = { doc: 8, id: 210, row: 21, isSpell: true, label: '210 Fire', param: 'Magic' }
const shown: ShownProjectile = {
  row,
  simulated: true,
  simulation: 5,
  time: 0,
  playing: false,
  duration: 4,
  problem: null,
  bullets: bullet,
  version: 1,
  docs: [7, 8],
  spellBullets: [{ id: 105, label: '105 Flame', enabled: true }],
  setup: { fixedEmitRadius: true, emitterDuration: true, distanceScale: true, distanceUpEffect: true },
  notes: ['Cycle detected'],
  tracks: [
    { row: 11, id: 105, label: '105 at 1.5s', description: 'Hit the wall', color: [1, 0.5, 0], start: 1.5, end: 3 },
  ],
}
const status: ProjectileStatus = {
  time: 2,
  playing: true,
  simulation: 5,
  damage: null,
  error: null,
  stats: {
    active: 3,
    missing: 1,
    particles: 100,
    billboards: 12,
    batches: 2,
    models: 0,
    lights: 0,
    drawnLights: 0,
    screenEffects: false,
    segments: 0,
  },
}
const playback = {
  'projectile/shown': () => shown,
  'projectile/viewport/status': () => status,
  'settings/get': () => ({
    ProjectileEditor_Display_Fx: true,
    ProjectileEditor_Seed: 9,
    ProjectileEditor_SimulateTarget: true,
    ProjectileEditor_TargetMotion: 1,
  }),
  'settings/set': () => null,
  'projectile/play': () => null,
  'projectile/spell-bullet': () => null,
  'projectile/viewport/frame': () => null,
}

test('the playhead and effects follow the viewport, including a seek to a launch and toggling a spell slot', async () => {
  const mock = mockBackend(playback)
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  await render(Panel, { of: TestProjectile, project: 1251 })
  await expect.element(page.getByText('2.00 / 4.00 s')).toBeVisible()
  await expect.element(page.getByText('7 effects, 3 active, 100 particles')).toBeInTheDocument()
  await expect.element(page.getByText('1 missing')).toBeInTheDocument()
  await page.getByRole('button', { name: 'PROJECTILE_Pause' }).click()
  await page.getByRole('button', { name: 'PROJECTILE_Frame' }).click()
  await page.getByRole('button', { name: '105 at 1.5s' }).click()
  await page.getByRole('checkbox', { name: '105 Flame' }).click()
  await page.getByRole('button', { name: 'PROJECTILE_Reroll' }).click()
  expect(sent('projectile/play')).toEqual([{ kind: 'Toggle' }, { kind: 'Seek', time: 1.5 }])
  expect(sent('projectile/viewport/frame')).toEqual([42])
  expect(sent('projectile/spell-bullet')).toEqual([{ row: 21, bullet: 105, enabled: false }])
  expect(sent('settings/set')).toEqual([{ values: { ProjectileEditor_Seed: 10 } }])
  expect(reroll(2147483647)).toBe(-2147483648)
})

test('switching off FX keeps the child flags but disables their controls', async () => {
  const mock = mockBackend({
    'settings/get': () => ({ ProjectileEditor_Display_Fx: false, ProjectileEditor_Display_Hit_Effects: true }),
    'settings/set': () => null,
  })
  await render(Panel, { of: Filters, project: 1252 })
  const toggle = (key: string) => page.getByRole('checkbox', { name: 'PROJECTILE_' + key, exact: true })
  await expect.element(toggle('Display_Hit_Effects')).toBeDisabled()
  await expect.element(toggle('Display_Hit_Effects')).toBeChecked()
  await expect.element(toggle('Display_Effects')).toBeDisabled()
  await toggle('Display_Fx').click()
  expect(mock.calls.filter((c) => c.name === 'settings/set').map((c) => c.args)).toEqual([
    { values: { ProjectileEditor_Display_Fx: true } },
  ])
})

test('source and attack use distinct property targets, with links back into the projectile list', async () => {
  const props = fakeProps({
    10: [{ path: 'speed', label: 'Starting speed', widget: { kind: 'Group' } }],
    11: [{ path: 'fire', label: 'Fire damage', widget: { kind: 'Group' } }],
  })
  const mock = mockBackend({
    ...props.handlers,
    'projectile/search': () => ({ text: '', exact: false }),
    'projectile/select': () => null,
    'projectile/properties': () => ({
      source: { param: 'Bullet', uid: 10, id: 105, label: '105 Flame' },
      attack: 1,
      attacks: [{ param: 'AtkParam_Pc', uid: 11, id: 1, label: '1 Fire' }],
      links: [{ param: 'Bullet', uid: 12, field: 'HitBulletID', id: 106, label: '106 Smoke' }],
      version: 3,
      docs: [7, 9],
    }),
  })
  await render(Panel, { of: Properties, project: 1253 })
  await expect.element(page.getByText('Starting speed')).toBeInTheDocument()
  await page.getByRole('tab', { name: 'AtkParam_Pc' }).click()
  await expect.element(page.getByText('Fire damage')).toBeInTheDocument()
  await expect.element(page.getByText('PROJECTILE_Properties_Attack_Used')).toBeInTheDocument()
  await page.getByRole('tab', { name: 'Bullet' }).click()
  await page.getByRole('button', { name: 'HitBulletID: 106 Smoke' }).click()
  expect(mock.calls.find((c) => c.name === 'projectile/select')?.args).toEqual({ row: 12 })
})

test('list follows a newly selected spell and exposes a dropdown override without changing what plays', async () => {
  const params = [bullet, spell]
  expect(listed(params, undefined)).toBe(bullet)
  expect(listed(params, row)).toBe(spell)
  expect(listed(params, row, { doc: 7, active: 21 })).toBe(bullet)
  expect(listed(params, { ...row, row: 22 }, { doc: 7, active: 21 })).toBe(spell)
  let active = row
  const lists = fakeLists({ 'projectile/rows': [{ id: 21, cells: ['210', 'Fire'] }] })
  lists.selected.add(21)
  lists.active = 21
  const mock = mockBackend({
    ...lists.handlers,
    ...playback,
    'projectile/shown': () => ({ ...shown, row: active }),
    'projectile/params': () => ({ params, version: 1 }),
    'projectile/rows/list': () => null,
    'projectile/rows/selection': ({ param }) => ({
      active: 21,
      rows: [21],
      name: 'Fire',
      id: 210,
      total: 13,
      version: 2,
      docs: [param],
    }),
  })
  await render(Panel, { of: Rows, project: 1254 })
  await expect.element(page.getByText('Fire', { exact: true })).toBeVisible()
  await vi.waitFor(() =>
    expect(mock.calls.find((c) => c.name === 'projectile/rows/selection')?.args).toEqual({ param: 8 }),
  )
  await expect.element(page.getByText('1 of 13')).toBeInTheDocument()
  const combo = page.getByRole('combobox', { name: /PROJECTILE_Window_List/ })
  const switchToBullet = async () => {
    await combo.click()
    await page.getByRole('option', { name: 'Bullet' }).click()
    await expect.element(page.getByRole('combobox', { name: /Bullet/ })).toBeVisible()
  }
  const refresh = () =>
    mock.emit({ kind: 'view-changed', project: 1254, editor: 'projectile', view: 0, change: 'Active' })
  const navigate = (project: number) => mock.emit({ kind: 'navigate', project, command: 'projectile/select/Magic/210' })
  await switchToBullet()
  navigate(1255)
  refresh()
  await expect.element(page.getByRole('combobox', { name: /Bullet/ })).toBeVisible()
  navigate(1254)
  await expect.element(page.getByRole('combobox', { name: /Magic/ })).toBeVisible()
  await vi.waitFor(() =>
    expect(mock.calls.filter((c) => c.name === 'projectile/rows/selection').at(-1)?.args).toEqual({ param: 8 }),
  )
  await switchToBullet()
  active = { ...row, row: 22 }
  refresh()
  await expect.element(page.getByRole('combobox', { name: /Magic/ })).toBeVisible()
  active = row
  refresh()
  await vi.waitFor(() =>
    expect(mock.calls.filter((c) => c.name === 'projectile/shown').length).toBeGreaterThanOrEqual(4),
  )
  await expect.element(page.getByRole('combobox', { name: /Magic/ })).toBeVisible()
})
