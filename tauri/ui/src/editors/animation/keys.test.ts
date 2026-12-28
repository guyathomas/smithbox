import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { AnimationState } from '../../bindings/ed-animation/bank'
import type { GravityState } from '../../bindings/ed-animation/checks'
import type { AnimationBoneKeys, AnimationCurves, AnimationTimeline } from '../../bindings/ed-animation/keying'
import type { AnimationClipsState } from '../../bindings/ed-animation/page'
import Panel from '../hkx/Panel.test.svelte'
import Bones from './tools/Bones.svelte'
import { Clock } from './ui/player.svelte'
import Timeline from './ui/Timeline.svelte'

setTexts({
  ANIM_Timeline_Position: 'Frame {0} / {1}',
  ANIM_Timeline_Range: 'Range {0}-{1}',
  ANIM_Timeline_Selected_Keys: '{0} keys selected',
  ANIM_Bones_Exact_Apply: 'Key at {0}',
  ANIM_Bones_Add_Zero_Key: 'Zero at {0}',
  ANIM_Bones_Ease_Default: 'Default ({0})',
  ANIM_Bones_Hide: 'Hide {0}',
  ANIM_Bones_Show: 'Show {0}',
  ANIM_Mirror_Keys: 'Mirror to {0}',
  ANIM_Ik_Plant_Button: 'Plant {0} {1}-{2}',
  ANIM_Contacts_Range: '{0}-{1}',
  ANIM_Contacts_Plant_All: 'Plant all {0}',
  ANIM_Gravity_Partly: 'Up {0} m from {1} to {2}, off at {3}',
  ANIM_Gravity_Add: 'Add {0}-{1}',
})

const state: AnimationState = {
  supported: true,
  usesAssets: false,
  wanted: null,
  open: {
    ...{ doc: 3, name: 'c2050', kind: 'Character', set: 'c2050', bones: 3, binders: [], unexportedBinders: [] },
    ...{ deleted: [], unsaved: false, selected: 1, version: 1 },
  },
}
const clips: AnimationClipsState = {
  count: 1,
  batch: [],
  knowsUse: true,
  selected: {
    ...{ id: 1, name: 'a000_003000', binder: '', state: '', isNew: false, edited: false, hasTimeAct: true },
  },
}
const mark = (id: string, row: number, at: number, selected = false) => ({
  ...{ id, row, at, color: 'gold', shape: 'diamond', selected },
})
const timeline = {
  ...{ clip: 1, frames: 31, frameDuration: 1 / 30, layer: null, canPaste: true, events: 'No events' },
  rows: [{ label: 'L_Foot' }, { label: 'All' }, { label: 'L_Foot' }],
  bones: [null, null, 2],
  marks: [mark('main/10', 0, 10, true), mark('main/20', 0, 20), mark('all/10', 1, 10, true)],
  markNames: ['L_Foot', 'L_Foot', '1 key'],
  ...{ bars: [], barTips: [], keyFrames: [10, 20] },
  selection: { count: 1, ease: { own: null }, default: 'Linear' },
} as unknown as AnimationTimeline
const keys: AnimationBoneKeys = {
  ...{
    version: 1,
    clip: 1,
    frames: 31,
    frameDuration: 1 / 30,
    name: 'L_Foot',
    noRootMotion: false,
    layer: null,
    weightless: null,
  },
  keys: [
    { frame: 10, turn: 30, move: 0.5, ease: null },
    { frame: 20, turn: 0, move: 0, ease: 'Hold' },
  ],
  ...{ ease: 'Smooth', count: 1, canClear: true, mirror: { count: 1, pair: 'R_Foot' }, hasOffsets: true },
  copied: null,
  limb: ['L_Thigh', 'L_Calf', 'L_Foot'],
}
const curves: AnimationCurves = {
  ...{ name: 'L_Foot', root: false, ease: 'Linear', weightless: false },
  values: [0, 1, 2, 3, 4, 5].map((channel) => Array.from({ length: 31 }, (_, at) => channel + at)),
  keys: [{ frame: 10, ease: null }],
}

