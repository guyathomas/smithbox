<!-- The options of an import: settings for all fields, and others for a single one. -->
<script lang="ts">
  import { Checkbox, t } from '$lib/kit'
  import { settingsOf } from '../ui_shell_lists/shared'
  import Section from './Section.svelte'
  import type { Into, LineOptions } from './state.svelte'

  let { into, lines }: { into: Into; lines: LineOptions } = $props()

  const settings = settingsOf(['Param_CSV_Ignore_Existing_Rows', 'Param_CSV_Append_Only', 'Param_CSV_Replace_Row'])
</script>

{#snippet setting(key: keyof typeof settings.values, text: string)}
  <Checkbox
    checked={settings.values[key] ?? false}
    tip={t(`${text}_TT`)}
    onchange={(on) => settings.set({ [key]: on })}
  >
    {t(text)}
  </Checkbox>
{/snippet}

{#snippet line(key: keyof LineOptions, text: string)}
  <Checkbox checked={lines[key]} tip={t(`${text}_TT`)} onchange={(on) => void (lines[key] = on)}>{t(text)}</Checkbox>
{/snippet}

<Section title={t('PARAM_DataTransfer_Header_Options')}>
  {#if into === 'All'}
    {@render setting('Param_CSV_Ignore_Existing_Rows', 'PARAM_DataTransfer_Checkbox_Ignore_Existing_Rows')}
    {@render setting('Param_CSV_Append_Only', 'PARAM_DataTransfer_Checkbox_Append_Mode')}
    {#if settings.values.Param_CSV_Append_Only}
      {@render setting('Param_CSV_Replace_Row', 'PARAM_DataTransfer_Checkbox_Replace_Existing')}
    {/if}
  {:else}
    {@render line('ignoreMissingRows', 'PARAM_DataTransfer_Checkbox_Ignore_Missing_Rows')}
    {@render line('skipInvalidLines', 'PARAM_DataTransfer_Checkbox_Skip_Invalid_Lines')}
    {#if into === 'Name'}
      {@render line('onlyEmptyNames', 'PARAM_RowNames_Checkbox_Replace_Empty_Names_Only')}
      {@render line('onlyVanillaNames', 'PARAM_DataTransfer_Checkbox_Only_Vanilla_Names')}
    {/if}
  {/if}
</Section>
