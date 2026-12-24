<!-- Texts as JSON files, to bring them into another project or language (`TextDataTransferTool.cs`). -->
<script lang="ts">
  import { t, Tabs } from '$lib/kit'
  import { useText } from '../ui/shared.svelte'
  import Export from './Export.svelte'
  import Import from './Import.svelte'
  import { formsOf } from './state.svelte'

  const { api, view } = useText()
  const form = $derived(formsOf(api.id, view.view))
</script>

<Tabs
  label={t('TEXT_Tools_Header_Data_Transfer')}
  tabs={[
    { id: 'import', label: t('TEXT_DataTransfer_Tab_Import') },
    { id: 'export', label: t('TEXT_DataTransfer_Tab_Export') },
  ]}
  bind:selected={() => form.transferTab, (tab) => (form.transferTab = tab as 'import' | 'export')}
>
  {#snippet children(tab)}
    <div class="page">
      {#if tab === 'import'}<Import {form} />{:else}<Export {form} />{/if}
    </div>
  {/snippet}
</Tabs>

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  .page :global(p) {
    margin: 0;
  }

  .page :global(.hint) {
    color: var(--kit-muted);
  }

  .page :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }

  .page :global(.buttons) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
