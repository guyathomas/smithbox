<!-- Params as CSV (`ParamDataTransferTool.cs`). Other than in C#, the chosen fields count for files too, and an export to the
     window leaves the clipboard as it is. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, t, Tabs } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import ExportTab from './ExportTab.svelte'
  import ImportTab from './ImportTab.svelte'
  import { draftOf } from './state.svelte'

  const api = useProject()
  const view = useView()
  const draft = draftOf(api.id).csv

  const answer = resource(() => api.call('param/csv/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
</script>

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value}
  {const panel = $derived(answer.value)}
  <Tabs
    tabs={[
      { id: 'import', label: t('PARAM_DataTransfer_Tab_Import') },
      { id: 'export', label: t('PARAM_DataTransfer_Tab_Export') },
    ]}
    bind:selected={draft.tab}
    label={t('PARAM_DataTransfer_Header_Data_Transfer')}
  >
    {#snippet children(tab)}
      <div class="page">
        {#if tab === 'import'}<ImportTab {draft} {panel} />{:else}<ExportTab {draft} {panel} />{/if}
      </div>
    {/snippet}
  </Tabs>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 0.6rem;
  }
</style>
