<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, t } from '$lib/kit'
  import Equipment from '$lib/preview/Equipment.svelte'
  import { sharedOf } from '../ui/shared.svelte'
  const api = useProject()
  const shared = sharedOf(api.id)
  const active = $derived(shared.viewport)
  const picture = $derived(active?.picture)
</script>

{#if active && picture?.composite}
  {const viewport = $derived(active.id)}
  <div class="character">
    <Equipment
      choices={picture.outfit}
      parts={picture.parts}
      onchange={(outfit) => api.call('animation/viewport/choose', { viewport, choice: { kind: 'Clothes', outfit } })}
    />
  </div>
{:else}
  <EmptyState title={t('PREVIEW_Equipment_No_Target')} />
{/if}

<style>
  .character {
    height: 100%;
    overflow: auto;
    padding: 0.5rem;
    box-sizing: border-box;
  }
</style>
