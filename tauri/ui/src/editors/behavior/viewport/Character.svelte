<script lang="ts">
  import { EmptyState, t } from '$lib/kit'
  import Equipment from '$lib/preview/Equipment.svelte'
  import { useCharacter } from './session.svelte'
  const viewer = useCharacter()
  const picture = $derived(viewer.picture)
</script>

{#if picture?.composite}
  <div class="preview">
    <Equipment
      choices={picture.outfit}
      parts={picture.parts}
      onchange={(outfit) => viewer.choose({ kind: 'Clothes', outfit })}
    />
  </div>
{:else}
  <EmptyState title={t('BHV_Viewer_Preview_No_Target', 'c0000')} />
{/if}

<style>
  .preview {
    height: 100%;
    box-sizing: border-box;
    padding: 0.5rem;
    overflow: auto;
  }
</style>
