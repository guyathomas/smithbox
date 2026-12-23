<!-- The Data Finders: six ways to look through the params (`ParamToolMenu.cs`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Tabs, t } from '$lib/kit'
  import type { Finder as Which } from '../../../bindings/ed-param/finders_compare'
  import Finder from './Finder.svelte'
  import { finders } from './finders'
  import { keptOf } from './state.svelte'

  const kept = keptOf(useProject())
  const tabs = $derived(Object.entries(finders).map(([id, { tab }]) => ({ id, label: t(tab) })))
</script>

<Tabs
  {tabs}
  bind:selected={() => kept.finder, (id) => (kept.finder = id as Which)}
  label={t('PARAM_Tools_Header_Data_Finders')}
>
  {#snippet children(id)}<Finder finder={id as Which} />{/snippet}
</Tabs>
