<!-- Finds actions in all effects (`FxSearchTool.cs`). What was found stays while the tool is closed. -->
<script lang="ts">
  import './tools.css'
  import {
    Button,
    Checkbox,
    ErrorPanel,
    finishEdits,
    Progress,
    SearchField,
    Section,
    t,
    TextField,
    tooltip,
  } from '$lib/kit'
  import type { FoundFxAction } from '../../../bindings/ed-fx/ui_list'
  import { run, useEffects } from '../ui/shared.svelte'
  import Links from './Links.svelte'

  const effects = useEffects()
  const { api, view, shared } = effects
  const form = shared.search
  const { job } = form
  let filter = $state.raw({ text: '', exact: false })

  function matches({ label }: FoundFxAction) {
    const text = filter.text.trim().toLowerCase()
    return filter.exact ? !text || label.toLowerCase() === text : label.toLowerCase().includes(text)
  }
  const found = $derived(form.found?.found ?? [])
  const shown = $derived(found.filter(matches))

  function start() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (!form.hasQuery) return
    form.found = undefined
    const query = form.query
    void job.run((options) => {
      const task = api.startTask('fx/search', query, options)
      task.done.then((answer) => (form.found = answer)).catch(() => {})
      return task
    })
  }
  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || !(event.target instanceof HTMLInputElement)) return
    event.preventDefault()
    start()
  }
  function numberOf(typed: string): number {
    const number = Number(typed.trim().replace(',', '.') || NaN)
    if (!Number.isFinite(number)) throw new Error(t('FX_List_No_Number'))
    return number
  }
  const go = ({ effect, place }: FoundFxAction) => run(api.call('fx/view/go', { view: view.view, id: effect, place }))
</script>

<div class="fx-tool">
  <p class="muted">{t('FX_SearchTool_Hint')}</p>
  {#if effects.info.value && !effects.info.value.isIndexed}
    <p>{t('FX_EffectList_Indexing')}</p>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="inputs" onkeydowncapture={key}>
      <Section title={t('FX_SearchTool_Action_Header')} tip={t('FX_SearchTool_Action_Header_TT')}>
        <TextField
          value={form.action}
          label={t('FX_SearchTool_Action_Header')}
          placeholder={t('FX_SearchTool_Action_Hint')}
          oncommit={(typed) => void (form.action = typed)}
          {@attach tooltip(t('FX_SearchTool_Action_TT'))}
        />
      </Section>
      <Section title={t('FX_SearchTool_Value_Header')} tip={t('FX_SearchTool_Value_Header_TT')}>
        <div class="fields">
          <TextField
            value={form.value}
            label={t('FX_SearchTool_Value_Header')}
            placeholder={t('FX_SearchTool_Value_Hint')}
            oncommit={(typed) => void (form.value = typed)}
            {@attach tooltip(t('FX_SearchTool_Value_TT'))}
          />
          <Checkbox
            checked={form.hasRange}
            tip={t('FX_SearchTool_Range_TT')}
            onchange={(on) => void (form.hasRange = on)}
          >
            {t('FX_SearchTool_Range')}
          </Checkbox>
          {#if form.hasRange}
            <span class="range" {@attach tooltip(t('FX_SearchTool_Range_Values_TT'))}>
              <TextField
                value={String(form.low)}
                label={t('FX_List_Lowest')}
                inputmode="decimal"
                oncommit={(typed) => void (form.low = numberOf(typed))}
              />
              <TextField
                value={String(form.high)}
                label={t('FX_List_Highest')}
                inputmode="decimal"
                oncommit={(typed) => void (form.high = numberOf(typed))}
              />
            </span>
          {/if}
        </div>
      </Section>
      <Section title={t('FX_SearchTool_Resource_Header')} tip={t('FX_SearchTool_Resource_Header_TT')}>
        <TextField
          value={String(form.resource)}
          label={t('FX_SearchTool_Resource_Header')}
          inputmode="numeric"
          oncommit={(typed) => void (form.resource = Math.min(Math.max(0, Math.trunc(numberOf(typed))), 0x7fffffff))}
          {@attach tooltip(t('FX_SearchTool_Resource_TT'))}
        />
      </Section>
    </div>
    <Section title={t('FX_SearchTool_Scope_Header')} tip={t('FX_SearchTool_Scope_Header_TT')}>
      <Checkbox
        checked={form.onlyChanged}
        tip={t('FX_SearchTool_Changed_Only_TT')}
        onchange={(on) => void (form.onlyChanged = on)}
      >
        {t('FX_SearchTool_Changed_Only')}
      </Checkbox>
    </Section>
    <div class="buttons">
      <Button primary disabled={!form.hasQuery} tip={t('FX_SearchTool_Search_TT')} onclick={start}>
        {t('FX_SearchTool_Search')}
      </Button>
      <Button tip={t('FX_SearchTool_Clear_TT')} onclick={() => form.clear()}>{t('FX_SearchTool_Clear')}</Button>
    </div>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('FX_SearchTool_Searching')}
        message={job.info?.message}
        oncancel={() => job.cancel()}
      />
    {/if}
    {#if job.error}<ErrorPanel error={job.error} compact />{/if}
    {#if form.found}
      <Section title={t('FX_SearchTool_Results_Header')} tip={t('FX_SearchTool_Results_Header_TT')}>
        <div class="fields">
          {#if found.length}
            <p>
              {t(
                form.found.isCut ? 'FX_SearchTool_Count_Truncated' : 'FX_SearchTool_Count',
                found.length,
                found.length,
              )}
            </p>
            <SearchField
              value={filter.text}
              exact={filter.exact}
              onfilter={(text, exact) => (filter = { text, exact })}
              label={t('FX_List_Search_Found')}
            />
          {/if}
          <Links
            links={shown.map((one) => ({ label: one.label, open: () => go(one) }))}
            label={t('FX_SearchTool_Results_Header')}
          />
        </div>
      </Section>
    {/if}
  {/if}
</div>

<style>
  .inputs,
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .range {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.4rem;
  }

  .buttons {
    display: flex;
    gap: 0.4rem;
  }
</style>
