<script lang="ts">
  import { t, Tabs } from '$lib/kit'
  import Export from './Export.svelte'
  import Import from './Import.svelte'

  let selected = $state('import')
  const tabs = $derived([
    { id: 'import', label: t('TEXVIEW_TexImport_Header') },
    { id: 'export', label: t('TEXVIEW_TexExport_Header_Data_Export') },
  ])
</script>

{#snippet page(id: string)}
  {#if id === 'import'}<Import />{:else}<Export />{/if}
{/snippet}

<Tabs {tabs} {selected} label={t('TEXVIEW_Tool_Data_Transfer')} onselect={(id) => (selected = id)} children={page} />
