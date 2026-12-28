<script lang="ts">
  import { Button, ErrorPanel } from '$lib/kit'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { label, overview, presence } from './shared'
  const { api, view } = useMaps()
  const page = overview(api, () => view.view)
  const data = $derived(page.value)
</script>

{#if page.error}
  <ErrorPanel error={page.error} onretry={page.refresh} compact />
{:else if data}
  <p>{label(data.dummy || data.edition ? 'GameInfo' : 'Unsupported')}</p>
  {#each presence as action (action)}
    {#if action === 'Normal' || action === 'Dummy' ? data.dummy : data.edition}
      <Button
        disabled={!data.selected}
        onclick={() => run(api.call('map/visibility/game', { view: view.view, action }))}
      >
        {label(action)}
      </Button>
    {/if}
  {/each}
{/if}

<style>
  p {
    margin: 0.25rem 0;
    line-height: 1.4;
  }
</style>
