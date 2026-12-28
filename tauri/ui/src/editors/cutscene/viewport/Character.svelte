<script lang="ts">
  import { EmptyState, t } from '$lib/kit'
  import Equipment from '$lib/preview/Equipment.svelte'
  import { useScene } from './live.svelte'
  const scene = useScene()
  const active = $derived(scene.active)
</script>

{#if active?.picture.composite}
  {const { picture, choose } = $derived(active)}
  <div class="character">
    <Equipment
      choices={picture.outfit}
      parts={picture.clothes}
      onchange={(outfit) => choose({ kind: 'Clothes', outfit })}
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
