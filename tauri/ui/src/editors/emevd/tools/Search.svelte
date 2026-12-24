<!-- Search: the lines with a value in any argument, of an instruction, or both (`EmevdSearchTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, finishEdits, onEnter, Section, t, TextField } from '$lib/kit'
  import { run, useEmevd } from '../ui/shared.svelte'
  import Result from './Result.svelte'
  import ScopeSelect from './ScopeSelect.svelte'
  import { formsOf, hasScope, numberError, startSearch } from './state.svelte'
  import Tool from './Tool.svelte'
  import Working from './Working.svelte'

  const emevd = useEmevd()
  const { api, view } = emevd
  const forms = $derived(formsOf(api.id, view.view))
  const form = $derived(forms.search)
  const job = $derived(forms.searching)
  let changed = $state(0)
  const answer = resource(() => {
    void [job.round, changed]
    return api.call('emevd/search/state', { view: view.view })
  })
  const last = $derived(answer.value)
  const canSearch = $derived(hasScope(form.scope, emevd.panel))

  function search() {
    // With the mouse the field may not have been left yet
    finishEdits()
    if (canSearch) startSearch(api, view.view)
  }
  async function clear() {
    Object.assign(form, { value: '', instruction: '' })
    await api.call('emevd/search/clear', { view: view.view })
    changed++
  }
</script>

<Tool hint={t('EMEVD_SearchTool_Hint')}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="fields" onkeydowncapture={onEnter(search)}>
    <Section title={t('EMEVD_SearchTool_Value_Header')} tip={t('EMEVD_SearchTool_Value_Header_TT')}>
      <TextField
        value={form.value}
        label={t('EMEVD_SearchTool_Value_Header')}
        error={numberError(form.value)}
        oncommit={(text) => void (form.value = text)}
      />
      <Checkbox
        checked={form.matchFloats}
        onchange={(on) => void (form.matchFloats = on)}
        tip={t('EMEVD_SearchTool_Match_Floats_TT')}
      >
        {t('EMEVD_SearchTool_Match_Floats')}
      </Checkbox>
    </Section>
    <Section title={t('EMEVD_SearchTool_Instruction_Header')} tip={t('EMEVD_SearchTool_Instruction_Header_TT')}>
      <TextField
        value={form.instruction}
        label={t('EMEVD_SearchTool_Instruction_Header')}
        oncommit={(text) => void (form.instruction = text)}
      />
    </Section>
  </div>
  <ScopeSelect bind:scope={form.scope} tip={t('EMEVD_SearchTool_Scope_Header_TT')} />
  <div class="buttons">
    <Button
      primary
      tip={t('EMEVD_SearchTool_Search_TT')}
      disabled={canSearch ? false : t('EMEVD_SearchTool_No_Scope')}
      onclick={search}
    >
      {t('EMEVD_SearchTool_Search')}
    </Button>
    <Button tip={t('EMEVD_SearchTool_Clear_TT')} onclick={() => run(clear())}>{t('EMEVD_SearchTool_Clear')}</Button>
  </div>
  <Working {job} label={t('EMEVD_SearchTool_Header')} error={answer.error} />
  {#if last}
    {const title = $derived(t('EMEVD_SearchTool_Results_Header'))}
    <Section {title} tip={t('EMEVD_SearchTool_Results_Header_TT')} fill={last.found > 0}>
      <p role="status">{t('EMEVD_Scan_Results_Done', last.found, last.subject)}</p>
      {#if last.found}<Result source="emevd/search" label={title} args={{ run: last.run }} />{/if}
    </Section>
  {/if}
</Tool>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
