<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Rows, Section, Tabs, t } from '$lib/kit'
  import type { Comparison, Row } from '../../../bindings/ed-maptools/browsers'
  import { run } from '../../map/ui/shared.svelte'
  import { browser } from './shared'

  const l = (key: string, ...args: unknown[]) => t('MAP_Vanilla_Tool_' + key, ...args)
  const { api, view, outdated, focus } = browser()
  const page = resource(() => api.call('map/browser/current', view.view), { outdated })
  let snapshot = $state.raw<Comparison>()
  let busy = $state(false)
  let tab = $state('Modified')
  const current = $derived(page.value)
  const active = $derived(
    !!snapshot &&
      snapshot.source.view === view.view &&
      current?.map === snapshot.source.map &&
      current?.revision === snapshot.source.revision,
  )
  const tabs = $derived([
    { id: 'Modified', label: l('Tab_Modified', snapshot?.modified.length ?? 0) },
    { id: 'Added', label: l('Tab_Added', snapshot?.added.length ?? 0) },
    { id: 'Removed', label: l('Tab_Removed', snapshot?.removed.length ?? 0) },
  ])
  async function compare() {
    if (!current || busy) return
    busy = true
    try {
      snapshot = await api.startTask('map/browser/compare', current).done
      tab = snapshot.modified.length
        ? 'Modified'
        : snapshot.added.length
          ? 'Added'
          : snapshot.removed.length
            ? 'Removed'
            : 'Modified'
    } finally {
      busy = false
    }
  }
  async function restore(place: number) {
    if (!active || !snapshot || busy) return
    busy = true
    try {
      await api.call('map/browser/restore', { source: snapshot.source, place })
      page.refresh()
    } finally {
      busy = false
    }
  }
</script>

{#snippet entries(rows: Row[])}
  {#if rows.length}
    <Rows count={rows.length} rowHeight={2.35}>
      {#snippet row(i)}
        {#if rows[i]}
          <Button
            plain
            disabled={!active || busy}
            tip={l(active ? 'Select_TT' : 'Stale_TT')}
            onclick={() => focus([rows[i]!.object])}
          >
            {rows[i].kind} · {rows[i].name}
          </Button>
        {/if}
      {/snippet}
    </Rows>
  {:else}<p>{l('None')}</p>{/if}
{/snippet}

<div class="tool">
  {#if page.error}<ErrorPanel error={page.error} compact onretry={page.refresh} />{/if}
  <Section title={l('Actions_Header')}>
    <p>{l('Hint')}</p>
    {#if current}
      <div class="line">
        <Button disabled={busy} tip={l('Compare_TT', current.name)} onclick={() => run(compare())}>
          {l('Compare')}
        </Button>
        <strong>{current.name}</strong>
      </div>
    {:else if !page.loading}
      <p>{l('No_Map')}</p>
    {/if}
  </Section>
  {#if snapshot}
    <h4>{l('Results_Header', snapshot.source.name)}</h4>
    {#if !active}
      <p class="stale" role="status">{l(current ? 'Out_Of_Date' : 'Unloaded')}</p>
    {/if}
    {#if snapshot.available}
      <p>{l('Summary', snapshot.modified.length, snapshot.added.length, snapshot.removed.length)}</p>
      <Tabs {tabs} selected={tab} onselect={(id) => (tab = id)} label={t('MAP_ToolWindow_Vanilla_Compare')} />
      <div class="list">
        {#if tab === 'Modified'}
          {@render entries(snapshot.modified)}
        {:else if tab === 'Added'}
          {@render entries(snapshot.added)}
        {:else if snapshot.removed.length}
          <Rows count={snapshot.removed.length} rowHeight={2.35}>
            {#snippet row(i)}
              {#each snapshot?.removed.slice(i, i + 1) ?? [] as removed (removed.place)}
                <div class="line">
                  <Button disabled={!active || busy} tip={l('Restore_TT')} onclick={() => run(restore(removed.place))}>
                    {l('Restore')}
                  </Button>
                  <span>{removed.kind} · {removed.name}</span>
                </div>
              {/each}
            {/snippet}
          </Rows>
        {:else}<p>{l('None')}</p>{/if}
      </div>
    {:else}
      <p>{t('MAP_Vanilla_Compare_No_Vanilla', snapshot.source.name)}</p>
    {/if}
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem;
    height: 100%;
    overflow: auto;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .line span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .stale {
    color: var(--ImGui_PlotHistogram);
  }
  .list {
    flex: 1;
    min-height: 12rem;
  }
  p,
  h4 {
    margin: 0.2rem 0;
  }
</style>
