<!-- Which containers to look in, and in which part of an entry. For the search and the replacement. -->
<script lang="ts">
  import { Select, t } from '$lib/kit'
  import type { TextSearchIn, TextSearchMatch } from '../../../bindings/ed-text/tools'
  import { byOptions, withinOptions } from './options'
  import Section from './Section.svelte'

  interface Props {
    /** The middle of the keys. */
    of: 'TextSearch' | 'TextReplacement'
    within: TextSearchIn
    by: TextSearchMatch
  }

  let { of, within = $bindable(), by = $bindable() }: Props = $props()
</script>

<Section title={t(`TEXT_${of}_Header_Filter_Type`)} tip={t(`TEXT_${of}_Header_Filter_Type_TT`)}>
  <Select
    value={within}
    options={withinOptions()}
    onselect={(value) => void (within = value as TextSearchIn)}
    label={t(`TEXT_${of}_Header_Filter_Type`)}
    tip={t(`TEXT_${of}_Filter_Type_TT`)}
  />
</Section>
<Section title={t(`TEXT_${of}_Header_Match_Type`)} tip={t(`TEXT_${of}_Header_Match_Type_TT`)}>
  <Select
    value={by}
    options={byOptions()}
    onselect={(value) => void (by = value as TextSearchMatch)}
    label={t(`TEXT_${of}_Header_Match_Type`)}
    tip={t(`TEXT_${of}_Match_Type_TT`)}
  />
</Section>
