<!-- Data Comparison: the report, the projects to compare with, and the row and field that others are shown beside
     (`ParamComparisonTool.cs`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Tabs, t } from '$lib/kit'
  import Compared from './Compared.svelte'
  import OtherProjects from './OtherProjects.svelte'
  import Report from './Report.svelte'
  import { keptOf, type ComparisonTab } from './state.svelte'

  const kept = keptOf(useProject())
  const tabs: { id: ComparisonTab; label: string }[] = $derived([
    { id: 'Report', label: t('PARAM_Comparison_Tab_Report') },
    { id: 'Params', label: t('PARAM_Comparison_Tab_Param_Compare') },
    { id: 'Row', label: t('PARAM_Comparison_Tab_Row_Compare') },
    { id: 'Field', label: t('PARAM_Comparison_Tab_Field_Compare') },
  ])
</script>

<Tabs
  {tabs}
  bind:selected={() => kept.comparison, (id) => (kept.comparison = id as ComparisonTab)}
  label={t('PARAM_Comparison_Header')}
>
  {#snippet children(id)}
    {#if id === 'Report'}
      <Report />
    {:else if id === 'Params'}
      <OtherProjects />
    {:else}
      <Compared which={id === 'Row' ? 'row' : 'field'} />
    {/if}
  {/snippet}
</Tabs>
