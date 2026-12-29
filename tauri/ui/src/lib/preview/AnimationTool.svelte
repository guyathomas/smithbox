<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, t } from '$lib/kit'
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import AnimationPanel from './AnimationPanel.svelte'
  import { transportFor } from './animation.svelte'

  const api = useProject()
  const viewport = useViewport()
  const player = $derived(transportFor(api, viewport.id))
</script>

{#if player}
  {#key player}
    <AnimationPanel {player} />
  {/key}
{:else}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{/if}
