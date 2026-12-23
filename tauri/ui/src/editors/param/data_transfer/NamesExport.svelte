<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { NamesFormat, NamesPanel } from '../../../bindings/ed-param/data_transfer'
  import { pickFolder } from './actions'
  import JobView from './JobView.svelte'
  import Section from './Section.svelte'
  import type { NamesDraft } from './state.svelte'

  let { draft, panel }: { draft: NamesDraft; panel: NamesPanel } = $props()

  const api = useProject()
  const job = $derived(draft.export)

  async function run(format: NamesFormat, all: boolean) {
    const param = all ? null : panel.param
    const folder = await pickFolder('param-row-names', 'PARAM_RowNames_Dialog_Select_Folder')
    if (folder === null) return
    await job.run((options) => api.startTask('param/names/export', { folder, format, param }, options))
  }
</script>

{#snippet button(format: NamesFormat, all: boolean)}
  {const text = $derived(`PARAM_RowNames_Action_Export_${all ? 'All_Params' : 'Selected_Param'}`)}
  <Button
    tip={t(`${text}_TT`)}
    disabled={job.running || (!all && panel.param === null && t('PARAM_CSV_No_Param_Selected'))}
    onclick={() => void run(format, all).catch(report)}
  >
    {t(text)}
  </Button>
{/snippet}

<div class="page">
  <p>{t('PARAM_RowNames_Export_Tab_Hint')}</p>
  <Section title={t('PARAM_RowNames_Header_Export_JSON')} tip={t('PARAM_RowNames_Header_Export_JSON_TT')}>
    <div class="buttons">{@render button('Json', false)}{@render button('Json', true)}</div>
  </Section>
  <Section title={t('PARAM_RowNames_Header_Export_Text')} tip={t('PARAM_RowNames_Header_Export_Text_TT')}>
    <div class="buttons">{@render button('Text', false)}{@render button('Text', true)}</div>
  </Section>
  <JobView {job} label={t('PARAM_RowNames_Step_Export')} />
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
