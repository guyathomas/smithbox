<!-- Global Text Replacement: what a pattern changes in all texts, with a list to choose from (`GlobalTextReplacement.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, t, TextField, tooltip } from '$lib/kit'
  import { run, useText } from '../ui/shared.svelte'
  import { onEnter } from './keys'
  import Result from './Result.svelte'
  import Section from './Section.svelte'
  import { formsOf, isSame } from './state.svelte'
  import Where from './Where.svelte'

  const { api, view } = useText()
  const form = $derived(formsOf(api.id, view.view))
  const wanted = $derived(form.replacement)
  const job = $derived(form.replacing)
  let changed = $state(0)
  const answer = resource(() => {
    void [job.round, changed]
    return api.call('text/replace/state', { view: view.view })
  })
  const last = $derived(answer.value)
  /** How many texts the last one changed, until there is another preview. */
  let applied = $state<number>()
  let isEmpty = $state(false)
  let failure = $state.raw<unknown>()

  const options = [
    ['ignoreCase', 'Ignore_Case'],
    ['multiLine', 'Multiline_Regex'],
    ['singleLine', 'Singleline_Regex'],
    ['ignoreSpace', 'Ignore_Pattern_Whitespace'],
  ] as const

  function preview() {
    // With the mouse the field may not have been left yet
    finishEdits()
    const replacement = $state.snapshot(wanted)
    isEmpty = !replacement.pattern
    if (isEmpty) return
    failure = applied = undefined
    void job.run((options) => api.startTask('text/replace/preview', { view: view.view, replacement }, options))
  }
  async function act(what: () => Promise<unknown>) {
    failure = undefined
    try {
      await what()
    } catch (reason) {
      failure = reason
    }
    changed++
  }
  const include = (entries: number[] | null, included: boolean) =>
    act(() => api.call('text/replace/include', { view: view.view, run: last?.run ?? 0, entries, included }))
  const apply = (run: number) => {
    finishEdits()
    // What the list shows is what is changed, and not what was written since
    if (last && isSame(last.replacement, wanted))
      void act(async () => (applied = await api.call('text/replace/apply', { view: view.view, run })))
  }
  const isStale = $derived(!!last && !isSame(last.replacement, wanted))
</script>

{#snippet line(row: ListRow)}
  <Checkbox
    checked={row.cells[4] === '1'}
    target={row.id}
    onchange={(on, entry) => include([entry], on)}
    label={row.cells[0]}
    tip={t('TEXT_TextReplacement_Include_TT')}
  />
  <span
    class="kit-cut"
    dir="auto"
    {@attach tooltip({
      text: t('TEXT_TextReplacement_Preview_Entry_TT', row.cells[2] ?? '', row.cells[3] ?? ''),
      wide: true,
    })}
  >
    {row.cells[0]}: {row.cells[1]}
  </span>
{/snippet}

<div class="tool">
  <Section
    title={t('TEXT_TextReplacement_Header_Search_Filter')}
    tip={t('TEXT_TextReplacement_Header_Search_Filter_TT')}
  >
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="field" onkeydowncapture={onEnter(preview)}>
      <TextField
        value={wanted.pattern}
        label={t('TEXT_TextReplacement_Header_Search_Filter')}
        oncommit={(text) => void (wanted.pattern = text)}
      />
    </div>
  </Section>
  <Section
    title={t('TEXT_TextReplacement_Header_Replacement_Filter')}
    tip={t('TEXT_TextReplacement_Header_Replacement_Filter_TT')}
  >
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="field" onkeydowncapture={onEnter(preview)}>
      <TextField
        value={wanted.with}
        label={t('TEXT_TextReplacement_Header_Replacement_Filter')}
        oncommit={(text) => void (wanted.with = text)}
      />
    </div>
  </Section>
  <Where of="TextReplacement" bind:within={wanted.within} bind:by={wanted.by} />
  <Section title={t('TEXT_TextReplacement_Header_Options')}>
    {#each options as [option, name] (option)}
      <Checkbox
        checked={wanted[option]}
        onchange={(on) => void (wanted[option] = on)}
        tip={t(`TEXT_TextReplacement_Checkbox_${name}_TT`)}
      >
        {t(`TEXT_TextReplacement_Checkbox_${name}`)}
      </Checkbox>
    {/each}
  </Section>
  <div class="buttons">
    <Button
      primary={!last?.included || isStale}
      tip={t('TEXT_TextReplacement_Action_Preview_Edit_TT')}
      onclick={preview}
    >
      {t('TEXT_TextReplacement_Action_Preview_Edit')}
    </Button>
    <Button
      tip={t('TEXT_TextReplacement_Action_Clear_Preview_TT')}
      disabled={!last}
      onclick={() => run(act(() => api.call('text/replace/clear', { view: view.view })))}
    >
      {t('TEXT_TextReplacement_Action_Clear_Preview')}
    </Button>
    <Button
      primary={!!last?.included && !isStale}
      tip={t('TEXT_TextReplacement_Apply_Replacement_TT')}
      disabled={job.running || !last?.included || (isStale && t('TEXT_TextReplacement_Preview_Required'))}
      onclick={() => last && apply(last.run)}
    >
      {t('TEXT_TextReplacement_Apply_Replacement')}
    </Button>
  </div>
  {#if isEmpty}<p role="status">{t('TEXT_TextSearch_No_Search_Term')}</p>{/if}
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('TEXT_Tools_Text_Replacement')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if failure ?? job.error ?? answer.error}<ErrorPanel error={failure ?? job.error ?? answer.error} compact />{/if}
  {#if last}
    {const title = $derived(t('TEXT_TextReplacement_Header_Preview_List'))}
    <Section {title} tip={t('TEXT_TextReplacement_Header_Preview_List_TT')} fill={last.found > 0}>
      {#if last.found}
        <p role="status">{t('TEXT_TextReplacement_Preview_Selected_Count', last.included, last.found)}</p>
        <div class="buttons">
          <Button tip={t('TEXT_TextReplacement_Select_All_TT')} onclick={() => include(null, true)}>
            {t('TEXT_TextReplacement_Select_All')}
          </Button>
          <Button tip={t('TEXT_TextReplacement_Select_None_TT')} onclick={() => include(null, false)}>
            {t('TEXT_TextReplacement_Select_None')}
          </Button>
        </div>
        <Result source="text/replace" label={title} run={last.run} round={changed} row={line} />
      {:else}
        <p role="status">{t('TEXT_TextReplacement_Already_Searched')}</p>
      {/if}
    </Section>
  {:else if applied !== undefined}
    <p role="status">{t('TEXT_TextReplacement_Applied', applied)}</p>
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
