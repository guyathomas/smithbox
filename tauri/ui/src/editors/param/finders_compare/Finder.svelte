<!-- One of the finders: what to look for, and what was found last. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, NumberField, Progress, t, TextField, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { Finder } from '../../../bindings/ed-param/finders_compare'
  import { infoOf, newForm, rowId, rowIndex, searchOf, type Form } from './finders'
  import Results from './Results.svelte'
  import Section from './Section.svelte'
  import { keptOf } from './state.svelte'
  import Targets from './Targets.svelte'

  let { finder }: { finder: Finder } = $props()

  const api = useProject()
  const kept = keptOf(api)
  const info = $derived(infoOf(finder))
  const form = $derived<Form>(kept.forms[finder])
  const job = $derived(kept.searches[finder])

  let cleared = $state(0)
  const answer = resource(
    () => {
      void [job.round, cleared]
      return api.call('param/find/state', { finder })
    },
    // They are gone when the params are loaded again, and some of them when rows are deleted
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id && event.cause.kind !== 'Live' },
  )

  const search = $derived(searchOf(finder, form))
  const wrongId = $derived(
    finder === 'RowIds' && rowId(form.id) === undefined ? t('PARAM_RowWindow_Find_Row_Invalid') : undefined,
  )
  const wrongIndex = $derived(rowIndex(form.index) === undefined ? t('PARAM_Find_Index_Invalid') : undefined)

  function start() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    const asked = search
    if (!asked) return
    const targets = $state.snapshot(form.targets)
    void job.run((options) => api.startTask('param/find/run', { search: asked, targets }, options))
  }

  /** As in the C#, what was typed goes too. */
  async function clear() {
    const { text, start, end, id } = newForm()
    Object.assign(form, { text, start, end, id })
    job.cancel()
    job.error = undefined
    await api.call('param/find/clear', { finder })
    cleared++
  }

  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    start()
  }
</script>

{#snippet option(
  key: 'exact' | 'communityNames' | 'descriptions' | 'range' | 'firstOnly' | 'showCommunityNames',
  text: string,
)}
  <Checkbox checked={form[key]} onchange={(checked) => void (form[key] = checked)} tip={t(`${text}_TT`)}>
    {t(text)}
  </Checkbox>
{/snippet}

{#snippet name(text: string, tip: string | undefined)}
  <span class="kit-cut" {@attach tooltip(tip && t(tip))}>{t(text)}</span>
{/snippet}

{#snippet textField(key: 'text' | 'start' | 'end', label: string, placeholder: string)}
  {@render name(label, info.inputTip)}
  <TextField
    value={form[key]}
    oncommit={(text) => void (form[key] = text)}
    label={t(label)}
    placeholder={t(placeholder)}
  />
{/snippet}

<div class="finder">
  <p class="hint">{t(info.hint)}</p>
  {#if finder === 'FieldNames' || finder === 'FieldValues'}
    <Section title={t('PARAM_DataFinder_Header_Options')}>
      {#if finder === 'FieldNames'}
        {@render option('communityNames', 'PARAM_FieldNameFinder_Checkbox_Include_Community_Name')}
        {@render option('descriptions', 'PARAM_FieldNameFinder_Checkbox_Include_Description')}
        {@render option('exact', 'PARAM_FieldNameFinder_Checkbox_Complete_Word_Match')}
        {@render option('showCommunityNames', 'PARAM_FieldNameFinder_Checkbox_Display_Community_Name')}
      {:else}
        {@render option('range', 'PARAM_FieldValueFinder_Checkbox_Enable_Range_Search')}
        {@render option('firstOnly', 'PARAM_FieldValueFinder_Checkbox_Display_First_Match')}
        {@render option('showCommunityNames', 'PARAM_FieldValueFinder_Checkbox_Display_Community_Name')}
      {/if}
    </Section>
  {/if}
  <!-- The C# has this tooltip at the options -->
  <Section title={t('PARAM_DataFinder_Header_Target_Params')} tip={t('PARAM_DataFinder_Header_Options_TT')}>
    <Targets
      targets={form.targets}
      onchange={(targets) => (form.targets = targets)}
      about={t('PARAM_DataFinder_Header_Options_TT')}
      reset={t('PARAM_DataFinder_Action_Reset_Param_Target_TT')}
    />
  </Section>
  <Section title={t('PARAM_DataFinder_Header_Search')}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="fields" onkeydowncapture={key}>
      {#if finder === 'RowNames' || finder === 'RowIds'}
        {@render name('PARAM_RowIdFinder_Input_Row_Index', 'PARAM_RowIdFinder_Input_Row_Index_TT')}
        <NumberField
          value={form.index}
          oncommit={(text) => void (form.index = text)}
          error={wrongIndex}
          label={t('PARAM_RowIdFinder_Input_Row_Index')}
        />
      {/if}
      {#if finder === 'RowIds'}
        {@render name(info.input, info.inputTip)}
        <NumberField value={form.id} oncommit={(text) => void (form.id = text)} error={wrongId} label={t(info.input)} />
      {:else if finder === 'FieldValues' && form.range}
        {@render textField('start', 'PARAM_FieldValueFinder_Value_Start', 'PARAM_DataFinder_Search_RangeStart_Hint')}
        {@render textField('end', 'PARAM_FieldValueFinder_Value_End', 'PARAM_DataFinder_Search_RangeEnd_Hint')}
      {:else}
        {@render textField('text', info.input, info.inputHint)}
      {/if}
    </div>
    <div class="buttons">
      <Button
        primary
        onclick={start}
        disabled={!search && (wrongId ?? wrongIndex ?? true)}
        tip={t('PARAM_DataFinder_Action_Search_TT')}
      >
        {t('PARAM_DataFinder_Action_Search')}
      </Button>
      <Button onclick={() => void clear().catch(report)} tip={t('PARAM_DataFinder_Action_Clear_TT')}>
        {t('PARAM_DataFinder_Action_Clear')}
      </Button>
    </div>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('PARAM_Find_Searching')}
        message={job.info?.message}
        oncancel={() => job.cancel()}
      />
    {/if}
    {#if job.error}<ErrorPanel error={job.error} compact />{/if}
  </Section>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if answer.value}
    <Results state={answer.value} community={form.showCommunityNames} />
  {/if}
</div>

<style>
  .finder {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .hint {
    margin: 0;
    color: var(--kit-muted);
  }

  .fields {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
