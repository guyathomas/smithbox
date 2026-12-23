<!-- Patches that go out to files and come in from them (`ParamDeltaPatcher.cs`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { t, Tabs } from '$lib/kit'
  import Export from './Export.svelte'
  import Import from './Import.svelte'
  import { formOf } from './shared.svelte'

  const form = formOf(useProject().id)
</script>

<Tabs
  bind:selected={form.tab}
  label={t('PARAM_DeltaPatcher_Header_Patcher')}
  tabs={[
    { id: 'import', label: t('PARAM_DeltaPatcher_Tab_Import'), tip: t('PARAM_DeltaPatcher_Import_Hint') },
    { id: 'export', label: t('PARAM_DeltaPatcher_Tab_Export'), tip: t('PARAM_DeltaPatcher_Export_Hint') },
  ]}
>
  {#snippet children(tab)}
    {#if tab === 'export'}<Export {form} />{:else}<Import {form} />{/if}
  {/snippet}
</Tabs>
