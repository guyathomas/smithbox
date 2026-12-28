<!-- What the materials show, the wind, and how much grass there is. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import type { CheckKey } from '../keys'
  import Part from '../Part.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { text, type About } from './about'

  const { about }: { about: About } = $props()

  const settings = $derived(about.settings)
  /** Editor mode leaves out most of it. */
  const isEditorMode = $derived(settings.value?.Viewport_Render_Mode !== 1)

  type Check = [name: CheckKey, text: string, alsoInEditorMode?: boolean]
  const groups: [string, Check[]][] = [
    [
      'Animation',
      [
        ['Viewport_Enable_Material_Animation', 'Animation'],
        ['Viewport_Material_Wind', 'Wind'],
        ['Viewport_Material_Vertex_Animation', 'Vertex_Animation'],
        ['Viewport_Material_Sway', 'Sway'],
        ['Viewport_Material_Birds', 'Birds'],
      ],
    ],
    [
      'Surface_Features',
      [
        ['Viewport_Material_Layer_Blending', 'Layer_Blending', true],
        ['Viewport_Material_Overlays', 'Overlays'],
        ['Viewport_Material_Magma', 'Magma'],
        ['Viewport_Material_Emissive', 'Emissive'],
        ['Viewport_Material_UV_Scroll', 'UV_Scroll'],
      ],
    ],
    [
      'Shader_Types',
      [
        ['Viewport_Material_Unlit', 'Unlit', true],
        ['Viewport_Material_Water', 'Water', true],
        ['Viewport_Material_Fur', 'Fur', true],
      ],
    ],
  ]
</script>

{#if isEditorMode}<p>{text('Materials_Game_Mode_Only')}</p>{/if}
{#each groups as [group, checks] (group)}
  <Part title={text(`Section_${group}`)} tip={text(`Section_${group}_TT`)}>
    {#each checks as [name, key, alsoInEditorMode] (name)}
      <SettingCheck
        {settings}
        {name}
        text="VIEWPORT_Menubar_Setting_Material_{key}"
        disabled={isEditorMode && !alsoInEditorMode}
      />
    {/each}
  </Part>
{/each}
<Part title={text('Section_Wind')} tip={text('Section_Wind_TT')}>
  <SettingNumber
    {settings}
    name="Viewport_Wind_Strength"
    text="VIEWPORT_Menubar_Setting_Wind_Strength"
    range={{ min: 0, max: 5, step: 0.05 }}
    disabled={isEditorMode}
  />
  <SettingNumber
    {settings}
    name="Viewport_Wind_Direction"
    text="VIEWPORT_Menubar_Setting_Wind_Direction"
    range={{ min: 0, max: 360 }}
    disabled={isEditorMode}
  />
</Part>
<Part title={text('Section_Display')} tip={text('Section_Display_TT')}>
  <!-- Each change builds the grass again -->
  <SettingNumber
    {settings}
    name="MapEditor_Grass_Density"
    text="VIEWPORT_Rendering_Grass_Density"
    range={{ min: 0.1, max: 4, step: 0.05 }}
    late
  />
  <SettingNumber
    {settings}
    name="Viewport_Collision_Opacity"
    text="PREF_Viewport_Collision_Opacity"
    range={{ min: 0, max: 1, step: 0.01 }}
  />
</Part>