let project = 8900
async function setup(of: Component<Record<string, never>>, handlers: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'animation/bone-tree': [
      { id: 0, cells: ['Root Motion', '', '', ''] },
      { id: 2, cells: ['Pelvis', '', '1', ''] },
      { id: 3, cells: ['L_Foot', '1', '', '1'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'animation/state': () => state,
    'animation/clips/state': () => clips,
    'animation/timeline': () => timeline,
    'animation/timeline/pick': () => null,
    'animation/timeline/select-key': () => null,
    'animation/curves': () => curves,
    'animation/bones/selected': () => [2],
    'animation/bones/hidden': () => [],
    'animation/bones/hide': () => null,
    'animation/bones/keys': () => keys,
    'animation/bones/at': () => ({ turn: [1.5, 2, 3], move: [0, 0.25, 0], canTween: true }),
    'animation/bone-sets': () => [{ name: 'Legs', bones: [2], names: ['L_Foot'] }],
    'animation/bone-sets/select': () => null,
    'animation/bone-sets/edit': () => null,
    'animation/keys/edit': () => null,
    'animation/keys/live': () => null,
    'live/cancel': () => null,
    'settings/get': () => ({}),
    'settings/set': () => null,
    ...handlers,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel: 'animation/timeline' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const edits = () => sent('animation/keys/edit').map((args) => (args as { edit: object }).edit)
  return { mock, sent, edits, id }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name, exact: true })
const type = async (name: string, text: string) => {
  await screen.getByRole('textbox', { name, exact: true }).fill(text)
  await userEvent.keyboard('{Enter}')
}

test('the clock goes round or stops at the end, and another clip begins at its start', () => {
  const clock = new Clock()
  clock.show(1, 31, 1 / 30)
  clock.toggle()
  clock.run(0.5)
  expect(clock.frame).toBe(15)
  clock.run(0.6)
  expect(clock.at).toBeCloseTo(3)
  ;[clock.loop, clock.speed] = [false, 2]
  clock.run(1)
  expect([clock.frame, clock.playing]).toEqual([30, false])
  clock.toggle()
  expect([clock.frame, clock.playing]).toEqual([0, true])
  clock.step(4)
  expect([clock.frame, clock.playing]).toEqual([4, false])
  // A shorter one of the same clip
  clock.show(1, 3, 1 / 30)
  expect(clock.frame).toBe(2)
  clock.show(2, 31, 1 / 30)
  expect(clock.frame).toBe(0)
  // One frame can't play
  clock.show(3, 1, 1 / 30)
  clock.toggle()
  expect(clock.playing).toBe(false)
})

test('the buttons of the timeline go from key to key', async () => {
  await setup(Timeline)
  await expect.element(screen.getByText('Frame 0 / 30')).toBeVisible()
  await expect.element(button('ANIM_Timeline_Previous_Key')).toBeDisabled()
  await button('ANIM_Timeline_Next_Key').click()
  await button('ANIM_Timeline_Next_Key').click()
  await expect.element(screen.getByText('Frame 20 / 30')).toBeVisible()
  await button('ANIM_Timeline_Step_Back').click()
  await button('ANIM_Timeline_Previous_Key').click()
  await expect.element(screen.getByText('Frame 10 / 30')).toBeVisible()
  await button('ANIM_Timeline_Last').click()
  await expect.element(screen.getByText('Frame 30 / 30')).toBeVisible()
  await expect.element(screen.getByText('1 keys selected')).toBeVisible()
  await expect.element(screen.getByText('No events')).toBeVisible()
})

test('a key of a curve is dragged up, and Escape puts it back', async () => {
  const { sent, edits } = await setup(Timeline, {
    'settings/get': () => ({ Interface_AnimationEditor_Timeline_Curves: true }),
  })
  await expect.poll(() => document.querySelectorAll('[data-handle]').length).toBe(6)
  const handle = document.querySelector<HTMLElement>('[data-handle="0/10"]')!
  const point = (type: string, by: number) => {
    const { left, top } = handle.getBoundingClientRect()
    const more = { isPrimary: true, pointerId: 1, buttons: 1, button: 0, bubbles: true, cancelable: true }
    const of = type === 'pointerdown' ? handle : window
    of.dispatchEvent(new PointerEvent(type, { ...more, clientX: left, clientY: top + by }))
  }
  point('pointerdown', 3)
  point('pointermove', -17)
  await expect.poll(() => sent('animation/keys/live').length).toBeGreaterThan(0)
  await userEvent.keyboard('{Escape}')
  await expect.poll(() => sent('live/cancel')).toEqual([{ editor: 'animation', view: 0 }])
  expect(edits()).toEqual([])

  point('pointerdown', 3)
  point('pointermove', -17)
  point('pointerup', -17)
  await expect.poll(() => edits().length).toBe(1)
  const [edit] = edits() as { kind: string; channel: number; frame: number; value: number; offset: boolean }[]
  expect(edit).toMatchObject({ kind: 'Curve', channel: 0, frame: 10, offset: false })
  expect(edit!.value).toBeGreaterThan(10)
  // It also goes to the frame
  await expect.element(screen.getByText('Frame 10 / 30')).toBeVisible()
})

test('typed offsets are only keyed by their button', async () => {
  const { edits } = await setup(Bones)
  await expect.element(screen.getByRole('textbox', { name: 'ANIM_Bones_Exact_Turn X' })).toHaveValue('1.5')
  await type('ANIM_Bones_Exact_Turn Z', '90')
  await type('ANIM_Bones_Exact_Move X', '0.125')
  expect(edits()).toEqual([])
  await button('Key at 0').click()
  await expect.poll(edits).toEqual([{ kind: 'Set', frame: 0, turn: [1.5, 2, 90], move: [0.125, 0.25, 0] }])
  await button('ANIM_Bones_Exact_Reset').click()
  await expect.element(screen.getByRole('textbox', { name: 'ANIM_Bones_Exact_Turn Z' })).toHaveValue('3')
})

test('the keys of a bone are listed, eased, tweened and deleted', async () => {
  const { edits } = await setup(Bones)
  await expect.element(screen.getByText('30.0°')).toBeVisible()
  await button('10').click()
  await button('Zero at 10').click()
  await screen.getByRole('combobox', { name: /^ANIM_Bones_Key_Ease 20/ }).click()
  await screen.getByRole('option', { name: 'Default (ANIM_Bones_Ease_Smooth)' }).click()
  await type('ANIM_Bones_Tween', '75%')
  await button('Mirror to R_Foot').click()
  await button('ANIM_Bones_Key_Delete 20').click()
  await expect
    .poll(edits)
    .toEqual([
      { kind: 'Zero', frame: 10 },
      { kind: 'KeyEase', frame: 20, ease: null },
      { kind: 'Tween', frame: 10, percent: 75 },
      { kind: 'Mirror' },
      { kind: 'DeleteKey', frame: 20 },
    ])
  await expect.element(button('ANIM_Clipboard_Paste')).toHaveAttribute('aria-disabled', 'true')
})

test('a foot is planted over the contacts that were found', async () => {
  const { edits, sent } = await setup(Bones, {
    'animation/bones/contacts': () => [
      [3, 9],
      [15, 22],
    ],
  })
  await button('ANIM_Contacts_Find').click()
  await button('15-22').click()
  await button('Plant L_Foot 15-22').click()
  await button('Plant all 2').click()
  const how = { kind: 'Plant', blend: 3, keepTurn: true }
  await expect.poll(edits).toEqual([
    { ...how, ranges: [[15, 22]] },
    {
      ...how,
      ranges: [
        [3, 9],
        [15, 22],
      ],
    },
  ])
  expect(sent('animation/bones/contacts')).toEqual([{ clip: 1, height: 0.05, speed: 0.3, minFrames: 4 }])
})

test('bones are hidden, and sets of them selected and renamed', async () => {
  const { sent } = await setup(Bones)
  await button('Show L_Foot').click()
  await button('Hide Pelvis').click({ modifiers: ['Alt'] })
  await button('ANIM_Bones_Hide_All').click()
  await expect
    .poll(() => sent('animation/bones/hide'))
    .toEqual([
      { bone: 2, below: false, hidden: false },
      { bone: 1, below: true, hidden: true },
      { bone: null, below: false, hidden: true },
    ])
  await button('Legs').click({ modifiers: ['ControlOrMeta'] })
  await expect.poll(() => sent('animation/bone-sets/select')).toEqual([{ set: 0, add: true }])
  await button('Legs').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'ANIM_Sets_Rename' }).click()
  await screen.getByRole('dialog').getByRole('textbox').fill('Feet')
  await screen.getByRole('dialog').getByRole('button', { name: 'ANIM_Sets_Rename' }).click()
  await type('ANIM_Sets_New_Hint', 'Hands')
  await button('ANIM_Sets_Add').click()
  await expect
    .poll(() => sent('animation/bone-sets/edit'))
    .toEqual([
      { kind: 'Rename', set: 0, name: 'Feet' },
      { kind: 'Add', name: 'Hands' },
    ])
})

