<!-- The names of rows (`ParamRowNameTool.cs`, `ParamRowNameManipulationTool.cs`, `ParamRowNameGenerator.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, t, Tabs } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import NamesEdit from './NamesEdit.svelte'
  import NamesExport from './NamesExport.svelte'
  import NamesGenerate from './NamesGenerate.svelte'
  import NamesImport from './NamesImport.svelte'
  import { draftOf } from './state.svelte'

  const api = useProject()
  const view = useView()
  const draft = draftOf(api.id).names

  const answer = resource(() => api.call('param/names/panel', { view: view.view, rows: null }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
</script>

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value}
  {const panel = $derived(answer.value)}
  <Tabs
    tabs={[
      { id: 'import', label: t('PARAM_RowNames_Tab_Import') },
      { id: 'export', label: t('PARAM_RowNames_Export_Tab') },
      { id: 'edit', label: t('PARAM_RowNames_Tab_Edit') },
      { id: 'generate', label: t('PARAM_RowNames_Tab_Generate') },
    ]}
    bind:selected={draft.tab}
    label={t('PARAM_RowNames_Header')}
  >
    {#snippet children(tab)}
      {#if tab === 'import'}
        <NamesImport {draft} {panel} />
      {:else if tab === 'export'}
        <NamesExport {draft} {panel} />
      {:else if tab === 'generate'}
        <NamesGenerate {draft} {panel} />
      {:else}
        <NamesEdit {draft} {panel} />
      {/if}
    {/snippet}
  </Tabs>
{/if}
