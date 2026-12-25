import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { AnimationState, OpenAnimationsState } from '../../bindings/ed-animation/bank'
import type {
  AnimationClipDetails,
  AnimationClipLinks,
  AnimationClipsState,
  RetimeOffer,
  SelectedAnimationClip,
} from '../../bindings/ed-animation/page'
import Panel from '../hkx/Panel.test.svelte'
import Clip from './tools/Clip.svelte'
import Clips from './ui/Clips.svelte'
import Models from './ui/Models.svelte'

setTexts({
  ANIM_Characters_Open_Failed: '{0} failed: {1}',
  ANIM_Clips_Count: '{0} clips',
  ANIM_Clips_Count_Batch: '{0} clips, {1} picked',
  ANIM_Clips_New_Marker: '(new)',
  ANIM_Op_Trim_Button: 'Trim {0}-{1}',
  ANIM_Op_Retime_Button: 'Retime to {0} (x{1})',
  ANIM_Op_Speed_Warning: 'Turns {0}, then {1}',
  ANIM_Op_Splice_Button: 'Append {0}',
  ANIM_Range_Retime_Button: 'Range {0}-{1} to {2}',
  ANIM_Range_Remove: 'Remove {0}-{1}',
  ANIM_Smooth_Apply: 'Smooth {0}-{1}',
  ANIM_New_Id_Create_Button: 'Create {0}',
})

const open: OpenAnimationsState = {
  doc: 3,
  name: 'c2050',
  kind: 'Character',
  set: 'c2050',
  bones: 60,
  binders: [],
  unexportedBinders: [],
  deleted: [],
  unsaved: false,
  selected: 1,
  version: 1,
}
const state: AnimationState = { supported: true, usesAssets: false, open, wanted: null }
const selected: SelectedAnimationClip = {
  id: 1,
  name: 'a000_003000',
  binder: '/chr/c2050.anibnd.dcx',
  state: 'As in the anibnd',
  isNew: false,
  edited: false,
  hasTimeAct: true,
}
const clips: AnimationClipsState = { count: 3, batch: [], knowsUse: true, selected }
const details: AnimationClipDetails = {
  version: 1,
  frames: 31,
  duration: 1,
  frameDuration: 1 / 30,
  tracks: 50,
  additive: false,
  rootMotion: true,
  rootFrames: false,
  keys: 0,
  keyBones: 0,
  layers: 1,
  activeLayer: 'Base',
  largestStep: 100,
  unpaired: [],
}
const links: AnimationClipLinks = {
  register: 'behavior/register/c2050/3000',
  registerRefusal: null,
  timeAct: 'tae/select/c2050/3000',
  makeEntry: null,
  knowsTimeActs: true,
}
const row = (id: number, name: string, ...more: string[]) => ({ id, cells: [name, ...more] })

let project = 8800
async function setup(of: Component<Record<string, never>>, handlers: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'animation/models': [row(1, 'c2050', 'Dog'), row(2, 'c5000', 'Old Friend')],
    'animation/clip-list': [
      row(1, 'a000_003000', 'Bite', '', '', '/chr/c2050.anibnd.dcx', 'Saved', '3000', '1'),
      row(2, 'a000_003001', '', '1', '*', '/chr/c2050.anibnd.dcx', 'New', '3001', ''),
      row(3, 'a000_003002', '', '', '+', '/chr/c2050.anibnd.dcx', 'Edited', '3002', ''),
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'animation/state': () => state,
    'animation/clips/state': () => clips,
    'animation/model-row': () => 1,
    'animation/assets': () => ({ names: [], done: false }),
    'animation/wanted/dismiss': () => null,
    'animation/clip/details': () => details,
    'animation/clip/retime': () => null,
    'animation/clip/links': () => links,
    'animation/clip/operate': () => null,
    'settings/get': () => ({}),
    ...handlers,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel: 'animation/tools' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => mock.emit({ kind: 'doc-changed', project: id, docs: [3] } as never)
  return { mock, sent, changed, lists, id }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name, exact: true })
const type = async (name: string, at: number, text: string) => {
  await screen.getByRole('textbox', { name, exact: true }).nth(at).fill(text)
  await userEvent.keyboard('{Enter}')
}

