<!-- Over the events: the scripts that are being read, or names in them that the behavior has no event for. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { ErrorPanel, t, tooltip } from '$lib/kit'
  import type { Behavior } from './shared.svelte'

  let { behavior }: { behavior: Behavior } = $props()
  const { api, havok, of, options } = untrack(() => behavior)
  const events = resource(() => api.call('behavior/scripts/events', of), {
    outdated: (event) => havok.isMine(event) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const names = $derived(events.value)
  const missing = $derived(
    names && names.missing.join('\n') + (names.missingCount > names.missing.length ? '\n...' : ''),
  )
</script>

{#if options.scripts.error}
  <ErrorPanel error={options.scripts.error} compact />
{:else if names && !names.isRead}
  <p>{t('HAVOK_EventView_Scripts_Loading', names.scripts)}</p>
{:else if names?.missingCount}
  <p
    class="missing"
    {@attach tooltip({ text: `${t('HAVOK_EventView_Scripts_Missing_TT')}\n\n${missing}`, wide: true })}
  >
    {t('HAVOK_EventView_Scripts_Missing', names.missingCount)}
  </p>
{/if}

<style>
  p {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
    color: var(--kit-muted);
  }

  .missing {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
