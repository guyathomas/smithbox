<!-- A search in the file of the view or in all files: what to look for, and what was found last. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, Select, t, TextField, tooltip } from '$lib/kit'
  import { openTool, report } from '$lib/shell'
  import type { GparamSearchState } from '../../../bindings/ed-gparam/search_massedit'
  import { panelOutdated, useGparam } from '../ui/shared.svelte'
  import ConditionInput from './ConditionInput.svelte'
  import Found from './Found.svelte'
  import { startFind } from './find'
  import Section from './Section.svelte'
  import { isSame, type formsOf, type SearchForm } from './state.svelte'
  import { optionsOf, searchScopes, type SearchScope } from './texts'

  let { forms, form }: { forms: ReturnType<typeof formsOf>; form: SearchForm } = $props()

  const gparam = useGparam()
  const { api, view } = gparam
  const { mode, job } = $derived(form)

  /** Why there is nothing to look in. */
  const unavailable = $derived.by(() => {
    if (mode === 'Global' || !gparam.panel) return undefined
    const { file, group, field } = gparam.panel
    if (!file) return t('GPARAM_SearchTool_No_File')
    if (form.scope !== 'SelectedFile' && !group) return t('GPARAM_SearchTool_No_Group')
    return form.scope === 'SelectedField' && !field ? t('GPARAM_SearchTool_No_Field') : undefined
  })

  let cleared = $state(0)
  // Another file has no results of a search in one file
  const answer = resource(
    () => {
      void [job.round, cleared]
      return api.call('gparam/search/state', { view: view.view, mode })
    },
    { outdated: (event) => event.kind === 'view-changed' && panelOutdated(api.id, () => view.view)(event, null) },
  )
  const found = $derived(answer.value)

  const shown = resource(async () => {
    const { search, exact } = form.filter
    if (!found || !(search || form.unique)) return undefined
    const args = { view: view.view, mode, run: found.run, search, exact, unique: form.unique }
    return await api.call('gparam/search/shown', args)
  })

  let asked: unknown
  function start() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (!form.hasQuery || unavailable) return
    const args = { view: view.view, mode, scope: form.scope, query: form.query }
    // Leaving a field starts it as well, just before the button does
    if (job.running && isSame(asked, args)) return
    asked = args
    void job.run((options) => api.startTask('gparam/search/run', args, options))
  }

  async function clear() {
    form.clear()
    job.cancel()
    job.error = undefined
    await api.call('gparam/search/clear', { view: view.view, mode })
    cleared++
  }

  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    start()
  }

  function send({ query, level, scope }: GparamSearchState) {
    forms.massEdit.load(query, level, scope)
    openTool('gparam/mass-edit')
    void startFind(api, view.view, forms.massEdit)
  }
</script>

{#snippet name(key: 'file' | 'group' | 'field', text: string)}
  <span class="kit-cut" {@attach tooltip(t(`${text}_TT`))}>{t(text)}</span>
  <TextField
    value={form[key]}
    oncommit={(typed) => {
      form[key] = typed
      start()
    }}
    label={t(text)}
    {@attach tooltip(t(`${text}_TT`))}
  />
{/snippet}

<div class="search">
  <p class="hint">{t(mode === 'Local' ? 'GPARAM_SearchTool_Local_Hint' : 'GPARAM_SearchTool_Global_Hint')}</p>
  {#if mode === 'Local'}
    <Section title={t('GPARAM_SearchTool_Scope')} tip={t('GPARAM_SearchTool_Scope_TT')}>
      <Select
        value={form.scope}
        options={optionsOf(searchScopes)}
        onselect={(scope) => void (form.scope = scope as SearchScope)}
        label={t('GPARAM_SearchTool_Scope')}
        tip={t('GPARAM_SearchTool_Scope_TT')}
      />
      {#if unavailable}<p>{unavailable}</p>{/if}
    </Section>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="names" onkeydowncapture={key}>
    {#if mode === 'Global'}{@render name('file', 'GPARAM_SearchTool_File')}{/if}
    {@render name('group', 'GPARAM_SearchTool_Group')}
    {@render name('field', 'GPARAM_SearchTool_Field')}
  </div>
  <Section title={t('GPARAM_SearchTool_Value')} tip={t('GPARAM_SearchTool_Value_TT')}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="value" onkeydowncapture={(event) => event.target instanceof HTMLInputElement && key(event)}>
      <ConditionInput condition={form.value} oncommit={start} />
    </div>
  </Section>
  <Section title={t('GPARAM_SearchTool_Options_Header')} tip={t('GPARAM_SearchTool_Options_Header_TT')}>
    <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('GPARAM_SearchTool_Exact_TT')}>
      {t('GPARAM_SearchTool_Exact')}
    </Checkbox>
    <Checkbox
      checked={form.unique}
      onchange={(on) => void (form.unique = on)}
      tip={t('GPARAM_SearchTool_Unique_Values_TT')}
    >
      {t('GPARAM_SearchTool_Unique_Values')}
    </Checkbox>
  </Section>
  <div class="buttons">
    <Button primary onclick={start} disabled={unavailable ?? !form.hasQuery} tip={t('GPARAM_SearchTool_Search_TT')}>
      {t('GPARAM_SearchTool_Search')}
    </Button>
    <Button onclick={() => void clear().catch(report)} tip={t('GPARAM_SearchTool_Clear_TT')}>
      {t('GPARAM_SearchTool_Clear')}
    </Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('EDITOR_Tool_Search')}
      message={job.info?.message && t('GPARAM_SearchTool_Searching', job.info.message)}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
  {#if found}
    <Section
      title={t('GPARAM_SearchTool_Results_Header')}
      tip={t('GPARAM_SearchTool_Results_Header_TT')}
      fill={found.listed > 0}
    >
      <p role="status">
        {t(found.more ? 'GPARAM_SearchTool_Results_Truncated' : 'GPARAM_SearchTool_Results', found.listed)}
        {#if shown.value !== undefined && shown.value !== found.listed}
          {t('GPARAM_SearchTool_Results_Filtered', shown.value)}
        {/if}
      </p>
      {#if found.cancelled}<p class="warning">{t('GPARAM_SearchTool_Stopped')}</p>{/if}
      {#if found.listed}
        {#if found.level !== 'File'}
          <div>
            <Button tip={t('GPARAM_SearchTool_Send_To_Mass_Edit_TT')} onclick={() => send(found)}>
              {t('GPARAM_SearchTool_Send_To_Mass_Edit')}
            </Button>
          </div>
        {/if}
        <Found
          source="gparam/search"
          label={t('GPARAM_SearchTool_Results_Header')}
          args={{ mode, run: found.run, unique: form.unique }}
          bind:filter={form.filter}
        />
      {/if}
    </Section>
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

  .hint {
    margin: 0;
    color: var(--kit-muted);
  }

  .names {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .value {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
