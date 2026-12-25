<!-- A search in the source of the view or in all sources: what to look for, and what was found last. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import type { Comparison, FindScope } from '../../../bindings/ed-tae/tae_edit'
  import { run, useTimeActs } from '../ui/shared.svelte'
  import { openTool } from '$lib/shell'
  import Found from './Found.svelte'
  import { startFind } from './mass-edit/find'
  import { formsOf, type SearchForm } from './state.svelte'
  import { comparisonOptions, comparisonTip } from './texts'

  let { form }: { form: SearchForm } = $props()

  const timeActs = useTimeActs()
  const { api, view } = timeActs
  const panel = $derived(timeActs.panel)
  const { mode, job } = $derived(form)
  const hasNoSource = $derived(mode === 'Local' && !!panel && panel.source === null)

  /** How many the filter leaves. */
  let shown = $state<number>()
  let cleared = $state(0)
  const answer = resource(
    () => {
      void [job.round, cleared]
      return api.call('tae/found/state', { view: view.view, finder: mode })
    },
    {
      // It grows while it is searched, and ends when the view gets another source
      outdated: (event) =>
        (event.kind === 'task' && event.project === api.id && event.command === 'tae/search') ||
        (event.kind === 'view-changed' &&
          event.project === api.id &&
          event.editor === 'tae' &&
          event.view === view.view),
    },
  )
  const found = $derived(answer.value)

  /** Its results can be changed all at once, by finding them again in Mass Edit. */
  function send() {
    if (!form.asked) return
    const { massEdit } = formsOf(api.id, view.view)
    massEdit.load(form.asked)
    openTool('tae/mass-edit')
    void startFind(api, view.view, massEdit)
  }

  function start() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (!form.hasQuery || hasNoSource) return
    const scope: FindScope = mode === 'Global' ? 'AllSources' : form.scope
    const asked = { scope, query: form.query }
    // Leaving a field starts it as well, just before the button does
    if (job.running && JSON.stringify(form.asked) === JSON.stringify(asked)) return
    form.asked = asked
    void job.run((options) => api.startTask('tae/search', { view: view.view, ...asked }, options))
  }

  async function clear() {
    form.clear()
    job.cancel()
    job.error = undefined
    await api.call('tae/found/clear', { view: view.view, finder: mode })
    cleared++
  }

  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    if (!(event.target instanceof HTMLInputElement)) return
    event.preventDefault()
    start()
  }
</script>

{#snippet input(key: 'animation' | 'event' | 'field' | 'value' | 'value2', label: string, tip: string, hint?: string)}
  <TextField
    value={form[key]}
    oncommit={(typed) => {
      form[key] = typed
      start()
    }}
    label={t(label)}
    placeholder={hint && t(hint)}
    {@attach tooltip(t(tip))}
  />
{/snippet}
{#snippet name(key: 'animation' | 'event' | 'field', text: string)}
  <span class="kit-cut" {@attach tooltip(t(`${text}_TT`))}>{t(text)}</span>
  {@render input(key, text, `${text}_TT`)}
{/snippet}

<div class="search">
  <p class="hint">{t(mode === 'Local' ? 'TAE_SearchTool_Local_Hint' : 'TAE_SearchTool_Global_Hint')}</p>
  {#if mode === 'Global' && panel && panel.scanned < panel.toScan}
    <p class="warning">{t('TAE_SearchTool_Global_Scanning', panel.scanned, panel.toScan)}</p>
  {/if}
  {#if hasNoSource}
    <p>{t('TAE_SearchTool_No_Source')}</p>
  {:else}
    {#if mode === 'Local'}
      <Section title={t('TAE_SearchTool_Scope')} tip={t('TAE_SearchTool_Scope_TT')}>
        <Select
          value={form.scope}
          options={[
            { value: 'CurrentTimeAct', label: t('TAE_SearchTool_Scope_Current') },
            { value: 'CurrentSource', label: t('TAE_SearchTool_Scope_All') },
          ]}
          onselect={(scope) => void (form.scope = scope as SearchForm['scope'])}
          label={t('TAE_SearchTool_Scope')}
          tip={t('TAE_SearchTool_Scope_TT')}
        />
      </Section>
    {/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="inputs" onkeydowncapture={key}>
      {@render name('animation', 'TAE_SearchTool_Animation')}
      {@render name('event', 'TAE_SearchTool_Event')}
      {@render name('field', 'TAE_SearchTool_Field')}
      <Select
        value={form.comparison}
        options={comparisonOptions()}
        onselect={(comparison) => void (form.comparison = comparison as Comparison)}
        label={t('TAE_SearchTool_Value')}
        tip={comparisonTip(form.comparison)}
      />
      {#if form.comparison === 'Between'}
        <span class="range">
          {@render input(
            'value',
            'TAE_MassEditTool_Value_Low_Hint',
            'TAE_MassEditTool_Value_Between_TT',
            'TAE_MassEditTool_Value_Low_Hint',
          )}
          {@render input(
            'value2',
            'TAE_MassEditTool_Value_High_Hint',
            'TAE_MassEditTool_Value_Between_TT',
            'TAE_MassEditTool_Value_High_Hint',
          )}
        </span>
      {:else}
        {@render input('value', 'TAE_SearchTool_Value', 'TAE_SearchTool_Value_TT')}
      {/if}
    </div>
    <Section title={t('TAE_SearchTool_Options_Header')} tip={t('TAE_SearchTool_Options_Header_TT')}>
      <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('TAE_SearchTool_Exact_TT')}>
        {t('TAE_SearchTool_Exact')}
      </Checkbox>
    </Section>
    <div class="buttons">
      <Button primary onclick={start} disabled={!form.hasQuery} tip={t('TAE_SearchTool_Search_TT')}>
        {t('TAE_SearchTool_Search')}
      </Button>
      <Button onclick={() => run(clear())} tip={t('TAE_SearchTool_Clear_TT')}>{t('TAE_SearchTool_Clear')}</Button>
    </div>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('EDITOR_Tool_Search')}
        message={job.info?.message && t('TAE_SearchTool_Searching', job.info.message)}
        oncancel={() => job.cancel()}
      />
    {/if}
    {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
    {#if found}
      {const header = $derived(t('TAE_SearchTool_Results_Header'))}
      <Section title={header} tip={t('TAE_SearchTool_Results_Header_TT')} fill={found.count > 0}>
        <p role="status">
          {t(found.isTruncated ? 'TAE_SearchTool_Results_Truncated' : 'TAE_SearchTool_Results', found.count)}
          {#if shown !== undefined && shown !== found.count}{t('TAE_SearchTool_Results_Filtered', shown)}{/if}
        </p>
        {#if found.count}
          {#if form.asked}
            <div>
              <Button onclick={send} tip={t('TAE_SearchTool_Send_To_Mass_Edit_TT')}>
                {t('TAE_SearchTool_Send_To_Mass_Edit')}
              </Button>
            </div>
          {/if}
          <Found finder={mode} label={header} bind:filter={form.filter} bind:count={shown} />
        {/if}
      </Section>
    {/if}
  {/if}
</div>

<style>
  .search {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .inputs {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .range {
    display: flex;
    gap: 0.3rem;
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
