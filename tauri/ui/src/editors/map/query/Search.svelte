<!-- A search in the loaded maps or in all: what to look for, and what was found last. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, finishEdits, Progress, Section, Select, t } from '$lib/kit'
  import { openTool, report } from '$lib/shell'
  import type { MapQueryScope, MapSearchState } from '../../../bindings/ed-maptools/query'
  import { copyText, isOf, useMaps } from '../ui/shared.svelte'
  import ConditionInput from './ConditionInput.svelte'
  import { startFind, startSearch } from './find'
  import Found from './Found.svelte'
  import ObjectInputs from './ObjectInputs.svelte'
  import { isSame, type formsOf, type SearchForm } from './state.svelte'
  import { optionsOf, searchScopes } from './texts'

  let { forms, form }: { forms: ReturnType<typeof formsOf>; form: SearchForm } = $props()

  const { api, view } = useMaps()
  const { mode, job } = $derived(form)

  /** Why there is nothing to look in. */
  const available = resource(() => api.call('map/query/unavailable', { view: view.view, scope: form.scope }), {
    outdated: (event) => isOf(event, api.id) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const unavailable = $derived(available.value ?? undefined)

  let cleared = $state(0)
  // Another map has no results of a search in this one
  const answer = resource(
    () => {
      void [job.round, cleared]
      return api.call('map/search/state', { view: view.view, mode })
    },
    { outdated: (event) => isOf(event, api.id, view.view) },
  )
  const found = $derived(answer.value)

  const rows = $derived(found && { view: view.view, mode, run: found.run, ...form.filter })
  const shown = resource(() =>
    rows?.search ? api.call('map/search/shown', rows) : Promise.resolve<number | undefined>(undefined),
  )

  let asked: unknown
  function start() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (!form.hasQuery || unavailable) return
    const args = [form.scope, form.query]
    // Leaving a field starts it as well, just before the button does
    if (job.running && isSame(asked, args)) return
    asked = args
    void startSearch(api, view.view, form)
  }

  async function clear() {
    form.clear()
    job.cancel()
    job.error = undefined
    await api.call('map/search/clear', { view: view.view, mode })
    cleared++
  }

  function key(event: KeyboardEvent) {
    if (!(event.target instanceof HTMLInputElement)) return
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    start()
  }

  function send(state: MapSearchState) {
    forms.massEdit.load(state)
    openTool('map/mass-edit')
    void startFind(api, view.view, forms.massEdit)
  }

  async function copy() {
    if (rows) copyText(await api.call('map/search/text', rows))
  }
</script>

<div class="search">
  <p class="hint">{t(mode === 'Local' ? 'MAP_SearchTool_Local_Hint' : 'MAP_SearchTool_Global_Hint')}</p>
  {#if mode === 'Local'}
    <Section title={t('MAP_SearchTool_Scope')} tip={t('MAP_SearchTool_Scope_TT')}>
      <Select
        value={form.scope}
        options={optionsOf(searchScopes)}
        onselect={(scope) => void (form.scope = scope as MapQueryScope)}
        label={t('MAP_SearchTool_Scope')}
        tip={t(`${searchScopes[form.scope as keyof typeof searchScopes]}_TT`)}
      />
    </Section>
  {/if}
  {#if unavailable}<p>{unavailable}</p>{/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="inputs" onkeydowncapture={key}>
    <ObjectInputs {form} oncommit={start} onlist={() => void (found && start())} />
    <Section title={t('MAP_SearchTool_Field')}>
      <ConditionInput
        condition={form.condition}
        oncommit={start}
        fieldPlaceholder={t('MAP_SearchTool_Field')}
        placeholder={t('MAP_SearchTool_Value')}
      />
    </Section>
  </div>
  <div class="buttons">
    <Button primary onclick={start} disabled={unavailable ?? !form.hasQuery} tip={t('MAP_SearchTool_Search_TT')}>
      {t('MAP_SearchTool_Search')}
    </Button>
    <Button onclick={() => void clear().catch(report)} tip={t('MAP_SearchTool_Clear_TT')}>
      {t('MAP_SearchTool_Clear')}
    </Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('EDITOR_Tool_Search')}
      message={job.info?.message && t('MAP_SearchTool_Searching', job.info.message)}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
  {#if found}
    <Section
      title={t('MAP_SearchTool_Results_Header')}
      tip={t('MAP_SearchTool_Results_Header_TT')}
      fill={found.listed > 0}
    >
      <p role="status">
        {t(found.more ? 'MAP_SearchTool_Results_Truncated' : 'MAP_SearchTool_Results', found.listed)}
        {#if shown.value !== undefined && shown.value !== found.listed}
          {t('MAP_SearchTool_Results_Filtered', shown.value)}
        {/if}
      </p>
      {#if found.cancelled}<p class="warning">{t('MAPQRY_Stopped')}</p>{/if}
      {#if found.failed.length}<p class="warning">{t('MAPQRY_Failed', found.failed.join(', '))}</p>{/if}
      {#if found.listed}
        <div class="buttons">
          <Button tip={t('MAP_SearchTool_Send_To_Mass_Edit_TT')} onclick={() => send(found)}>
            {t('MAP_SearchTool_Send_To_Mass_Edit')}
          </Button>
          <Button tip={t('MAP_SearchTool_Copy_Results_TT')} onclick={() => void copy().catch(report)}>
            {t('MAP_SearchTool_Copy_Results')}
          </Button>
        </div>
        <Found
          source="map/search"
          label={t('MAP_SearchTool_Results_Header')}
          args={{ mode, run: found.run }}
          bind:filter={form.filter}
        />
      {/if}
    </Section>
  {/if}
</div>

<style>
  .search,
  .inputs {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .search {
    flex: 1;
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

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
