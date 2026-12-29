import type { ProjectApi } from '$lib/api'
import { afterSelecting, t, type MenuItem } from '$lib/kit'
import { defineShortcuts, openTool, settingsOf, type Shortcut } from '$lib/shell'
import type { Axis, Operation } from '../../../bindings/ed-maptools/transform'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { item } from '../../map/ui/menus'
import { run } from '../../map/ui/shared.svelte'

export const l = (key: string, ...args: unknown[]) => t('MAP_Transform_' + key, ...args)
export const title = (key: string) => t('MAP_ToolWindow_' + key)
export const axes = ['X', 'Y', 'Z'] as const
export const steps = [0, 1, 2, 3, 4] as const
export const position = 'MapEditor_Selection_Position_Increment'
export const rotation = 'Toolbar_Rotate_Increment'
export const discrete = 'MapEditor_Selection_Position_Increment_DiscreteApplication'
export const positionIndex = 'MapEditor_Selection_Position_IncrementType'
export const rotationIndex = 'Toolbar_Rotate_IncrementType'

/** As in change::increment, an invalid index uses the first configured step. */
export function increment(settings: Settings, prefix: typeof position | typeof rotation) {
  const index = settings[prefix === rotation ? rotationIndex : positionIndex]
  return settings[`${prefix}_${steps[index] ?? 0}`]
}

export function next(index: number, backwards = false) {
  return (index + (backwards ? 4 : 1)) % 5
}

export function numeric(text: string, integer = false, min?: number) {
  const value = Number(text)
  if (!text.trim() || !Number.isFinite(Math.fround(value))) throw new Error(l('Invalid'))
  if (integer && (!Number.isInteger(value) || value < -2147483648 || value > 2147483647)) throw new Error(l('Integer'))
  if (min !== undefined && value < min) throw new Error(l('Min', min))
  return value
}

export type Keys<T> = { [K in keyof Settings]: Settings[K] extends T ? K : never }[keyof Settings]

export function move(axis: Axis, negative: boolean, turn: boolean): Operation {
  return turn ? { Rotate: { axis, negative } } : { Translate: { axis, negative } }
}

export async function replicate(api: ProjectApi, view: number) {
  const { objects } = await api.call('map/selection', { view })
  if (objects.length) await api.call('map/object/replicate', { objects })
}

export async function assign(api: ProjectApi, view: number) {
  const result = await api.startTask('map/transform/below', view).done
  return result.missing.length ? l('Missing', result.changed, result.missing.join(', ')) : l('Assigned', result.changed)
}

export function install(api: ProjectApi, current: () => number) {
  const cfg = settingsOf([positionIndex, rotationIndex, discrete])
  function cycle(key: typeof positionIndex | typeof rotationIndex, back = false) {
    cfg.set({ [key]: next(cfg.values[key] ?? 0, back) })
  }
  function invoke(action: Operation) {
    run(afterSelecting(() => api.call('map/transform/change', { view: current(), action })))
  }
  const repeat = () => !cfg.values[discrete]
  const shortcut = (id: Shortcut['id'], fn: () => unknown): Shortcut => ({ id, context: 'map', run: fn })
  const keys: Shortcut[] = [
    shortcut('MapEditor_Position_Increment_Cycle_Type', () => cycle(positionIndex)),
    shortcut('MapEditor_Rotation_Increment_Cycle_Type', () => cycle(rotationIndex)),
    shortcut('MapEditor_Rotation_Increment_Cycle_Type_Backwards', () => cycle(rotationIndex, true)),
    shortcut('MapEditor_Position_Increment_Toggle_Discrete_Mode', () => cfg.set({ [discrete]: repeat() })),
    shortcut('MapEditor_Rotate_Fixed_Angle', () => invoke('Fixed')),
    shortcut('MapEditor_Reset_Rotation', () => invoke('Zero')),
    shortcut('Pull', () => invoke('Pull')),
    shortcut('MapEditor_Scramble', () => invoke('Scramble')),
    shortcut('MapEditor_Replicate', () => run(afterSelecting(() => replicate(api, current())))),
  ]
  for (const axis of axes) {
    for (const negative of [false, true]) {
      keys.push({
        id: `MapEditor_Position_Increment_${negative ? 'Negative' : 'Positive'}_${axis}`,
        context: 'map',
        repeat,
        run: () => invoke(move(axis, negative, false)),
      })
      if (axis !== 'Z')
        keys.push(
          shortcut(`MapEditor_Rotate_${negative ? 'Minus_' : ''}${axis}_Axis`, () =>
            invoke(move(axis, negative, true)),
          ),
        )
    }
  }
  defineShortcuts(keys)
  return (disabled: boolean | string, part = false): MenuItem[] => [
    {
      label: title('Transform'),
      items: [
        item('MAP_ToolWindow_Transform', () => openTool('map/transform')),
        item('MAP_ToolWindow_Duplicate', () => openTool('map/duplicate')),
        item('MAP_ToolWindow_Property_Actions', () => openTool('map/property-actions')),
        '-',
        item('MAP_ToolWindow_Pull_To_Camera', () => invoke('Pull'), { disabled, shortcut: 'Pull' }),
        item(
          'MAP_SnapToFloor_Apply',
          () =>
            run(
              afterSelecting(async () => {
                const result = await api.startTask('map/transform/snap', { view: current(), preview: false }).done
                if (!result.snapped) throw new Error(t('MAP_SnapToFloor_Preview_NoHit'))
              }),
            ),
          { disabled, tip: t('MAP_SnapToFloor_Apply_TT') },
        ),
        item('MAP_ToolWindow_Scramble', () => invoke('Scramble'), { disabled, shortcut: 'MapEditor_Scramble' }),
        item('MAP_ToolWindow_Replicate', () => run(afterSelecting(() => replicate(api, current()))), {
          disabled,
          shortcut: 'MapEditor_Replicate',
        }),
        ...(part
          ? [
              item(
                'MAP_AssignCollisionBelow',
                () =>
                  run(
                    afterSelecting(async () => {
                      const result = await api.startTask('map/transform/below', current()).done
                      if (result.missing.length)
                        throw new Error(l('Missing', result.changed, result.missing.join(', ')))
                    }),
                  ),
                { tip: t('MAP_AssignCollisionBelow_TT') },
              ),
            ]
          : []),
      ],
    },
  ]
}
