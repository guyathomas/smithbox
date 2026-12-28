<!-- The shadows of the sun. -->
<script lang="ts">
  import Part from '../Part.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingChoice from '../SettingChoice.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { round, text, type About } from './about'
  import Extra from './Extra.svelte'

  const { about }: { about: About } = $props()

  const settings = $derived(about.settings)
  const isOff = $derived(!settings.value?.Viewport_Shadows)
  const ends = $derived(about.look?.shadowEnds ?? [])
</script>

<Part title={text('Section_Shadow_Map')} tip={text('Section_Shadow_Map_TT')}>
  <SettingCheck {settings} name="Viewport_Shadows" text="VIEWPORT_Rendering_Shadows" />
  <SettingChoice
    {settings}
    name="Viewport_Shadow_Resolution"
    text="VIEWPORT_Rendering_Shadow_Resolution"
    options={[1024, 2048, 4096].map((value) => ({ value, label: String(value) }))}
    disabled={isOff}
  />
  <SettingNumber
    {settings}
    name="Viewport_Shadow_Strength"
    text="VIEWPORT_Rendering_Shadow_Strength"
    range={{ min: 0, max: 1, step: 0.01 }}
    disabled={isOff}
  />
  <SettingNumber
    {settings}
    name="Viewport_Shadow_Bias_Scale"
    text="VIEWPORT_Rendering_Shadow_Bias_Scale"
    range={{ min: 0, max: 8, step: 0.05 }}
    disabled={isOff}
  />
  <SettingCheck
    {settings}
    name="Viewport_Shadows_Use_Msb_Flags"
    text="VIEWPORT_Rendering_Shadows_Msb_Flags"
    disabled={isOff}
  />
</Part>
<Extra {settings} kind="Status">
  <p>
    {ends.length > 0
      ? text('Shadow_Active', ends.length, ends.map((end) => round(end, 1)).join(', '))
      : text('Shadow_Inactive')}
  </p>
</Extra>
