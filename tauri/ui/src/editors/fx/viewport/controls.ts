import type { ProjectApi } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import type { LiveSettings } from '$lib/settings'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { run } from '../ui/shared.svelte'

export const l = (name: string, ...args: unknown[]) => t('FX_PreviewTool_' + name, ...args)

export const filters = {
  Billboards: 'FxEditor_Viewport_Display_Billboards',
  Screen_Effects: 'FxEditor_Viewport_Display_Screen_Effects',
  Lens_Flares: 'FxEditor_Viewport_Display_Lens_Flares',
  Gpu_Particles: 'FxEditor_Viewport_Display_Gpu_Particles',
  Models: 'FxEditor_Viewport_Display_Models',
  Lights: 'FxEditor_Viewport_Display_Lights',
  Light_Markers: 'FxEditor_Viewport_Display_Light_Markers',
  Particles: 'FxEditor_Viewport_Display_Particle_Markers',
  Shapes: 'FxEditor_Viewport_Display_Emitter_Shapes',
  Axes: 'FxEditor_Viewport_Display_Node_Axes',
} as const

export const switches = [
  'FxEditor_Viewport_Auto_Frame',
  'FxEditor_Live_Preview',
  'FxEditor_Preview_Motion_Follow',
  'FxEditor_Preview_Effect_Forces',
  'FxEditor_Preview_Wind',
  'FxEditor_Playback_Loop',
  ...Object.values(filters),
] as const

type Switch = (typeof switches)[number]

/** Both entry points must take back the in-flight curve edit when live preview is turned off. */
export function changeSwitch(
  api: ProjectApi,
  view: number,
  key: Switch,
  value: boolean,
  save: (values: Partial<Pick<Settings, Switch>>) => void,
) {
  if (key === 'FxEditor_Live_Preview' && !value) run(api.call('live/cancel', { editor: 'fx', view }))
  save({ [key]: value })
}

export function previewMenu(api: ProjectApi, view: number, settings: LiveSettings): MenuItem[] {
  function check(name: string, key: Switch, label = l(name)): MenuItem {
    return {
      label,
      tip: l(name + '_TT'),
      checked: settings.value?.[key] ?? false,
      onselect: () => changeSwitch(api, view, key, !settings.value?.[key], (values) => run(settings.change(values))),
    }
  }
  return [
    check('Auto_Frame', 'FxEditor_Viewport_Auto_Frame', t('FX_Cog_Auto_Frame')),
    check('Live_Preview', 'FxEditor_Live_Preview'),
    check('Loop', 'FxEditor_Playback_Loop'),
    '-',
    {
      label: t('FX_Cog_Effect_Display_Menu'),
      items: Object.entries(filters).map(([name, key]) => check('Display_' + name, key)),
    },
    {
      label: l('Forces_Header'),
      tip: l('Forces_Header_TT'),
      items: [check('Effect_Forces', 'FxEditor_Preview_Effect_Forces'), check('Wind', 'FxEditor_Preview_Wind')],
    },
  ]
}

export function externalName(id: number) {
  const names: Record<number, string> = {
    0: 'Terminate',
    1: 'Precipitation',
    2: 'TimeOfDay',
    10000: 'Blood',
  }
  return t('FX_External_' + (names[id] ?? 'Id'), id)
}
