<script lang="ts">
  import { Button, Combo, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { Page } from '../../../../bindings/ed-map/scene'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import Row from '../Row.svelte'
  import Fields from './Fields.svelte'
  import { menu, render, drawParam, follow } from './controls'
  import { byArea, drawFields, selectRows, environment, times } from './sources'

  let { settings, page, volumes }: { settings: LiveSettings; page: Page; volumes: boolean } = $props()
  const draw = $derived(page.game === 'DES')
  const editor = $derived(page.editor)
  const details = $derived(page.details)
  const environmentPreview = $derived(editor !== 'map' && editor !== 'gparam')
  const fileKey = $derived(environmentPreview ? 'Viewport_Environment_Lighting_File' : 'Viewport_Map_Lighting_File')
  const preset = (key: string) => t(menu('Map_Lighting_' + key))
  const rowKey = (bank: string) => render('DrawParam_' + bank + '_Row')
  const hours = $derived(settings.value?.Viewport_Map_Lighting_Hours ?? 12)
</script>

{#if settings.value}
  {const values = $derived(settings.value)}
  {#if draw}
    <Fields {settings} fields={drawParam} />
    {#if !details.map}
      <p>{t(render('DrawParam_No_Map'))}</p>
    {:else}
      <strong>{details.map}</strong>
      {#each drawFields as [bank, field], index (field)}
        {const rows = $derived(details.drawRows[index] ?? [])}
        <Row label={t(rowKey(bank))} tip={t(rowKey(bank) + '_TT')}>
          <Combo
            label={t(rowKey(bank))}
            value={String(values[field])}
            disabled={!rows.length}
            options={[
              { value: '-1', label: t(render('DrawParam_Most_Used'), details.mostUsed[index] ?? 0) },
              ...rows.map(([id, name]) => ({ value: String(id), label: name ? id + ' · ' + name : String(id) })),
            ]}
            onselect={(value) => settings.change({ [field]: Number(value) })}
          />
        </Row>
      {/each}
      <div class="buttons">
        <Button
          disabled={!page.drawSelected}
          onclick={() => page.drawSelected && settings.change(selectRows(page.drawSelected))}
        >
          {t(render('DrawParam_From_Part'))}
        </Button>
        <Button onclick={() => settings.change(selectRows())} tip={t(render('DrawParam_Most_Used_All_TT'))}>
          {t(render('DrawParam_Most_Used_All'))}
        </Button>
      </div>
      {#if values.Viewport_Map_DrawParam_Per_Part}
        <p>
          {values.Viewport_Map_DrawParam_Light_Row >= 0
            ? t(render('DrawParam_Per_Part_Overridden'))
            : t(render('DrawParam_Per_Part_Counts'), page.partCount, page.perPart)}
        </p>
      {/if}
    {/if}
  {:else}
    {#if environmentPreview}
      <Row label={t(render('Environment_Map'))} tip={t(render('Environment_Map_TT'))}>
        <Combo
          label={t(render('Environment_Map'))}
          value={values.Viewport_Environment_Map}
          options={[
            { value: '', label: t(render('Environment_Map_Default'), 'm10_00_00_00') },
            ...details.maps.map((value) => ({ value, label: value })),
          ]}
          onselect={(value) => settings.change(environment(value))}
        />
      </Row>
      {#if !details.map}<p>{t(render('Environment_No_Map'))}</p>{/if}
    {/if}
    {#if editor !== 'gparam'}
      <Row label={preset('File')} tip={preset('File_TT')}>
        <Combo
          label={preset('File')}
          value={values[fileKey]}
          options={[
            { value: '', label: preset('File_Own') },
            ...byArea(details).map((value) => ({ value, label: value })),
          ]}
          onselect={(value) => settings.change({ [fileKey]: value })}
        />
      </Row>
      {#if editor === 'map'}
        <Button
          disabled={!page.collisionFile}
          onclick={() => page.collisionFile && settings.change({ Viewport_Map_Lighting_File: page.collisionFile })}
        >
          {preset('From_Collision')}
        </Button>
      {/if}
      {#if details.weathers.length}
        <Row label={preset('Weather')} tip={preset('Weather_TT')}>
          <Combo
            label={preset('Weather')}
            value={String(values.Viewport_Map_Lighting_Weather)}
            options={[
              { value: '0', label: preset('Weather_None') },
              ...details.weathers.map(([id, name]) => ({
                value: String(id),
                label: name ? id + ' · ' + name : String(id),
              })),
            ]}
            onselect={(value) => settings.change({ Viewport_Map_Lighting_Weather: Number(value) })}
          />
        </Row>
        {#if values.Viewport_Map_Lighting_Weather > 0}
          <SettingCheck
            {settings}
            name="Viewport_Map_Lighting_Weather_Outdoor"
            text={menu('Map_Lighting_Weather_Outdoor')}
          />
        {/if}
      {/if}
    {/if}
    {#if page.hasTimes}
      <SettingNumber
        {settings}
        name="Viewport_Map_Lighting_Hours"
        text={menu('Map_Lighting_Hours')}
        range={{ min: 0, max: 24, step: 0.05 }}
      />
      <div class="buttons">
        {#each times as [hour, name] (hour)}
          <Button
            plain={hours !== hour}
            primary={hours === hour}
            onclick={() => settings.change({ Viewport_Map_Lighting_Hours: hour })}
          >
            {t('MAP_Lighting_Timezone_' + name)}
          </Button>
        {/each}
      </div>
      {#if volumes}
        <Fields fields={follow} {settings} />
      {/if}
    {/if}
  {/if}
{/if}

<style>
  .buttons {
    display: flex;
    gap: 0.2rem;
    flex-wrap: wrap;
  }
  p {
    margin: 0;
  }
</style>
