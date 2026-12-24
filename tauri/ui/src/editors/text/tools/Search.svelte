<!-- Global Text Search: entries of all containers by their ID or a part of their text (`GlobalTextSearch.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, t, TextField, tooltip } from '$lib/kit'
  import { onSelected, run, useText } from '../ui/shared.svelte'
  import { onEnter } from './keys'
  import Result from './Result.svelte'
  import Section from './Section.svelte'
  import { formsOf } from './state.svelte'
  import Where from './Where.svelte'

  const { api, view } = useText()
  const form = $derived(formsOf(api.id, view.view))
  const job = $derived(form.searching)
  let changed = $state(0)
  const answer = resource(() => {
    void [job.round, changed]
    return api.call('text/search/state', { view: view.view })
  })
  const last = $derived(answer.value)
  let isEmpty = $state(false)

  function search() {
    // With the mouse the field may not have been left yet
    finishEdits()
    const query = $state.snapshot(form.search)
    isEmpty = !query.term
    if (!isEmpty) void job.run((options) => api.startTask('text/search/run', { view: view.view, query }, options))
  }
  async function clear() {
    await api.call('text/search/clear', { view: view.view })
    changed++
  }
</script>

{#snippet line(row: ListRow)}
  {const text = $derived(`${row.cells[0]}: ${row.cells[1]}`)}
  <span class="kit-cut" dir="auto" {@attach tooltip({ text, wide: true })}>{text}</span>
{/snippet}

<div class="tool">
  <Section title={t('TEXT_TextSearch_Header_Search_Filter')} tip={t('TEXT_Search_Term_TT')}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="field" onkeydowncapture={onEnter(search)}>
      <TextField
        value={form.search.term}
        label={t('TEXT_TextSearch_Header_Search_Filter')}
        oncommit={(text) => void (form.search.term = text)}
      />
    </div>
  </Section>
  <Where of="TextSearch" bind:within={form.search.within} bind:by={form.search.by} />
  <Section title={t('TEXT_TextSearch_Header_Options')}>
    <Checkbox
      checked={form.search.ignoreCase}
      onchange={(on) => void (form.search.ignoreCase = on)}
      tip={t('TEXT_TextSearch_Checkbox_Ignore_Case_TT')}
    >
      {t('TEXT_TextSearch_Checkbox_Ignore_Case')}
    </Checkbox>
  </Section>
  <div class="buttons">
    <Button primary tip={t('TEXT_TextSearch_Action_Search_TT')} onclick={search}>
      {t('TEXT_TextSearch_Action_Search')}
    </Button>
    <Button tip={t('TEXT_TextSearch_Action_Clear_Result_TT')} disabled={!last} onclick={() => run(clear())}>
      {t('TEXT_TextSearch_Action_Clear_Result')}
    </Button>
    <Button
      tip={t('TEXT_TextSearch_Action_Copy_Results_TT')}
      disabled={last?.found ? false : t('TEXT_TextSearch_No_Results_To_Copy')}
      onclick={() => onSelected(() => api.startTask('text/search/copy', { view: view.view }).done)}
    >
      {t('TEXT_TextSearch_Action_Copy_Results')}
    </Button>
  </div>
  {#if isEmpty}<p role="status">{t('TEXT_TextSearch_No_Search_Term')}</p>{/if}
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('TEXT_Tools_Text_Search')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
  {#if last}
    {const title = $derived(t('TEXT_TextSearch_Header_Results'))}
    <Section {title} tip={t('TEXT_TextSearch_Header_Results_TT')} fill={last.found > 0}>
      {#if last.found}
        <p role="status">{t('TEXT_Search_Found', last.found, last.query.term)}</p>
        <Result source="text/search" label={title} run={last.run} row={line} />
      {:else}
        <p role="status">{t('TEXT_TextSearch_Already_Searched')}</p>
      {/if}
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  .field {
    display: flex;
  }

  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
