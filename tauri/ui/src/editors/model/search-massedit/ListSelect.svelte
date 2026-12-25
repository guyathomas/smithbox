<!-- The lists of models to look in: all, or one. -->
<script lang="ts">
  import { Section, Select, t } from '$lib/kit'
  import type { ModelList } from '../../../bindings/ed-model/ui_lists'
  import { lists, optionsOf } from './texts'

  let { list = $bindable() }: { list: ModelList | null } = $props()
</script>

<Section title={t('MODEL_SearchTool_Lists')} tip={t('MODEL_SearchTool_Lists_TT')}>
  <Select
    value={list ?? ''}
    options={[{ value: '', label: t('MODEL_SearchTool_Lists_All') }, ...optionsOf(lists)]}
    onselect={(chosen) => void (list = (chosen || null) as ModelList | null)}
    label={t('MODEL_SearchTool_Lists')}
    tip={t('MODEL_SearchTool_Lists_TT')}
  />
</Section>
