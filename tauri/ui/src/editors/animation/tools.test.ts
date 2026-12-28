import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { AnimationState } from '../../bindings/ed-animation/bank'
import type { FbxFile, FbxOfClip, FbxTake } from '../../bindings/ed-animation/fbx'
import type { AnimationTimeline } from '../../bindings/ed-animation/keying'
import type { AnimationClipsState } from '../../bindings/ed-animation/page'
import type { RetargetMap, RetargetPreset } from '../../bindings/ed-animation/retarget'
import type { AnimationLayers, AnimationTransition } from '../../bindings/ed-animation/tools'
import Panel from '../hkx/Panel.test.svelte'
import Batch from './tools/Batch.svelte'
import Constraints from './tools/Constraints.svelte'
import Fbx from './tools/Fbx.svelte'
import { ConstraintForm } from './tools/forms.svelte'
import Layers from './tools/Layers.svelte'
import Poses from './tools/Poses.svelte'
import Retarget from './tools/Retarget.svelte'
import RootMotion from './tools/RootMotion.svelte'
import Transition from './tools/Transition.svelte'
import { Clock } from './ui/player.svelte'

setTexts({
  ANIM_Constraints_Child_Of_Button: '{0} follows {1} {2}-{3}',
  ANIM_Constraints_Aim_Button: '{0} aims at {1} {2}-{3}',
  ANIM_Batch_Speed_Button: 'Speed {0} on {1}',
  ANIM_Batch_Root_Button: 'Scale {0}',
  ANIM_Batch_Paste_Button: 'Paste {0} at {1}',
  ANIM_Batch_Weight_Button: 'Weight of {0} {1} on {2}',
  ANIM_Poses_Apply: 'Put {0} at {1}',
  ANIM_Transition_Play: 'Play after {0}',
  ANIM_Retarget_Vanilla_Label: '{0} (vanilla)',
  ANIM_Retarget_Same_Set: 'Same as {0}',
  ANIM_Retarget_Auto_Scale: 'Fit ({0})',
  ANIM_Retarget_Run: 'Retarget {0}',
  ANIM_Retarget_Run_Into: 'Retarget into {0}',
  ANIM_Retarget_Pick_Shown: 'Pick {0} shown',
  ANIM_Retarget_Clear_Picks: 'Clear {0}',
  ANIM_Fbx_Export_Button: 'Export {0}',
  ANIM_Fbx_Batch: '{0} picked',
  ANIM_Fbx_Batch_Button: 'Export {0} clips',
  ANIM_Fbx_Import_Name_Matches: '{0} of {1} match',
  ANIM_Fbx_Import_File_Skeleton: '{0} joints, {1}',
  ANIM_Fbx_Import_Replace: 'Replace {0}',
  ANIM_Fbx_Import_New: 'Import as {0}',
  ANIM_Fbx_Import_All: 'Import all {0}',
  ANIM_Fbx_Reimport: 'Reimport from {0}',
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
const all = [1, 2].map((id) => ({
  ...{ id, name: id === 1 ? 'a000_003000' : 'a000_000000', alias: null, binder: '', isNew: false, edited: false },
}))
const clips: AnimationClipsState = {
  count: 2,
  batch: [],
  knowsUse: true,
  selected: {
    ...{ id: 1, name: 'a000_003000', binder: '', state: '', isNew: false, edited: false, hasTimeAct: true },
  },
}
const timeline = {
  ...{ clip: 1, frames: 31, frameDuration: 1 / 30, layer: null, canPaste: true, events: 'No events' },
  ...{ rows: [], bones: [], marks: [], markNames: [], bars: [], barTips: [], keyFrames: [] },
  selection: { count: 0, ease: { own: null }, default: 'Linear' },
} as unknown as AnimationTimeline
const layers: AnimationLayers = {
  ...{ clip: 1, version: 1, active: 1, selected: 2, sets: [{ name: 'Legs', count: 4 }] },
  layers: [
    { name: 'Base', mute: false, solo: false, used: true, weight: 1, keys: 3, mask: null },
    {
      ...{ name: 'Arms', mute: false, solo: false, used: true, weight: 0.5, keys: 0 },
      mask: { count: 2, root: false, names: ['L_Hand', 'R_Hand'] },
    },
  ],
}

let project = 9300
async function setup(of: Component<Record<string, never>>, handlers: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const mock = mockBackend({
    ...fakeLists({}).handlers,
    'animation/state': () => state,
    'animation/clips/state': () => clips,
    'animation/clips': () => ({ clips: all as never, version: 1 }),
    'animation/timeline': () => timeline,
    'animation/bones/selected': () => [2],
    'animation/bones/select': () => null,
    'animation/layers': () => layers,
    'animation/layers/edit': () => null,
    'animation/layers/live': () => null,
    'animation/batch': () => ({ clips: ['a000_000000', 'a000_003000'], copied: null }),
    'live/cancel': () => null,
    'settings/get': () => ({}),
    'settings/set': () => null,
    ...handlers,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel: 'animation/tools' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const edits = (name: string) => sent(name).map((args) => (args as { edit: object }).edit)
  return { mock, sent, edits, id }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name, exact: true })
const box = (name: string) => screen.getByRole('textbox', { name, exact: true })
const type = async (name: string, text: string) => {
  await box(name).fill(text)
  await userEvent.keyboard('{Enter}')
}
const choose = async (name: RegExp, option: string) => {
  await screen.getByRole('combobox', { name }).click()
  await screen.getByRole('option', { name: option, exact: true }).click()
}

test('a transition is played before the clip, whose frames begin after it', () => {
  const clock = new Clock()
  clock.show(1, 31, 1 / 30)
  clock.seek(12)
  clock.begin({ lead: 10, blend: 4, frames: 41 })
  expect([clock.played, clock.end]).toEqual([0, 40])
  clock.seekPlayed(25)
  expect([clock.played, clock.frame]).toEqual([25, 15])
  clock.begin(undefined)
  expect(clock.end).toBe(30)
})

test('the frames of a constraint are those of the timeline, and fit the clip', () => {
  const form = new ConstraintForm()
  form.show(1, 30, undefined)
  expect([form.range, form.reference]).toEqual([{ first: 0, last: 30 }, 0])
  const picked = { first: 5, last: 9 }
  form.show(1, 30, picked)
  expect([form.range, form.reference]).toEqual([picked, 5])
  // What is typed stays until another range is picked
  form.range = { first: 6, last: 20 }
  form.show(1, 30, picked)
  expect(form.range).toEqual({ first: 6, last: 20 })
  form.show(1, 10, picked)
  expect(form.range).toEqual({ first: 6, last: 10 })
  // The range of a longer clip is not for this one
  form.show(2, 4, picked)
  expect(form.range).toEqual({ first: 0, last: 4 })
})

test('layers are picked, muted, moved, named and masked', async () => {
  const { edits } = await setup(Layers)
  await expect.element(button(/^Arms/)).toHaveAttribute('aria-pressed', 'true')
  await button('Base').click()
  await screen.getByRole('checkbox', { name: 'ANIM_Layers_Mute Arms' }).click()
  await button('ANIM_Layers_Earlier').click()
  await expect.element(button('ANIM_Layers_Later')).toBeDisabled()
  await type('ANIM_Layers_Name', 'Hands')
  await button('ANIM_Layers_Mask_Add').click()
  await choose(/^ANIM_Layers_Mask_From_Set/, 'Legs (4)')
  await screen.getByRole('checkbox', { name: 'ANIM_Layers_Mask_Root' }).click()
  await button('ANIM_Layers_Duplicate').click()
  await expect
    .poll(() => edits('animation/layers/edit'))
    .toEqual([
      { kind: 'Activate', layer: 0 },
      { kind: 'Mute', layer: 1, on: true },
      { kind: 'Move', layer: 1, to: 0 },
      { kind: 'Rename', layer: 1, name: 'Hands' },
      { kind: 'Mask', layer: 1, change: { kind: 'Add' } },
      { kind: 'Mask', layer: 1, change: { kind: 'FromSet', set: 0 } },
      { kind: 'Mask', layer: 1, change: { kind: 'Root', on: true } },
      { kind: 'Duplicate', layer: 1 },
    ])
})

test('a bone follows another one or points somewhere', async () => {
  const { sent } = await setup(Constraints, {
    'animation/constraints': () => ({
      ...{ clip: 1, frames: 31, bone: 2, bones: ['Master', 'Spine', 'L_Hand'] },
      ...{ limb: null, axis: '+X' },
    }),
    'animation/constraints/add': () => null,
  })
  await expect.element(button('L_Hand follows - 0-30')).toBeDisabled()
  await choose(/^ANIM_Constraints_Follow/, 'Spine')
  await button('L_Hand follows Spine 0-30').click()
  await expect.element(button('L_Hand aims at ANIM_Constraints_Point 0-30')).toBeDisabled()
  await type('ANIM_Constraints_Offset Y', '1.5')
  await button('L_Hand aims at ANIM_Constraints_Point 0-30').click()
  const range = { clip: 1, bone: 2, first: 0, last: 30, blend: 3 }
  await expect
    .poll(() => sent('animation/constraints/add'))
    .toEqual([
      { ...range, constraint: { kind: 'ChildOf', bone: 1, reference: 0, keepRotation: true } },
      { ...range, constraint: { kind: 'Aim', target: { bone: null, offset: [0, 1.5, 0] } } },
    ])
})

test('root motion is scaled, or made where there is none', async () => {
  const motion = { clip: 1, version: 1, keys: 0, sources: [{ bone: 1, name: 'Master' }] }
  const travel = { ground: 2, speed: 1, up: 0, turn: 0, rises: false, turns: true }
  let has = true
  const { mock, edits, id } = await setup(RootMotion, {
    'animation/root-motion': () => ({ ...motion, travel: has ? travel : null }),
    'animation/root-motion/edit': () => null,
    'animation/clip/gravity': () => null,
  })
  await expect.element(button('ANIM_Op_Apply')).toBeDisabled()
  await expect.element(button('ANIM_Root_Flatten')).toBeDisabled()
  await type('ANIM_Batch_Root_Ground', '2')
  await button('ANIM_Op_Apply').click()
  await expect.element(box('ANIM_Batch_Root_Ground')).toHaveValue('1')
  await button('ANIM_Root_Remove_Turn').click()
  has = false
  mock.emit({ kind: 'view-changed', project: id, editor: 'animation', view: 0, change: 'Selection' })
  await screen.getByRole('checkbox', { name: 'ANIM_Root_Add_Bone_Vertical' }).click()
  await button('ANIM_Root_Add_Bone_Apply').click()
  await button('ANIM_Root_Add_Path_Apply').click()
  await expect
    .poll(() => edits('animation/root-motion/edit'))
    .toEqual([
      { kind: 'Scale', ground: 2, vertical: 1, turn: 1 },
      { kind: 'RemoveTurn' },
      { kind: 'FromBone', bone: 1, vertical: true, turn: true },
      { kind: 'Path', forward: 1, sideways: 0, upward: 0, turn: 0, ease: 'Linear' },
    ])
})

test('all picked clips are changed at once', async () => {
  const { sent } = await setup(Batch, {
    'animation/batch': () => ({
      clips: ['a000_000000', 'a000_003000'],
      copied: { from: 'a000_000000', frame: 4, count: 3, bones: ['L_Hand'] },
    }),
    'animation/batch/edit': () => null,
  })
  await expect.element(button('Speed 1 on 2')).toBeDisabled()
  await type('ANIM_Op_Speed', '1.5')
  await button('Speed 1.5 on 2').click()
  await type('ANIM_Batch_Paste_Frame', '7')
  await type('ANIM_Batch_Layer', 'Hands')
  await button('Paste 3 at 7').click()
  await type('ANIM_Batch_Weight_Layer', ' Hands ')
  await type('ANIM_Layers_Weight', '0.5')
  await button('Weight of Hands 0.50 on 2').click()
  await expect
    .poll(() => sent('animation/batch/edit'))
    .toEqual([
      { kind: 'Speed', speed: 1.5 },
      { kind: 'Paste', frame: 7, layer: 'Hands' },
      { kind: 'LayerWeight', layer: 'Hands', weight: 0.5 },
    ])
})

test('a pose is saved, picked and put on the clip', async () => {
  const poses = [{ pose: 0, name: 'Fist', from: 'a000_000000', frame: 2, count: 5, bones: ['L_Hand'] }]
  const { sent } = await setup(Poses, {
    'animation/poses': () => ({ count: poses.length, poses }),
    'animation/poses/edit': (args) => {
      if ((args as { kind: string }).kind === 'Save') {
        poses.push({ pose: 1, name: 'Open', from: 'a000_003000', frame: 0, count: 2, bones: [] })
      }
      return null
    },
    'animation/poses/apply': () => null,
  })
  await expect.element(button('Fist (5)')).toBeVisible()
  await expect.element(button('ANIM_Poses_Save_Selected')).toBeDisabled()
  await type('ANIM_Poses_Name_Hint', 'Open')
  // Neither keys nor copied ones
  await expect.element(button('ANIM_Poses_Save_Keyed')).toBeDisabled()
  await expect.element(button('ANIM_Poses_Save_Clipboard')).toBeDisabled()
  await button('ANIM_Poses_Save_Selected').click()
  await expect.element(box('ANIM_Poses_Name_Hint')).toHaveValue('')
  await button('Fist (5)').click()
  await type('ANIM_Poses_Blend', '0.5')
  await button('Put Fist at 0').click()
  await type('ANIM_Poses_Name', 'Closed')
  await button('ANIM_Poses_Delete').click()
  await expect.element(button('ANIM_Poses_Delete')).not.toBeInTheDocument()
  expect(sent('animation/poses/apply')).toEqual([{ clip: 1, pose: 0, frame: 0, blend: 0.5, selected: false }])
  expect(sent('animation/poses/edit')).toEqual([
    { kind: 'Save', name: 'Open', what: { kind: 'Selected', clip: 1, frame: 0 } },
    { kind: 'Rename', pose: 0, name: 'Closed' },
    { kind: 'Delete', pose: 0 },
  ])
})

test('a clip is played after another one', async () => {
  let problem: string | null = null
  const { sent } = await setup(Transition, {
    'animation/transition': (): AnimationTransition => ({
      ...{ problem, lead: 20, blend: 5, frames: 50 },
      jump: problem ? null : { turn: 30, turned: 'Spine', move: 0.1, moved: null },
    }),
  })
  await expect.element(button('Play after -')).toBeDisabled()
  await choose(/^ANIM_Transition_Lead(:|$)/, 'a000_000000')
  await button('Play after a000_000000').click()
  await expect.element(button('ANIM_Transition_Stop')).toBeVisible()
  await button('ANIM_Transition_Stop').click()
  // The blend is shorter than what is played
  problem = 'Other bones'
  await type('ANIM_Transition_Lead_Frames', '4')
  await expect.element(screen.getByText('Other bones')).toBeVisible()
  await expect.element(button('Play after a000_000000')).toBeDisabled()
  expect(sent('animation/transition')[0]).toEqual({ clip: 1, before: 2, frames: 30, blend: 5 })
  expect(sent('animation/transition').at(-1)).toEqual({ clip: 1, before: 2, frames: 4, blend: 3 })
})

// Keep the full sequence of character changes, bone edits and both runs together.
// Its browser interactions can take over 15s on a busy worker.
test('clips of another character are retargeted', { timeout: 30_000 }, async () => {
  const preset: RetargetPreset = {
    ...{ bones: {}, scale: null, rootMotion: true, masterOffset: [0, 0, 0], levelFirstFrame: false },
  }
  const map: RetargetMap = {
    bones: [
      { name: 'Master', depth: 0, source: 0, kind: 'Exact' },
      { name: 'Spine', depth: 1, source: null, kind: 'None' },
    ],
    scale: 1.25,
    template: { tracks: 2, masters: ['Master'], untracked: [] },
  }
  const { sent } = await setup(Retarget, {
    'animation/retarget/sources': () => ({
      projects: [{ guid: 'g1', name: 'Other', game: 'SDT' }],
      games: [{ game: 8, name: 'ER' }],
    }),
    'animation/retarget/open': () => ({
      ...{ game: 8, gameName: 'ER' },
      characters: [
        { id: 'c2050', name: 'Dog' },
        { id: 'c5000', name: null },
      ],
    }),
    'animation/retarget/character': (args) => {
      const { name } = args as { name: string }
      return {
        ...{ name, set: name, bones: ['Master', 'Chest'] },
        clips: [
          { id: 7, name: 'a000_000000', alias: 'Idle', target: 'a000_000000' },
          { id: 8, name: 'a000_003010', alias: null, target: 'a000_003010' },
        ],
      }
    },
    'animation/retarget/preset': () => preset,
    'animation/retarget/preset/save': () => null,
    'animation/retarget/map': () => map,
    'animation/retarget/run': () => null,
  })
  // Its own clips need no retargeting
  await choose(/^ANIM_Retarget_Pick_Character/, 'c2050  Dog')
  await expect.element(screen.getByText('Same as c2050')).toBeVisible()
  await choose(/^ANIM_Retarget_Source/, 'ER (vanilla)')
  await choose(/^ANIM_Retarget_Pick_Character/, 'c5000')

  await choose(/^ANIM_Retarget_Source_Bone Spine/, 'Chest')
  await button('Clear 1').click()
  await screen.getByRole('checkbox', { name: 'Fit (1.250)' }).click()
  await type('ANIM_Retarget_Scale', '2')
  await type('ANIM_Retarget_Master_Offset Y', '0.5')
  const adjusted = { ...preset, scale: 2, masterOffset: [0, 0.5, 0] }
  await expect
    .poll(() => sent('animation/retarget/preset/save').at(-1))
    .toEqual({
      of: { kind: 'Character', game: 8, set: 'c5000' },
      preset: adjusted,
    })

  await screen.getByRole('checkbox', { name: /^a000_000000/ }).click()
  await button('Retarget into a000_003000').click()
  await button('Pick 2 shown').click()
  // Only one clip fits into another one
  await expect.element(button('Retarget into a000_003000')).toBeDisabled()
  await screen.getByRole('radio', { name: 'ANIM_Retarget_Into_Source_Id' }).click()
  await screen.getByRole('radio', { name: 'ANIM_Retarget_Existing_Skip' }).click()
  await button('Retarget 2').click()
  await expect.poll(() => sent('animation/retarget/run').length).toBe(2)
  expect(sent('animation/retarget/run')).toEqual([
    { clips: [7], preset: adjusted, into: { kind: 'Clip', clip: 1 } },
    { clips: [7, 8], preset: adjusted, into: { kind: 'SourceId', template: 1, existing: 'Skip' } },
  ])
})

const ofClip: FbxOfClip = { clip: 1, rootMotion: true, rootBones: ['Master', 'Weapon'], importedFrom: null }
const said = (text: string) => () => ({ text, warns: false })

test('clips are exported to one file or to a folder', async () => {
  let picked: string | null = null
  const { sent } = await setup(Fbx, {
    'animation/fbx/clip': () => ofClip,
    'animation/clips/state': () => ({ ...clips, batch: [1, 2] }),
    'animation/fbx/export': said('Written'),
    'platform/pick-save-path': () => picked,
    'platform/pick-folder': () => '/tmp/clips',
  })
  await button('Export a000_003000').click()
  await expect.poll(() => sent('platform/pick-save-path')).toMatchObject([{ fileName: 'a000_003000.fbx' }])
  expect(sent('animation/fbx/export')).toEqual([])

  picked = '/tmp/walk.fbx'
  await choose(/^ANIM_Fbx_Handedness/, 'ANIM_Fbx_Handedness_FlipX')
  await screen.getByRole('checkbox', { name: 'ANIM_Fbx_Include_Mesh' }).click()
  await button('Export a000_003000').click()
  await expect.element(screen.getByText('Written')).toBeVisible()
  await screen.getByRole('checkbox', { name: 'ANIM_Fbx_Root_Motion' }).click()
  await button('Export 2 clips').click()
  await expect.poll(() => sent('animation/fbx/export').length).toBe(2)
  await choose(/^2 picked/, 'ANIM_Fbx_Batch_Per_Clip')
  await button('Export 2 clips').click()
  await expect.poll(() => sent('animation/fbx/export').length).toBe(3)
  const common = { handedness: 'FlipX', mesh: true }
  expect(sent('animation/fbx/export')).toEqual([
    { ...common, clips: [1], rootMotion: true, to: { kind: 'File', path: '/tmp/walk.fbx' } },
    { ...common, clips: [1, 2], rootMotion: false, to: { kind: 'File', path: '/tmp/walk.fbx' } },
    { ...common, clips: [1, 2], rootMotion: false, to: { kind: 'Folder', path: '/tmp/clips' } },
  ])
})

const fbx: FbxFile = {
  ...{ path: '/tmp/walk.fbx', name: 'walk.fbx', models: 4, frameRate: '30', axes: 'Y up', takes: ['Run', 'Walk'] },
  ...{ rootNodes: ['RootMotion', 'root'], take: 'Walk', rootMotion: 'FromNode', retarget: false },
}
const fbxTake: FbxTake = { matched: 2, tracks: 3, joints: ['Hips', 'Chest'], hasBindPose: true }

test('a take is imported into the clip, a new one, or all of them', async () => {
  const { sent } = await setup(Fbx, {
    'animation/fbx/clip': () => ({
      ...ofClip,
      importedFrom: { file: 'old.fbx', path: '/tmp/old.fbx', take: 'Run' },
    }),
    'platform/pick-file': () => '/tmp/walk.fbx',
    'animation/fbx/open': () => fbx,
    'animation/fbx/take': () => fbxTake,
    'animation/fbx/import': said('Imported'),
    'animation/fbx/reimport': said('Again'),
  })
  await button('Reimport from old.fbx').click()
  await expect.element(screen.getByText('Again')).toBeVisible()
  expect(sent('animation/fbx/reimport')).toEqual([{ clip: 1 }])

  await button('ANIM_Fbx_Import_Open').click()
  await expect.element(screen.getByText('2 of 3 match')).toBeVisible()
  expect(sent('animation/fbx/open')).toEqual([{ path: '/tmp/walk.fbx', clip: 1, handedness: 'FlipZ' }])
  await choose(/^ANIM_Fbx_Import_Root_Node/, 'root')
  await button('Replace a000_003000').click()
  await expect.element(screen.getByText('Imported')).toBeVisible()

  await choose(/^ANIM_Fbx_Import_Take/, 'Run')
  await choose(/^ANIM_Fbx_Import_Root_Motion/, 'ANIM_Fbx_Import_Root_FromBone')
  await choose(/^ANIM_Fbx_Import_Root_Bone/, 'Weapon')
  await choose(/^ANIM_Fbx_Import_Missing/, 'ANIM_Fbx_Import_Missing_RestPose')
  await type('ANIM_New_Id_Name', 'a000_003009')
  await button('Import as a000_003009').click()
  await expect.poll(() => sent('animation/fbx/import').length).toBe(2)
  await button('Import all 2').click()
  await expect.poll(() => sent('animation/fbx/import').length).toBe(3)
  const how = { handedness: 'FlipZ', retarget: false }
  const first = { take: 'Walk', rootMotion: 'FromNode', rootNode: 'root', rootBone: null, missingBones: 'KeepClip' }
  const then = { take: 'Run', rootMotion: 'FromBone', rootNode: null, rootBone: 'Weapon', missingBones: 'RestPose' }
  const common = { clip: 1, preset: null }
  expect(sent('animation/fbx/import')).toEqual([
    { ...common, how: { ...how, ...first }, into: { kind: 'Clip' } },
    { ...common, how: { ...how, ...then }, into: { kind: 'New', name: 'a000_003009' } },
    { ...common, how: { ...how, ...then }, into: { kind: 'AllTakes' } },
  ])
})

test('the file of another skeleton has a bone map of its own', async () => {
  const preset: RetargetPreset = {
    ...{ bones: {}, scale: null, rootMotion: true, masterOffset: [0, 0, 0], levelFirstFrame: false },
  }
  const map: RetargetMap = {
    bones: [
      { name: 'Master', depth: 0, source: 0, kind: 'Manual' },
      { name: 'Spine', depth: 1, source: null, kind: 'None' },
    ],
    ...{ scale: 1.25, template: null },
  }
  let takes = 0
  const { sent } = await setup(Fbx, {
    'animation/fbx/clip': () => ofClip,
    'platform/pick-file': () => '/tmp/walk.fbx',
    'animation/fbx/open': () => ({ ...fbx, takes: ['Walk'], rootNodes: [], rootMotion: 'Keep', retarget: true }),
    'animation/fbx/take': () => (takes++, fbxTake),
    'animation/retarget/preset': () => preset,
    'animation/retarget/preset/save': () => null,
    'animation/fbx/map': () => map,
    'animation/fbx/import': () => {
      throw new ApiError({ code: 'Invalid', message: 'Nothing is mapped', details: null })
    },
  })
  await button('ANIM_Fbx_Import_Open').click()
  await expect.element(screen.getByText('2 joints, ANIM_Fbx_Import_Rest_Bind')).toBeVisible()
  // The bones that it doesn't have rest anyway, and it has no node for root motion
  await expect.element(screen.getByRole('combobox', { name: /^ANIM_Fbx_Import_Missing/ })).not.toBeInTheDocument()
  await choose(/^ANIM_Retarget_Source_Bone Spine/, 'Chest')
  await screen.getByRole('checkbox', { name: 'ANIM_Retarget_Level_First' }).click()
  const changed = { ...preset, bones: { Spine: 'Chest' }, levelFirstFrame: true }
  await expect
    .poll(() => sent('animation/retarget/preset/save').at(-1))
    .toEqual({ of: { kind: 'File', joints: ['Hips', 'Chest'] }, preset: changed })
  await button('Replace a000_003000').click()
  await expect.element(screen.getByText('Nothing is mapped')).toBeVisible()
  expect(sent('animation/fbx/import')).toMatchObject([{ preset: changed, how: { retarget: true, rootNode: null } }])
  expect(takes, 'the take is read once').toBe(1)
})
