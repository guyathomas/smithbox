<!-- Dummies and materials from one model to another, also by a file, and the export to OBJ (`ModelDataTransferTool.cs`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { t, Tabs } from '$lib/kit'
  import { useView } from '$lib/shell'
  import Export from './Export.svelte'
  import FromModel from './FromModel.svelte'
  import Import from './Import.svelte'
  import Obj from './Obj.svelte'
  import { formsOf, type TransferTab } from './state.svelte'

  const api = useProject()
  const view = useView()
  const form = $derived(formsOf(api.id, view.view).transfer)
  const pages = { model: FromModel, export: Export, import: Import, obj: Obj }
</script>

<p>{t('MODEL_Transfer_Hint')}</p>
<Tabs
  label={t('MODEL_Transfer_Header')}
  tabs={[
    { id: 'model', label: t('MODEL_Transfer_Tab_From_Model') },
    { id: 'export', label: t('MODEL_Transfer_Tab_Export') },
    { id: 'import', label: t('MODEL_Transfer_Tab_Import') },
    { id: 'obj', label: t('MODEL_Transfer_Tab_Obj') },
  ]}
  bind:selected={() => form.tab, (tab) => (form.tab = tab as TransferTab)}
>
  {#snippet children(tab)}
    {const Shown = $derived(pages[tab as TransferTab])}
    <Shown {form} />
  {/snippet}
</Tabs>

<style>
  p {
    margin: 0;
    padding: 0.4rem;
    color: var(--kit-muted);
  }
</style>
