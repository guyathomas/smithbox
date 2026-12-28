<!-- The light that the files of maps say. -->
<script lang="ts">
  import { Button, Checkbox, Combo, Select, t } from '$lib/kit'
  import type { DrawBank, DrawRow } from '../../../../bindings/ed-map/rendering'
  import type { NumberKey } from '../keys'
  import Part from '../Part.svelte'
  import Row from '../Row.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingChoice from '../SettingChoice.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { round, text, type About } from './about'
  import BorrowedMap from './BorrowedMap.svelte'
  import Extra from './Extra.svelte'
  import Values from './Values.svelte'

  const { about }: { about: About } = $props()

  const settings = $derived(about.settings)
  const light = $derived(about.light)
  const label = (key: string, ...args: unknown[]) => t(`VIEWPORT_Menubar_Map_Lighting_${key}`, ...args)

  /** Another editor has its own choice of a file. */
  const fileKey = $derived(light?.borrowed ? 'Viewport_Environment_Lighting_File' : 'Viewport_Map_Lighting_File')
  const files = $derived([
    { value: '', label: label('File_Own') },
    ...(light?.gparams?.files ?? []).map((file) => ({ value: file, label: file })),
    ...(light?.gparams?.others ?? []).map((file) => ({ value: file, label: `${file} (${label('File_Other_Areas')})` })),
  ])
  const weather = $derived(settings.value?.Viewport_Map_Lighting_Weather ?? 0)
  const weathers = $derived([
    { value: '0', label: label('Weather_None') },
    ...(light?.gparams?.weathers ?? []).map(({ number, name }) => {
      const digits = String(number).padStart(2, '0')
      return { value: String(number), label: name === null ? digits : `${digits}: ${name}` }
    }),
  ])

  const rowKeys = {
    LightBank: 'Viewport_Map_DrawParam_Light_Row',
    ToneMapBank: 'Viewport_Map_DrawParam_ToneMap_Row',
    ShadowBank: 'Viewport_Map_DrawParam_Shadow_Row',
    ToneCorrectBank: 'Viewport_Map_DrawParam_ToneCorrect_Row',
    FogBank: 'Viewport_Map_DrawParam_Fog_Row',
  } satisfies Record<string, NumberKey>
  const banks = Object.keys(rowKeys) as (keyof typeof rowKeys)[]
  const setRows = (rows: (bank: number) => number) =>
    settings.change(Object.fromEntries(banks.map((bank, index) => [rowKeys[bank], rows(index)])))
  const nameOf = ({ id, name }: DrawRow) => (name ? `${id} ${name}` : String(id))
  const rowsOf = ({ usual, rows }: DrawBank) => {
    const known = rows?.find(({ id }) => id === usual)
    return [
      { value: '-1', label: text('DrawParam_Most_Used', known ? nameOf(known) : usual) },
      ...(rows ?? []).map((row) => ({ value: String(row.id), label: nameOf(row) })),
    ]
  }

  const now = $derived(light?.values[0]?.file)
  const status = $derived(
    !settings.value?.Viewport_Map_Lighting
      ? text('Map_Lighting_Disabled')
      : about.look?.isLitByMap
        ? label('Lit', now ?? '')
        : label('None'),
  )
</script>

