<!-- Where to look: the event or the file of the view, or all files. -->
<script lang="ts">
  import { Section, Select, t } from '$lib/kit'
  import type { EmevdScope } from '../../../bindings/ed-emevd/tools'

  interface Props {
    scope: EmevdScope
    tip: string
  }

  let { scope = $bindable(), tip }: Props = $props()
  const scopes: EmevdScope[] = ['Event', 'File', 'AllFiles']
</script>

<Section title={t('EMEVD_SearchTool_Scope_Header')} {tip}>
  <Select
    value={scope}
    options={scopes.map((value) => ({ value, label: t(`EMEVD_SearchTool_Scope_${value}`) }))}
    onselect={(value) => void (scope = value as EmevdScope)}
    label={t('EMEVD_SearchTool_Scope_Header')}
    {tip}
  />
</Section>
