<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Checkbox, Select, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { NamesFrom, NamesPanel } from '../../../bindings/ed-param/data_transfer'
  import { settingsOf } from '../ui_shell_lists/shared'
  import { pickNames } from './actions'
  import Delimiter from './Delimiter.svelte'
  import JobView from './JobView.svelte'
  import Section from './Section.svelte'
  import type { NamesDraft } from './state.svelte'

  let { draft, panel }: { draft: NamesDraft; panel: NamesPanel } = $props()

  const api = useProject()
  const settings = settingsOf(['Param_RowNameImport_ReplaceEmptyNamesOnly'])
  const job = $derived(draft.import)

  /** The one that was chosen, else the first. */
  const language = $derived((panel.languages.find(({ name }) => name === draft.language) ?? panel.languages[0])?.name)

  async function run(kind: NamesFrom['kind'], all: boolean) {
    const param = all ? null : panel.param
    const app = kind === 'App' && language ? { kind, language } : null
    const from = kind === 'App' ? app : await pickNames(kind)
    if (from) await job.run((options) => api.startTask('param/names/import', { param, from }, options))
  }
</script>

{#snippet button(kind: NamesFrom['kind'], all: boolean)}
  {const text = $derived(`PARAM_RowNames_Action_Import_${all ? 'All_Params' : 'Selected_Param'}`)}
  {const missing = $derived(
    kind === 'App' && !language
      ? t('PARAM_RowNames_No_Languages')
      : !all && panel.param === null && t('PARAM_CSV_No_Param_Selected'),
  )}
  <Button tip={t(`${text}_TT`)} disabled={job.running || missing} onclick={() => void run(kind, all).catch(report)}>
    {t(text)}
  </Button>
{/snippet}

<div class="page">
  <p>{t('PARAM_RowNames_Import_Hint')}</p>
  <div>
    <Checkbox
      checked={settings.values.Param_RowNameImport_ReplaceEmptyNamesOnly ?? false}
      tip={t('PARAM_RowNames_Checkbox_Replace_Empty_Names_Only_TT')}
      onchange={(on) => settings.set({ Param_RowNameImport_ReplaceEmptyNamesOnly: on })}
    >
      {t('PARAM_RowNames_Checkbox_Replace_Empty_Names_Only')}
    </Checkbox>
  </div>

  {#if panel.languages.length}
    <Section title={t('PARAM_RowNames_Header_Import_Language')} tip={t('PARAM_RowNames_Header_Import_Language_TT')}>
      <Select
        label={t('PARAM_RowNames_Header_Import_Language')}
        value={language ?? ''}
        options={panel.languages.map(({ name, label }) => ({ value: name, label }))}
        onselect={(name) => void (draft.language = name)}
      />
    </Section>
  {/if}
  <Section title={t('PARAM_RowNames_Header_Standard')} tip={t('PARAM_RowNames_Header_Standard_TT')}>
    <div class="buttons">{@render button('App', false)}{@render button('App', true)}</div>
  </Section>
  <Section title={t('PARAM_RowNames_Header_JSON')} tip={t('PARAM_RowNames_Header_JSON_TT')}>
    <div class="buttons">{@render button('Json', false)}{@render button('Json', true)}</div>
  </Section>
  <Section title={t('PARAM_RowNames_Header_CSV')} tip={t('PARAM_RowNames_Header_CSV_TT')}>
    <Delimiter inside of="Param_Import_Delimiter" tip={t('PARAM_RowNames_Delimiter_TT')} />
    <div class="buttons">{@render button('Csv', false)}</div>
  </Section>
  <Section title={t('PARAM_RowNames_Header_Legacy')} tip={t('PARAM_RowNames_Header_Legacy_TT')}>
    <div class="buttons">{@render button('Text', false)}{@render button('Text', true)}</div>
  </Section>

  <JobView {job} label={t('PARAM_RowNames_Step_Import')} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 0.6rem;
  }

  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