test('unsaved work is asked about before another model is opened', async () => {
  let now: AnimationState = { ...state, open: { ...open, unsaved: true }, wanted: { name: 'c5000', clip: 'a0' } }
  const dismiss = () => {
    now = { ...now, wanted: null }
    return null
  }
  const { sent, mock, id } = await setup(Models, {
    'animation/state': () => now,
    'animation/wanted/dismiss': dismiss,
    'animation/open': () => null,
  })
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  await expect.poll(() => sent('animation/wanted/dismiss')).toEqual([{ name: 'c5000' }])
  expect(sent('animation/open')).toEqual([])

  now = { ...now, wanted: { name: 'c5000', clip: null } }
  mock.emit({ kind: 'view-changed', project: id, editor: 'animation', view: 0, change: 'Active' })
  await button('ANIM_Discard_Discard').click()
  await expect.poll(() => sent('animation/open')).toEqual([{ name: 'c5000', kind: null, discard: true, clip: null }])
})

test('a model that cannot be opened says why, and objects are looked for once', async () => {
  let wanted: AnimationState['wanted'] = { name: 'c5000', clip: null }
  const { sent } = await setup(Models, {
    'animation/state': () => ({ ...state, wanted }),
    'animation/wanted/dismiss': () => {
      wanted = null
      return null
    },
    'animation/open': () => {
      throw new ApiError({ code: 'NotFound', message: 'No clips', details: null })
    },
    'animation/assets/scan': () => null,
  })
  await expect.element(screen.getByRole('alert')).toHaveTextContent('c5000 failed: No clips')
  expect(sent('animation/open')).toHaveLength(1)
  expect(sent('animation/assets/scan')).toHaveLength(0)
  await screen.getByRole('tab', { name: 'ANIM_Tab_Objects' }).click()
  await expect.poll(() => sent('animation/assets/scan')).toHaveLength(1)
  await screen.getByRole('tab', { name: 'ANIM_Tab_Characters' }).click()
  await screen.getByRole('tab', { name: 'ANIM_Tab_Objects' }).click()
  expect(sent('animation/assets/scan')).toHaveLength(1)
})

test('clips show their state and get another name', async () => {
  const { sent } = await setup(Clips, {
    'animation/clips/state': () => ({ ...clips, batch: [1, 2] }),
    'animation/clip/free-name': () => 'a000_003003',
    'animation/clip/name-problem': (args) => ((args as { name: string }).name === 'x' ? 'Bad name' : null),
    'animation/clip/duplicate': () => 4,
  })
  await expect.element(screen.getByText('3 clips, 2 picked')).toBeVisible()
  await expect.element(screen.getByText('a000_003001 (new) *')).toBeVisible()
  await expect.element(screen.getByText('a000_003002 +')).toBeVisible()
  await button('ANIM_Clips_Duplicate').click()
  const field = screen.getByRole('textbox', { name: 'ANIM_Clips_Duplicate_Text' })
  await expect.element(field).toHaveValue('a000_003003')
  await field.fill('x')
  await expect.element(screen.getByText('Bad name').first()).toBeVisible()
  await expect.element(button('ANIM_Clips_Prompt_Apply')).toHaveAttribute('aria-disabled', 'true')
  await field.fill('a000_003010')
  await button('ANIM_Clips_Prompt_Apply').click()
  await expect.poll(() => sent('animation/clip/duplicate')).toEqual([{ clip: 1, name: 'a000_003010' }])
})

