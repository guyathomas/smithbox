<script lang="ts">
  import { EmptyState, t } from '$lib/kit'
  import { useViewport } from './active.svelte'
  import ResourceMonitor from './ResourceMonitor.svelte'
  const current = useViewport()
</script>

{#if current.id !== undefined}
  {#key current.id}
    <ResourceMonitor viewport={current.id} />
  {/key}
{:else}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{/if}
