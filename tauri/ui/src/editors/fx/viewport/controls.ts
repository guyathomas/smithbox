import { t } from '$lib/kit'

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

export function externalName(id: number) {
  const names: Record<number, string> = {
    0: 'Terminate',
    1: 'Precipitation',
    2: 'TimeOfDay',
    10000: 'Blood',
  }
  return t('FX_External_' + (names[id] ?? 'Id'), id)
}
