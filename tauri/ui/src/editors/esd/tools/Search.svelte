<!-- Search: every use of a value in the file of the view or in all (`EsdSearchTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, finishEdits, onEnter, Progress, Section, t, TextField } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import { run, useEsd } from '../ui/shared.svelte'
  import Result from './Result.svelte'
  import { formsOf, isNumber, startSearch } from './state.svelte'
  import Tool from './Tool.svelte'

  const esd = useEsd()
  const { api, view } = esd
  const forms = $derived(formsOf(api.id, view.view))
  const form = $derived(forms.search)
  const job = $derived(forms.searching)
  const answer = resource(() => {
    void job.round
    return api.call('esd/search/state', { view: view.view })
  })
  const last = $derived(answer.value)
  const error = $derived(answer.error ?? job.error)
  const problem = $derived(
    form.value.trim() && !isNumber(form.value) ? t('ESD_Properties_Not_An_Int', form.value) : undefined,
  )

  function search() {
    // With the mouse the field may not have been left yet
    finishEdits()
    startSearch(api, view.view)
  }
  function searchEvents() {
    finishEdits()
    if (isNumber(form.value)) run(navigate(`emevd/search/${form.value.trim()}`, api.id))
  }
</script>

<Tool hint={t('ESD_SearchTool_Hint')}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div onkeydowncapture={onEnter(search)}>
    <Section title={t('ESD_SearchTool_Value_Header')} tip={t('ESD_SearchTool_Value_Header_TT')}>
      <TextField
        value={form.value}
        label={t('ESD_SearchTool_Value_Header')}
        error={problem}
        oncommit={(text) => void (form.value = text)}
      />
      <Checkbox
        checked={form.flagsOnly}
        onchange={(on) => void (form.flagsOnly = on)}
        tip={t('ESD_SearchTool_Flags_Only_TT')}
      >
        {t('ESD_SearchTool_Flags_Only')}
      </Checkbox>
      <Checkbox
        checked={form.allFiles}
        onchange={(on) => void (form.allFiles = on)}
        tip={t('ESD_SearchTool_All_Files_TT')}
      >
        {t('ESD_SearchTool_All_Files')}
      </Checkbox>
    </Section>
  </div>
  <div class="buttons">
    <Button primary onclick={search}>{t('ESD_SearchTool_Search')}</Button>
    <Button tip={t('ESD_SearchTool_Search_Emevd_TT')} onclick={searchEvents}>{t('ESD_SearchTool_Search_Emevd')}</Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('ESD_SearchTool_Header')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if error}<ErrorPanel {error} compact />{/if}
  {#if last}
    {const title = $derived(t('ESD_SearchTool_Results_Header'))}
    <Section {title} tip={t('ESD_SearchTool_Results_Header_TT')} fill={last.found > 0}>
      <p role="status">{t('ESD_SearchTool_Done', last.found, last.files)}</p>
      {#if last.found}<Result {esd} source="esd/search" label={title} args={{ run: last.run }} />{/if}
    </Section>
  {/if}
</Tool>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
