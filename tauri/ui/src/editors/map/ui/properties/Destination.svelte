<!-- Shared by connection regions and collision parts. The destination may be open in another view. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { navigate, openPanel } from '$lib/shell'
  import type { Destination, Stamp } from '../../../../bindings/ed-map/properties'
  import { run } from '../shared.svelte'
  import { l, useConnection } from './connection'

  const { destination, stamp }: { destination: Destination; stamp: Stamp } = $props()
  const api = useProject()
  const { apply } = useConnection()

  function show({ loaded, name }: Destination) {
    if (loaded === null) return
    openPanel('map/contents', { view: loaded })
    // If it closed meanwhile, selecting its root must not reload it into another view.
    run(navigate('map/select/' + name, api.id))
  }
</script>

<strong>{l('Target', destination.name)} {destination.alias}</strong>
{#if destination.loaded !== null}
  <Button tip={t('MAP_Properties_Go_To_Map_TT')} onclick={() => show(destination)}>
    {t('MAP_Properties_Go_To_Map', destination.name)}
  </Button>
{:else if !destination.exists}
  <span class="warning">{l('Target_Missing', destination.name)}</span>
{:else}
  <Button tip={l('Load_Target_TT')} onclick={() => run(apply(stamp, { kind: 'Load' }))}>
    {l('Load_Target', destination.name)}
  </Button>
{/if}

<style>
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
