<script lang="ts">
  import { ErrorPanel, t } from '$lib/kit'
  import { Shell } from '$lib/shell'

  /** Why there is nothing to show. */
  let { failure }: { failure?: unknown } = $props()
</script>

{#if failure}
  <ErrorPanel error={failure} title={t('SHELL_Not_Connected')} onretry={() => location.reload()} />
{:else}
  <Shell />
{/if}
