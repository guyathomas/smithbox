<!-- A search in the model of the view, its file or all models: what to look for, and what was found last. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { openTool, report } from '$lib/shell'
  import type { ModelSearchState } from '../../../bindings/ed-model/search_massedit'
  import { isOf, useModels } from '../ui/shared.svelte'
  import ConditionInput from './ConditionInput.svelte'
  import { startFind } from './find'
  import Found from './Found.svelte'
  import ListSelect from './ListSelect.svelte'
  import { isSame, type formsOf, type SearchForm } from './state.svelte'
  import { optionsOf, searchScopes, type SearchScope } from './texts'

  let { forms, form }: { forms: ReturnType<typeof formsOf>; form: SearchForm } = $props()

  const { api, view } = useModels()
  const { mode, job } = $derived(form)

  const shownModel = resource(() => api.call('model/view/state', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  /** Why there is nothing to look in. */
  const unavailable = $derived(
    mode === 'Local' && shownModel.value && !shownModel.value.model ? t('MODEL_SearchTool_No_Model') : undefined,
  )

  let cleared = $state(0)
  // Another model has no results of a search in this one
  const answer = resource(
    () => {
      void [job.round, cleared]
      return api.call('model/search/state', { view: view.view, mode })
    },
    { outdated: (event) => isOf(event, api.id, view.view) },
  )
  const found = $derived(answer.value)

  const shown = resource(async () => {
    const { search, exact } = form.filter
    if (!found || !search) return undefined
    return await api.call('model/search/shown', { view: view.view, mode, run: found.run, search, exact })
  })

  let asked: unknown
  function start() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (!form.hasQuery || unavailable) return
    const args = { view: view.view, mode, scope: form.scope, list: form.list, query: form.query }
    // Leaving a field starts it as well, just before the button does
    if (job.running && isSame(asked, args)) return
    asked = args
    void job.run((options) => api.startTask('model/search/run', args, options))
  }

  async function clear() {
    form.clear()
    job.cancel()
    job.error = undefined
    await api.call('model/search/clear', { view: view.view, mode })
    cleared++
  }

  function key(event: KeyboardEvent) {
    if (!(event.target instanceof HTMLInputElement)) return
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    start()
  }

  function send(state: ModelSearchState) {
    forms.massEdit.load(state)
    openTool('model/mass-edit')
    void startFind(api, view.view, forms.massEdit)
  }
  /** Mass Edit is about objects. */
  const isOfObjects = ({ object, field }: ModelSearchState['query']) =>
    [object, field.field, field.value, field.value2].some((text) => text.trim())
</script>

{#snippet name(key: 'model' | 'object', text: string)}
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
  <p class="hint">{t(mode === 'Local' ? 'MODEL_SearchTool_Local_Hint' : 'MODEL_SearchTool_Global_Hint')}</p>
  {#if mode === 'Local'}
    <Section title={t('MODEL_SearchTool_Scope')} tip={t('MODEL_SearchTool_Scope_TT')}>
      <Select
        value={form.scope}
        options={optionsOf(searchScopes)}
        onselect={(scope) => void (form.scope = scope as SearchScope)}
        label={t('MODEL_SearchTool_Scope')}
        tip={t('MODEL_SearchTool_Scope_TT')}
      />
      {#if unavailable}<p>{unavailable}</p>{/if}
    </Section>
  {:else}
    <ListSelect bind:list={form.list} />
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="inputs" onkeydowncapture={key}>
    <div class="names">
      {#if form.hasModel}{@render name('model', 'MODEL_SearchTool_Model')}{/if}
      {@render name('object', 'MODEL_SearchTool_Object')}
    </div>
    <Section title={t('MODEL_SearchTool_Field')} tip={t('MODEL_SearchTool_Field_TT')}>
      <ConditionInput
        condition={form.field}
        oncommit={start}
        fieldTip={t('MODEL_SearchTool_Field_TT')}
        fieldPlaceholder={t('MODEL_SearchTool_Field')}
        placeholder={t('MODEL_SearchTool_Value')}
      />
    </Section>
  </div>
  <Section title={t('MODEL_SearchTool_Options_Header')} tip={t('MODEL_SearchTool_Options_Header_TT')}>
    <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('MODEL_SearchTool_Exact_TT')}>
      {t('MODEL_SearchTool_Exact')}
    </Checkbox>
  </Section>
  <div class="buttons">
    <Button primary onclick={start} disabled={unavailable ?? !form.hasQuery} tip={t('MODEL_SearchTool_Search_TT')}>
      {t('MODEL_SearchTool_Search')}
    </Button>
    <Button onclick={() => void clear().catch(report)} tip={t('MODEL_SearchTool_Clear_TT')}>
      {t('MODEL_SearchTool_Clear')}
    </Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('EDITOR_Tool_Search')}
      message={job.info?.message && t('MODEL_SearchTool_Searching', job.info.message)}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? answer.error}<ErrorPanel error={job.error ?? answer.error} compact />{/if}
  {#if found}
    <Section
      title={t('MODEL_SearchTool_Results_Header')}
      tip={t('MODEL_SearchTool_Results_Header_TT')}
      fill={found.listed > 0}
    >
      <p role="status">
        {t(found.more ? 'MODEL_SearchTool_Results_Truncated' : 'MODEL_SearchTool_Results', found.listed)}
        {#if shown.value !== undefined && shown.value !== found.listed}
          {t('MODEL_SearchTool_Results_Filtered', shown.value)}
        {/if}
      </p>
      {#if found.cancelled}<p class="warning">{t('MODEL_SearchTool_Stopped')}</p>{/if}
      {#if found.listed}
        {#if isOfObjects(found.query)}
          <div>
            <Button tip={t('MODEL_SearchTool_Send_To_Mass_Edit_TT')} onclick={() => send(found)}>
              {t('MODEL_SearchTool_Send_To_Mass_Edit')}
            </Button>
          </div>
        {/if}
        <Found
          source="model/search"
          label={t('MODEL_SearchTool_Results_Header')}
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

  .names {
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
