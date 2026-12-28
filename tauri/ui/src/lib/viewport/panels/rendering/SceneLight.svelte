<!-- The light that the settings give the scene. -->
<script lang="ts">
  import { RangeField, t } from '$lib/kit'
  import type { Vector3 } from '../../../../bindings/sb-settings/settings'
  import Part from '../Part.svelte'
  import Row from '../Row.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingColor from '../SettingColor.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { text, type About } from './about'

  const { about }: { about: About } = $props()

  const settings = $derived(about.settings)
  const isFromMap = $derived(about.look?.isLitByMap ?? false)
  const hasLamp = $derived(settings.value?.Viewport_Camera_Light ?? false)
  const axes = ['X', 'Y', 'Z'] as const

  const turn = (direction: Vector3) => settings.change({ Viewport_Scene_Light_Direction: direction })
</script>

<Part title={text('Section_Sun')} tip={text('Section_Sun_TT')}>
  {#if isFromMap}<p>{t('VIEWPORT_Menubar_Scene_Sun_From_Map')}</p>{/if}
  {#if settings.value}
    {const direction = $derived(settings.value.Viewport_Scene_Light_Direction)}
    {const name = $derived(t('VIEWPORT_Menubar_Scene_Light_Direction'))}
    {#each axes as axis (axis)}
      <Row label="{name} {axis}" tip={t('VIEWPORT_Menubar_Scene_Light_Direction_TT')}>
        <RangeField
          value={direction[axis]}
          range={{ min: -1, max: 1, step: 0.01 }}
          label="{name} {axis}"
          live
          bare
          disabled={isFromMap}
          onchange={(value) => turn({ ...direction, [axis]: value })}
        />
      </Row>
    {/each}
  {/if}
  <SettingColor {settings} name="Viewport_Scene_Sun_Color" text="VIEWPORT_Rendering_Sun_Color" disabled={isFromMap} />
  <SettingNumber
    {settings}
    name="Viewport_Scene_Sun_Intensity"
    text="VIEWPORT_Rendering_Sun_Intensity"
    range={{ min: 0, max: 5, step: 0.01 }}
    disabled={isFromMap}
  />
</Part>
<Part title={text('Section_Multipliers')} tip={text('Section_Multipliers_TT')}>
  <SettingNumber
    {settings}
    name="Viewport_Scene_Direct_Light_Mult"
    text="VIEWPORT_Menubar_Scene_Direct_Light_Mult"
    range={{ min: 0, max: 3, step: 0.01 }}
  />
  <SettingNumber
    {settings}
    name="Viewport_Scene_Indirect_Light_Mult"
    text="VIEWPORT_Menubar_Scene_Indirect_Light_Mult"
    range={{ min: 0, max: 3, step: 0.01 }}
  />
  <SettingNumber
    {settings}
    name="Viewport_Scene_Brightness"
    text="VIEWPORT_Menubar_Scene_Light_Brightness"
    range={{ min: 0, max: 5, step: 0.01 }}
  />
</Part>
<Part title={text('Section_Camera_Light')} tip={text('Section_Camera_Light_TT')}>
  <SettingCheck {settings} name="Viewport_Camera_Light" text="VIEWPORT_Rendering_Camera_Light" />
  <SettingColor
    {settings}
    name="Viewport_Camera_Light_Color"
    text="VIEWPORT_Rendering_Camera_Light_Color"
    disabled={!hasLamp}
  />
  <SettingNumber
    {settings}
    name="Viewport_Camera_Light_Intensity"
    text="VIEWPORT_Rendering_Camera_Light_Intensity"
    range={{ min: 0, max: 50, step: 0.1 }}
    disabled={!hasLamp}
  />
  <SettingNumber
    {settings}
    name="Viewport_Camera_Light_Range"
    text="VIEWPORT_Rendering_Camera_Light_Range"
    range={{ min: 1, max: 100 }}
    disabled={!hasLamp}
  />
</Part>
