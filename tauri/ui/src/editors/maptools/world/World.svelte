<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, t } from '$lib/kit'
  import WorldView from './WorldView.svelte'
  const api = useProject()
  const game = resource(() => api.call('map/world/game'))
</script>

{#if game.error}
  <ErrorPanel error={game.error} onretry={game.refresh} />
{:else if game.value}
  <WorldView game={game.value} />
{:else if !game.loading}
  <EmptyState title={t('MAP_MapInfo_Not_Supported')} />
{/if}
