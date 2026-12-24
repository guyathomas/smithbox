<!-- How the last gift ended, or why nothing can be given here. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { ErrorPanel } from '$lib/kit'
  import { keptOf } from './state.svelte'

  let { page, unavailable }: { page: 'items' | 'spEffects'; unavailable: string | null } = $props()

  const kept = keptOf(useProject())
  const gave = $derived(kept.gave?.page === page ? kept.gave : undefined)
</script>

{#if unavailable}<p>{unavailable}</p>{/if}
<div role="status">
  {#if gave?.text}<p>{gave.text}</p>{/if}
</div>
{#if gave?.error}<ErrorPanel compact error={gave.error} />{/if}
