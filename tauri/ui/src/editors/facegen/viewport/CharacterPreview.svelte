<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState } from '$lib/kit'
  import Equipment from '$lib/preview/Equipment.svelte'
  import { l, usePreview } from './preview.svelte'
  const api = useProject()
  const current = usePreview()
  const shown = $derived(current.active?.picture)
</script>

{#if shown?.selected != null}
  <div class="page">
    <Equipment
      choices={shown.choices}
      parts={shown.parts}
      sexNote={l('CharacterPreview_Sex_Note')}
      onchange={(choices) => api.call('facegen/viewport/dress', choices)}
    />
  </div>
{:else}
  <EmptyState title={l('CharacterPreview_No_Face')} />
{/if}

<style>
  .page {
    box-sizing: border-box;
    padding: 0.5rem;
    overflow: auto;
    height: 100%;
  }
</style>
