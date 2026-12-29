<script lang="ts">
  import { tick } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel } from '$lib/kit'
  import { useView } from '$lib/shell'
  import Variant from '../../maptools/variant/Variant.svelte'
  import { isOf, sharedOf } from '../ui/shared.svelte'

  const api = useProject()
  const view = useView()
  const shared = sharedOf(api.id)
  const subject = resource(() => api.call('model/preview/subject', view.view), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const asset = $derived(subject.value?.parent.trim().toLowerCase() ?? '')
  const makeNow = $derived(!!asset && shared.makeVariant[view.view] === asset)
  $effect(() => {
    if (subject.value === undefined) return
    const index = view.view
    const requested = shared.makeVariant[index]
    if (requested)
      void tick().then(() => {
        if (shared.makeVariant[index] === requested) delete shared.makeVariant[index]
      })
  })
</script>

{#if subject.error}
  <ErrorPanel error={subject.error} onretry={subject.refresh} />
{:else if subject.value !== undefined}
  <div class="page">
    {#key asset}
      <Variant {asset} {makeNow} view={view.view} editor="model" />
    {/key}
  </div>
{/if}

<style>
  .page {
    box-sizing: border-box;
    height: 100%;
    overflow: auto;
    padding: 0.5rem;
  }
</style>
