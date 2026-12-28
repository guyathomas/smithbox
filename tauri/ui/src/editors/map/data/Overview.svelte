<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, VanillaMark, tooltip } from '$lib/kit'
  import type { DataInfo } from '../../../bindings/ed-map/data'
  import { copyText, run, useMaps } from '../ui/shared.svelte'
  import { caption as c, changed } from './table'

  let { data }: { data: DataInfo } = $props()
  const { api, view, shared } = useMaps()
  const options = { outdated: (event: import('$lib/api').Event) => changed(event, api.id, view.view) }
  const result = resource(() => api.call('map/data/overview', { view: view.view, map: data.map }), options)
  const summary = $derived(result.value)
  const removed = resource(
    () => (summary?.removed ? api.call('map/vanilla/removed', { map: data.map }) : Promise.resolve([])),
    options,
  )
  const select = (object: number) => run(shared.select(api, view.view, object))
  let allIssues = $state(false)
  let allChanges = $state(false)
  let allModels = $state(false)
</script>

{#if result.error}
  <ErrorPanel error={result.error} onretry={result.refresh} />
{:else if summary}
  <div class="overview">
    <Section title={c('Overview')}>
      {#each data.groups as group (group.kind)}
        <p>{c(group.kind === 'Models' ? 'ModelsTab' : group.kind)}<strong>{group.count}</strong></p>
      {/each}
    </Section>
    <Section title={c('Check')}>
      <p>{c('Summary', summary.errors, summary.warnings)}</p>
      {#each summary.issues.slice(0, allIssues ? undefined : 12) as issue, i (i)}
        <button class={{ error: issue.severity === 'Error' }} onclick={() => select(issue.object)}>
          {issue.message}
        </button>
      {/each}
      {#if summary.issues.length > 12 && !allIssues}<Button plain onclick={() => (allIssues = true)}>
          {c('All')}
        </Button>{/if}
    </Section>
    <Section title={c('Ids')}>
      <p>{summary.uniqueIds ? c('Range', summary.uniqueIds, summary.minimum, summary.maximum) : c('None')}</p>
      {#if summary.maximum !== null}<p>{c('NextId', BigInt(summary.maximum) + 1n)}</p>{/if}
      {#if summary.gaps.length}
        <h4>{c('Gaps')}</h4>
        {#each summary.gaps as [a, b] (a)}
          <button onclick={() => copyText(a)} {@attach tooltip(c('CopyGap'))}>
            {a === b ? c('GapOne', a) : c('Gap', a, b, (BigInt(b) - BigInt(a) + 1n).toLocaleString())}
          </button>
        {/each}
      {/if}
    </Section>
    {#if summary.placed}
      <Section title={c('Placement')}>
        <p>{c('Always', summary.always, summary.placed)}</p>
        {#each summary.variations as { variation, parts, lots } (variation)}
          <p class={{ warning: lots === 0 || parts === 0 }}>
            <span>
              {c('Variation', variation)}
              {#if lots !== null}
                <small>{lots ? c('Lots', lots) : c('NoLots')}</small>
                {#if !parts}<small>{c('NoParts')}</small>{/if}
              {/if}
            </span>
            <strong>{parts}</strong>
          </p>
        {/each}
        {#each summary.randomRows as { row, parts, slots } (row)}
          <p class={{ warning: !slots }}>
            <span>
              {c('Random', row)}
              <small>{slots === null ? c('MissingRow') : slots ? c('Slots', slots) : c('NoSlots')}</small>
            </span>
            <strong>{parts}</strong>
          </p>
        {/each}
      </Section>
    {/if}
    <Section title={c('Models')}>
      {#each summary.mostUsed as model (model.object)}
        <button onclick={() => select(model.object)}>{model.name}<strong>{model.count}</strong></button>
      {:else}<p>{c('None')}</p>{/each}
      {#if summary.unused.length}
        <h4>{c('Unused')} ({summary.unused.length})</h4>
        {#each summary.unused.slice(0, allModels ? undefined : 12) as model (model.object)}
          <button onclick={() => select(model.object)}>{model.name}</button>
        {/each}
        {#if summary.unused.length > 12 && !allModels}<Button plain onclick={() => (allModels = true)}>
            {c('All')}
          </Button>{/if}
      {/if}
    </Section>
    <Section title={c('Changes')}>
      {#if data.needsVanilla}<p>{c('Loading')}</p>
      {:else}
        {#if summary.changes.length}
          <p>
            {c(
              'ChangeCounts',
              summary.changes.filter((item) => item.status === 'Added').length,
              summary.changes.filter((item) => item.status === 'Modified').length,
            )}
          </p>
        {/if}
        {#each summary.changes.slice(0, allChanges ? undefined : 12) as change (change.object)}
          <div class="change">
            <button onclick={() => select(change.object)}>
              <VanillaMark status={change.status}>{change.name}</VanillaMark>
            </button>
            {#if change.status === 'Modified'}
              <Button
                plain
                onclick={() => run(api.call('map/vanilla/revert', { objects: [change.object], paths: null }))}
              >
                {c('Revert', change.name)}
              </Button>
            {/if}
          </div>
        {:else}{#if !summary.removed}<p>{c('None')}</p>{/if}{/each}
        {#if summary.changes.length > 12 && !allChanges}<Button plain onclick={() => (allChanges = true)}>
            {c('All')}
          </Button>{/if}
        {#if summary.removed}
          <h4>{c('Removed')} ({summary.removed})</h4>
          {#if removed.error}<ErrorPanel error={removed.error} onretry={removed.refresh} />{/if}
          {#each removed.value ?? [] as row (row.place)}
            <Button plain onclick={() => run(api.call('map/vanilla/restore', { map: data.map, places: [row.place] }))}>
              {c('Restore', row.name || row.typeName)}
            </Button>
          {/each}
        {/if}
      {/if}
    </Section>
  </div>
{/if}

<style>
  .overview {
    display: grid;
    gap: 0.8rem;
    padding: 0.45rem;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr));
    align-items: start;
  }
  h4 {
    margin: 0.5rem 0 0.2rem;
  }
  button,
  p {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
    margin: 0;
    overflow-wrap: anywhere;
    min-height: var(--kit-row);
    padding: 0.25rem 0.35rem;
  }
  strong {
    font-variant-numeric: tabular-nums;
  }
  button {
    border: 0;
    text-align: left;
    width: 100%;
    cursor: pointer;
    font: inherit;
    color: inherit;
    background: none;
  }
  button:hover {
    background: var(--kit-faint);
    color: var(--kit-accent);
  }
  .error {
    color: var(--kit-error);
  }
  .warning {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  small {
    display: block;
  }
  .change {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    border-bottom: 1px solid var(--kit-line);
  }
</style>