<Part title={text('Section_Settings')} tip={text('Section_Map_Lighting_Settings_TT')}>
  <SettingCheck {settings} name="Viewport_Map_Lighting" text="VIEWPORT_Menubar_Map_Lighting_Enable" />
  <SettingNumber
    {settings}
    name="Viewport_Map_Lighting_Exposure_Scale"
    text="VIEWPORT_Menubar_Map_Lighting_Exposure_Scale"
    range={{ min: 0, max: 4, step: 0.01 }}
  />
  <SettingCheck
    {settings}
    name="Viewport_Map_Lighting_Hemi_Inside_Volumes"
    text="VIEWPORT_Menubar_Map_Lighting_Hemi_Inside_Volumes"
  />
  <SettingCheck {settings} name="Viewport_Map_Lighting_Background" text="VIEWPORT_Menubar_Map_Lighting_Background" />
  <SettingCheck
    {settings}
    name="Viewport_Map_Lighting_Model_Lights"
    text="VIEWPORT_Menubar_Map_Lighting_Model_Lights"
    tip={label('Model_Lights_TT', light?.modelSet ?? 1)}
  />
  {#if light?.lightmaps}
    <SettingCheck
      {settings}
      name="Viewport_Map_Lightmaps"
      text="VIEWPORT_Menubar_Map_Lighting_Lightmaps"
      tip={label(light.lightmaps === 'Files' ? 'Lightmaps_TT' : 'Lightmaps_DES_TT')}
    />
    {#if light.lightmaps === 'Files'}
      <SettingNumber
        {settings}
        name="Viewport_Map_Lightmap_Intensity"
        text="VIEWPORT_Menubar_Map_Lighting_Lightmap_Intensity"
        range={{ min: 0, max: 32, step: 0.05 }}
        disabled={!settings.value?.Viewport_Map_Lightmaps}
      />
    {/if}
  {/if}
  {#if light?.drawParams}
    {const { litParts, lights } = $derived(light.drawParams)}
    <SettingCheck {settings} name="Viewport_Post_Tone_Correction" text="VIEWPORT_Rendering_DrawParam_Tone_Correction" />
    <SettingCheck {settings} name="Viewport_Post_Distance_Fog" text="VIEWPORT_Rendering_DrawParam_Distance_Fog" />
    <SettingCheck
      {settings}
      name="Viewport_Map_DrawParam_Env_Lighting"
      text="VIEWPORT_Rendering_DrawParam_Env_Lighting"
    />
    <SettingCheck
      {settings}
      name="Viewport_Map_DrawParam_Point_Lights"
      text="VIEWPORT_Rendering_DrawParam_Point_Lights"
    />
    <SettingCheck {settings} name="Viewport_Map_DrawParam_Per_Part" text="VIEWPORT_Rendering_DrawParam_Per_Part" />
    {#if settings.value?.Viewport_Map_DrawParam_Per_Part}
      <p>
        {settings.value.Viewport_Map_DrawParam_Light_Row >= 0
          ? text('DrawParam_Per_Part_Overridden')
          : text('DrawParam_Per_Part_Counts', litParts, lights)}
      </p>
    {/if}
  {/if}
</Part>

{#if light?.drawParams}
  {const { map, banks: found, selected } = $derived(light.drawParams)}
  <Part title={text('Section_Source')} tip={text('DrawParam_Source_TT')}>
    {#if map === null}
      <p>{text('DrawParam_No_Map')}</p>
    {:else}
      {#each found as bank (bank.name)}
        {const name = $derived(text(`DrawParam_${bank.name}_Row`))}
        {const key = $derived(rowKeys[bank.name as keyof typeof rowKeys])}
        {#if bank.rows}
          {const options = $derived(rowsOf(bank))}
          {const chosen = $derived(String(settings.value?.[key] ?? -1))}
          <Row label={name} tip={text(`DrawParam_${bank.name}_Row_TT`)}>
            <Combo
              value={options.some(({ value }) => value === chosen) ? chosen : '-1'}
              {options}
              label={name}
              onselect={(row) => settings.change({ [key]: Number(row) })}
            />
          </Row>
        {:else}
          <p>{text('DrawParam_No_Bank', bank.param)}</p>
        {/if}
      {/each}
      <div class="buttons">
        <Button
          disabled={!selected}
          tip={selected
            ? text('DrawParam_From_Part_TT', selected.name, ...selected.rows)
            : text('DrawParam_From_Part_None_TT')}
          onclick={() => selected && setRows((bank) => selected.rows[bank] ?? -1)}
        >
          {text('DrawParam_From_Part')}
        </Button>
        <Button tip={text('DrawParam_Most_Used_All_TT')} onclick={() => setRows(() => -1)}>
          {text('DrawParam_Most_Used_All')}
        </Button>
      </div>
    {/if}
  </Part>
{:else if light?.gparams}
  {const { ofCollision } = $derived(light.gparams)}
  <Part title={text('Section_Source')} tip={text('Section_Lighting_Source_TT')}>
    {#if light.borrowed}<BorrowedMap {settings} borrowed={light.borrowed} />{/if}
    {#if light.borrowed && light.borrowed.map === null}
      <p>{text('Environment_No_Map')}</p>
    {:else}
      <Row label={label('File')} tip={label('File_TT')}>
        <Combo
          value={settings.value?.[fileKey] ?? ''}
          options={files}
          label={label('File')}
          onselect={(file) => settings.change({ [fileKey]: file })}
        />
      </Row>
      {#if about.hasMaps}
        <div class="buttons">
          <Button
            disabled={ofCollision === null}
            tip={ofCollision === null ? label('From_Collision_None_TT') : label('From_Collision_TT', ofCollision)}
            onclick={() => ofCollision !== null && settings.change({ Viewport_Map_Lighting_File: ofCollision })}
          >
            {label('From_Collision')}
          </Button>
        </div>
      {/if}
      {#if light.gparams.weathers.length > 0}
        <Row label={label('Weather')} tip={label('Weather_TT')}>
          <Select
            value={String(weather)}
            options={weathers}
            text={String(weather).padStart(2, '0')}
            label={label('Weather')}
            onselect={(number) => settings.change({ Viewport_Map_Lighting_Weather: Number(number) })}
          />
        </Row>
        <SettingCheck
          {settings}
          name="Viewport_Map_Lighting_Weather_Outdoor"
          text="VIEWPORT_Menubar_Map_Lighting_Weather_Outdoor"
          disabled={weather <= 0}
        />
      {/if}
    {/if}
  </Part>
  <Part title={text('Section_Time_Of_Day')} tip={text('Section_Time_Of_Day_TT')}>
    <SettingNumber
      {settings}
      name="Viewport_Map_Lighting_Hours"
      text="VIEWPORT_Menubar_Map_Lighting_Hours"
      range={{ min: 0, max: 24, step: 0.05 }}
    />
    {#if light.times.length > 0}
      <div class="buttons">
        {#each light.times as { hours, name }, index (index)}
          <Button
            tip={label('Timezone_TT', hours, index)}
            onclick={() => settings.change({ Viewport_Map_Lighting_Hours: hours })}
          >
            {name}
          </Button>
        {/each}
      </div>
    {/if}
    {#if light.canFollowTime}
      <SettingCheck
        {settings}
        name="Viewport_Map_Lighting_Follow_Bakes"
        text="VIEWPORT_Menubar_Map_Lighting_Follow_Bakes"
      />
      <SettingCheck
        {settings}
        name="Viewport_Map_Lighting_Load_All_Bakes"
        text="VIEWPORT_Menubar_Map_Lighting_Load_All_Bakes"
        disabled={!settings.value?.Viewport_Map_Lighting_Follow_Bakes}
      />
    {/if}
  </Part>
{/if}

<Extra {settings} kind="Debug" isOn={!!settings.value?.Viewport_Lighting_Debug_View}>
  <SettingChoice
    {settings}
    name="Viewport_Lighting_Debug_View"
    text="VIEWPORT_Menubar_Map_Lighting_Debug_View"
    options={['Off', 'Source', 'Ambient', 'Sun_Mask'].map((key, value) => ({ value, label: label(`Debug_${key}`) }))}
  />
</Extra>
<Extra {settings} kind="Status"><p>{status}</p></Extra>
{#if light && (light.borrowed ? light.borrowed.map !== null : light.maps.length > 0)}
  <Extra {settings} kind="Resolved_Values"><Values {light} what="lights" /></Extra>
{/if}

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