test('the fields of the Clip tool follow each other and begin again after a step', async () => {
  let now = details
  const { sent, changed } = await setup(Clip, { 'animation/clip/details': () => now })
  await expect.element(button('Retime to 31 (x1)')).toHaveAttribute('aria-disabled', 'true')
  await type('ANIM_Op_Speed', 0, '2')
  await expect.element(screen.getByText('Turns 100, then 200')).toBeVisible()
  await expect.element(button('Retime to 16 (x2)')).toBeEnabled()
  await type('ANIM_Op_Frames', 0, '61')
  await button('Retime to 61 (x0.5)').click()
  await type('ANIM_Op_Trim_First', 0, '10')
  await button('Trim 10-30').click()
  await type('ANIM_Op_Trim_Last', 1, '10')
  await type('ANIM_Range_Length', 0, '20')
  await button('Range 0-10 to 20').click()
  await expect
    .poll(() => sent('animation/clip/operate').map((args) => (args as { operation: object }).operation))
    .toEqual([
      { kind: 'Retime', frames: 61 },
      { kind: 'Trim', first: 10, last: 30 },
      { kind: 'RetimeRange', first: 0, last: 10, length: 20 },
    ])
  // The range is what it became, and the first frame can't be taken out
  await expect.element(button('Remove 0-20')).toHaveAttribute('aria-disabled', 'true')
  now = { ...details, version: 2, frames: 41 }
  changed()
  await expect.element(button('Trim 0-40')).toBeVisible()
  await expect.element(button('Range 0-20 to 20')).toBeVisible()
})

test('smoothing needs bones, and an appended clip has to fit', async () => {
  const { sent } = await setup(Clip, {
    'animation/clips': () => ({
      version: 1,
      clips: [1, 2].map((id) => ({
        ...{ id, name: `a000_00300${id}`, animation: id, binder: '', isNew: false, edited: false },
        ...{ unsaved: false, unexported: false, hasTimeAct: true, used: true },
      })),
    }),
    'animation/clip/append-problem': () => 'Other bones',
  })
  await expect.element(button('Smooth 0-30')).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('checkbox', { name: 'ANIM_Smooth_Selected' }).click()
  await button('Smooth 0-30').click()
  const operation = { kind: 'Smooth', first: 0, last: 30, radius: 3, root: false, bones: null }
  await expect.poll(() => sent('animation/clip/operate')).toEqual([{ clip: 1, operation }])

  await screen.getByRole('combobox', { name: /^ANIM_Op_Splice_Clip/ }).click()
  // Not behind itself
  expect(screen.getByRole('option', { name: 'a000_003001' }).elements()).toHaveLength(0)
  await screen.getByRole('option', { name: 'a000_003002' }).click()
  await expect.element(screen.getByText('Other bones')).toBeVisible()
  await expect.element(button('Append a000_003002')).toHaveAttribute('aria-disabled', 'true')
})

test('the time act gets the new timing and an entry', async () => {
  let offer: RetimeOffer | null = { text: 'Its events are old', tip: null, link: 'tae/retimemap/x', refusal: null }
  const { sent } = await setup(Clip, {
    'animation/clip/retime': () => offer,
    'animation/clip/retime/dismiss': () => {
      offer = null
      return null
    },
    'animation/clips/state': () => ({ ...clips, selected: { ...selected, isNew: true, hasTimeAct: false } }),
    'animation/clip/links': () => ({
      ...links,
      timeAct: null,
      makeEntry: { link: 'tae/copyanim/x', template: 'a000_000000', templateHasEntry: true },
    }),
    'project/navigate': () => null,
  })
  await expect.element(screen.getByText('Its events are old')).toBeVisible()
  await button('ANIM_Retime_Events_Apply').click()
  await expect.element(screen.getByText('ANIM_Retime_Events_Sent')).toBeVisible()
  await button('ANIM_Time_Act_Entry_Make').click()
  await expect.element(screen.getByText('ANIM_Time_Act_Entry_Sent')).toBeVisible()
  expect(sent('project/navigate')).toEqual(['tae/retimemap/x', 'tae/copyanim/x'])
  expect(sent('animation/clip/retime/dismiss')).toEqual([{ clip: 1 }])
})

test('a new ID that is taken says so', async () => {
  const { sent } = await setup(Clip, {
    'animation/clip/name-problem': (args) => ((args as { name: string }).name === 'a000_003001' ? 'Taken' : null),
    'animation/clip/duplicate': () => 4,
  })
  await type('ANIM_New_Id_Name', 0, 'a000_003001')
  await button('Create a000_003001').click()
  await expect.element(screen.getByText('Taken').first()).toBeVisible()
  await type('ANIM_New_Id_Name', 0, 'a000_004000')
  await button('Create a000_004000').click()
  await expect.poll(() => sent('animation/clip/duplicate')).toEqual([{ clip: 1, name: 'a000_004000' }])
})
