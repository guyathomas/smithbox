<script lang="ts">
  import { onDestroy } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import type { Group } from '../../../bindings/ed-maptools/browsers'
  import { run } from '../../map/ui/shared.svelte'
  import { browser, c, gate, heading, label } from './shared'

  const { api, view, focus, outdated } = browser()
  const page = resource(() => api.call('map/browser/connections', view.view), { outdated })
  const data = $derived(page.value)
  let cancel = $state<() => Promise<void>>()
  let progress = $state(0)
  onDestroy(() => {
    if (cancel) run(cancel())
  })
  async function scan() {
    if (cancel) return
    progress = 0
    const task = api.startTask('map/browser/scan', undefined, { onprogress: (info) => (progress = info.progress ?? 0) })
    cancel = () => task.cancel()
    try {
      await task.done
      page.refresh()
    } finally {
      cancel = undefined
    }
  }
  function select(group: Group, incoming: boolean, index?: number) {
    const objects = group.links.flatMap((l, i) =>
      l.object !== null && (index === undefined || index === i) ? [l.object] : [],
    )
    focus(objects, incoming ? (group.view ?? view.view) : view.view)
  }
  function load(map: string) {
    run(api.call('map/load', { view: view.view, map, select: false, atOnce: true }))
  }
</script>

{#snippet groups(rows: Group[], incoming: boolean)}
  {#each rows as group (group.map)}
    <div class="group">
      <strong>{heading(group, incoming)}</strong>
      <div class="line">
        {#if !incoming || group.view !== null}
          <Button onclick={() => select(group, incoming)} tip={c('Select_All_TT', group.map)}>{c('Select_All')}</Button>
        {/if}
        {#if group.view === null && group.map !== '-'}
          <Button tip={c('Load_TT', group.map)} onclick={() => load(group.map)}>
            {incoming ? c('Load_Source', group.map) : c('Load')}
          </Button>
        {/if}
      </div>
      {#each group.links as link, i (i)}
        <Button
          plain
          disabled={link.object === null}
          onclick={() => select(group, incoming, i)}
          tip={link.object === null ? c('Load_TT', group.map) : c('Select_Connect_TT')}
        >
          {c('Connect_Row', link.name, link.collision || '-', gate(link)).trim()}
        </Button>
      {/each}
    </div>
  {/each}
{/snippet}

<div class="tool">
  {#if page.error}
    <ErrorPanel error={page.error} compact onretry={page.refresh} />
  {:else if data}
    <Section title={c('Map_Header', data.map)}>
      {#if data.alias}<p>{data.alias}</p>{/if}
      <p class={{ warning: data.targets > data.max_targets || data.areas > data.max_areas }}>
        {t('MAP_ConnectCollision_Usage', data.targets, data.max_targets, data.areas, data.max_areas)}
      </p>
    </Section>
    <Section title={c('Outgoing_Header')}>
      {#if data.outgoing.length}
        {@render groups(data.outgoing, false)}
      {:else}<p>{c('Outgoing_None')}</p>{/if}
    </Section>
    <Section title={c('Incoming_Header')}>
      {#if cancel}
        <div class="line">
          <progress max="1" value={progress}></progress>
          <Button onclick={() => cancel && run(cancel())}>{label('Cancel')}</Button>
        </div>
      {:else}
        <Button tip={c('Scan_TT')} onclick={() => run(scan())}>{c(data.summary ? 'Rescan' : 'Scan')}</Button>
      {/if}
      {#if data.summary}
        <p>
          {c(
            'Scan_Done',
            data.summary.read,
            data.summary.count,
            data.summary.seconds.toFixed(1),
            data.summary.failed.length,
          )}
        </p>
        {#if data.summary.failed.length}
          <details><summary>{label('Unreadable')}</summary>{data.summary.failed.join(', ')}</details>
        {/if}
      {:else}<p>{label('LoadedOnly')}</p>{/if}
      {#if data.incoming.length}
        {@render groups(data.incoming, true)}
      {:else if data.summary}<p>{c('Incoming_None', data.map)}</p>{/if}
    </Section>
  {:else if !page.loading}<p>{c('No_Map')}</p>{/if}
</div>

<style>
  .tool {
    display: grid;
    align-content: start;
    gap: 0.5rem;
    overflow: auto;
    height: 100%;
    padding: 0.5rem;
  }
  .line {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
    align-items: center;
  }
  .group {
    display: grid;
    gap: 0.3rem;
    justify-items: start;
    padding-block: 0.4rem;
    border-bottom: 1px solid var(--ImGui_Separator);
  }
  .warning {
    color: var(--ImGui_PlotHistogram);
  }
  p {
    margin: 0.3rem 0;
  }
  strong {
    overflow-wrap: anywhere;
  }
</style>