test('the root says when gravity holds it down', async () => {
  const gravity: GravityState = {
    ...{ problem: 'PartlyDisabled', height: 2.345, first: 3, peak: 12, windows: [[2, 5]], suggestedEnd: 20 },
    ...{ add: 'tae/addevent/x', importedFrom: null },
  }
  const { sent } = await setup(Bones, {
    'animation/bones/selected': () => [-2],
    'animation/bones/keys': () => ({ ...keys, name: 'Root Motion', noRootMotion: true, limb: null }),
    'animation/clip/gravity': () => gravity,
    'animation/time-acts/refresh': () => null,
    'project/navigate': () => null,
  })
  await expect.element(screen.getByText(/^Up 2.3\d m from 3 to 12, off at 2-5$/)).toBeVisible()
  await expect.element(screen.getByText('ANIM_Bones_Root_None')).toBeVisible()
  // It only turns about the axis that points up
  await expect.element(screen.getByRole('textbox', { name: 'ANIM_Bones_Exact_Turn', exact: true })).toHaveValue('2')
  await button('Add 0-20').click()
  await expect.element(screen.getByText('ANIM_Gravity_Add_Sent')).toBeVisible()
  expect(sent('project/navigate')).toEqual(['tae/addevent/x'])
  await button('ANIM_Gravity_Check_Again').click()
  await expect.element(button('Add 0-20')).toBeVisible()
})
