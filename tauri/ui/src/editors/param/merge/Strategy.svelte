<script lang="ts">
  import { Section, t } from '$lib/kit'
  import Choice from '$lib/merge/Choice.svelte'
  import type { ParamMergeStrategy } from '../../../bindings/ed-param/merge'

  let { value, onchange }: { value: ParamMergeStrategy; onchange: (strategy: ParamMergeStrategy) => void } = $props()
</script>

<Section title={t('PARAM_AutoMerge_Conflict_Policy_Header')} tip={t('PARAM_AutoMerge_Conflict_Policy_Header_TT')}>
  <Choice
    label={t('PARAM_AutoMerge_Conflict_Policy_Header')}
    {value}
    options={[
      { value: 'StopOnConflict', label: t('PARAM_AutoMerge_ConflictStrategy_StopOnConflict') },
      { value: 'PreferFirst', label: t('PARAM_AutoMerge_ConflictStrategy_PreferEarlierSource') },
      { value: 'PreferLast', label: t('PARAM_AutoMerge_ConflictStrategy_PreferLaterSource') },
    ]}
    onselect={onchange}
  />
</Section>
