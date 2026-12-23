<!-- The comparison report: how the params differ from the game's or from those of another project, as text. -->
<script lang="ts">
  import { resource, useProject, type ListRow } from '$lib/api'
  import { Alias, Button, ErrorPanel, Progress, Select, t, VirtualList } from '$lib/kit'
  import { report as say } from '$lib/shell'
  import NameOptions from './NameOptions.svelte'
  import Section from './Section.svelte'
  import { keptOf, othersOf } from './state.svelte'
  import Targets from './Targets.svelte'

  const api = useProject()
  const kept = keptOf(api)
  const others = othersOf(api)
  const job = kept.report

  let cleared = $state(0)
  const answer = resource(
    () => {
      void [job.round, cleared]
      return api.call('param/report/state')
    },
    {
      outdated: (event) => event.kind === 'doc-changed' && event.project === api.id && event.cause.kind === 'Replace',
    },
  )
  const made = $derived(answer.value)

  const choices = $derived([
    { value: '', label: t('PARAM_ComparisonReport_Vanilla_Select') },
    ...(others.value?.available ?? []).map(({ guid, name }) => ({ value: guid, label: name })),
  ])
  // It may have been removed meanwhile
  const against = $derived(choices.some((choice) => choice.value === kept.against) ? kept.against : '')
  /** Undefined while the project isn't loaded. Null for a game whose params have no version. */
  const otherVersion = $derived(
    against ? others.value?.loaded.find((project) => project.guid === against)?.version : others.value?.vanilla,
  )

  function make() {
    const { importOwnNames, importOtherNames, targets } = kept
    const asked = { against: against || null, importOwnNames, importOtherNames, targets }
    void job.run((options) => api.startTask('param/report/make', asked, options))
  }

  async function close() {
    await api.call('param/report/clear')
    cleared++
  }

  // It begins with spaces, which a page would drop
  const indented = (text: string) => text.replace(/^ +/, (spaces) => '\u00a0'.repeat(spaces.length))
</script>

{#snippet line(row: ListRow)}
  <span class="line"><Alias text={indented(row.cells[0] ?? '')} mode="cut" color="--kit-text" /></span>
{/snippet}

<div class="report">
  <Section title={t('PARAM_ComparisonReport_Header')}>
    {#if others.value}
      <p>{t('PARAM_ComparisonReport_Primary_Bank_Version', others.value.version ?? '-')}</p>
      <p>
        {otherVersion !== undefined
          ? t('PARAM_ComparisonReport_Comparison_Bank_Version', otherVersion ?? '-')
          : t('PARAM_ComparisonReport_Comparison_Bank_No_Load')}
      </p>
    {/if}
  </Section>
  <Section title={t('PARAM_ComparisonReport_Header_Project_to_Compare')}>
    <Select
      value={against}
      options={choices}
      onselect={(guid) => void (kept.against = guid)}
      label={t('PARAM_ComparisonReport_Header_Project_to_Compare')}
      tip={t('PARAM_ComparisonReport_Against_TT')}
    />
    {#if others.error}<ErrorPanel error={others.error} compact onretry={others.refresh} />{/if}
  </Section>
  <Section title={t('PARAM_ComparisonReport_Header_Options')}><NameOptions /></Section>
  <Section
    title={t('PARAM_ComparisonReport_Header_Targeted_Params')}
    tip={t('PARAM_ComparisonReport_Header_Targeted_Params_TT')}
  >
    <Targets
      targets={kept.targets}
      onchange={(targets) => (kept.targets = targets)}
      about={t('PARAM_ComparisonReport_Header_Targeted_Params_TT')}
      reset={t('PARAM_ComparisonReport_Param_Target_Reset_TT')}
    />
  </Section>
  <Section title={t('PARAM_ComparisonReport_Header_Action')}>
    <div class="buttons">
      <Button primary onclick={make} tip={t('PARAM_ComparisonReport_Action_Generate_Report_TT')}>
        {t('PARAM_ComparisonReport_Action_Generate_Report')}
      </Button>
      <Button
        disabled={!made}
        onclick={() => void api.startTask('param/report/copy').done.catch(say)}
        tip={t('PARAM_ComparisonReport_Action_Copy_Report_TT')}
      >
        {t('PARAM_ComparisonReport_Action_Copy_Report')}
      </Button>
      <Button disabled={!made} onclick={() => void close().catch(say)} tip={t('PARAM_ComparisonReport_Close_TT')}>
        {t('PARAM_ComparisonReport_Action_Close_Report')}
      </Button>
    </div>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={job.info?.title || t('PARAM_ComparisonReport_Generating_Report')}
        message={job.info?.message}
        oncancel={() => job.cancel()}
      />
    {/if}
    {#if job.error}
      <ErrorPanel title={t('PARAM_ComparisonReport_Task_Generate_FAIL')} error={job.error} />
    {/if}
  </Section>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if made}
    <Section title={t('PARAM_ComparisonReport_Header_Report')} fill>
      <p role="status">{t('PARAM_ComparisonReport_Summary', made.different, made.params, made.against)}</p>
      {#if made.unknown.length}
        <p class="warning">{t('PARAM_Find_Unknown_Targets', made.unknown.join(', '))}</p>
      {/if}
      {#each made.warnings as warning, index (index)}<p class="warning">{warning}</p>{/each}
      <div class="lines">
        <VirtualList
          source="param/report"
          args={{ run: made.run }}
          label={t('PARAM_ComparisonReport_Header_Report')}
          row={line}
          selectable={false}
          rowHeight={1.3}
          outdated={() => undefined}
        />
      </div>
    </Section>
  {/if}
</div>

<style>
  .report {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .buttons > :global(*) {
    flex: 1 0 auto;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .line {
    display: flex;
    min-width: 0;
    font-family: var(--kit-mono);
    font-size: var(--kit-small);
  }

  .lines {
    display: flex;
    flex: 1 0 18rem;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }
</style>
