<!-- Whether the report names the rows as an import of names would. Both pages about other projects have these. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Checkbox, t } from '$lib/kit'
  import { keptOf } from './state.svelte'

  const kept = keptOf(useProject())
  const tip = $derived(t('PARAM_ComparisonReport_Names_TT'))
</script>

<Checkbox checked={kept.importOwnNames} onchange={(checked) => void (kept.importOwnNames = checked)} {tip}>
  {t('PARAM_Comparison_Checkbox_Primary_Row_Name_Import')}
</Checkbox>
<Checkbox checked={kept.importOtherNames} onchange={(checked) => void (kept.importOtherNames = checked)} {tip}>
  {t('PARAM_Comparison_Checkbox_Comparison_Row_Name_Import')}
</Checkbox>
