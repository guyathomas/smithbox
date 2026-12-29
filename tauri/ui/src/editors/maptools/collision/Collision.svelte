<script lang="ts">
  import { Button, Checkbox, EmptyState, ErrorPanel, HelpButton, Section, Select, Tabs, t } from '$lib/kit'
  import type { Layer, Tab } from '../../../bindings/ed-maptools/collision'
  import { c, help, label, tabKey, tip, useCollision } from './state.svelte'
  import Edit from './Edit.svelte'
  import Material from './Material.svelte'
  import Merge from './Merge.svelte'
  import Subtract from './Subtract.svelte'
  import Cleanup from './Cleanup.svelte'
  import Create from './Create.svelte'

  const tool = useCollision()
  const page = $derived(tool.page)
  const tabs: Tab[] = ['Edit', 'Material', 'Create', 'Subtract', 'Merge', 'Cleanup']
  const entries = $derived(tabs.map((id) => ({ id, label: c(tabKey(id)), tip: tip(tabKey(id)) })))
  const glossary = [
    'Layers',
    'Files',
    'Binder',
    'Body',
    'Model',
    'Linked',
    'Radius',
    'Facing',
    'Material',
    'PlacementOrb',
    'FallProtection',
    'DropEdges',
    'Filter',
    'Commit',
  ]
  const moved = $derived(page?.pending.reduce((n, f) => n + f.vertices, 0) ?? 0)
  const painted = $derived(page?.pending.reduce((n, f) => n + f.repainted, 0) ?? 0)
  const tab = $derived(page?.display.tab ?? 'Edit')
  const layer = $derived(page?.display.layer ?? 'Low')
  const editing = $derived(tab === 'Edit' || tab === 'Material')
  let expanded = $state(false)
  let warnings = $state(false)
</script>

<div class="collision" aria-busy={tool.busy}>
  {#if tool.error}<ErrorPanel error={tool.error} onretry={tool.retry} />{/if}
  {#if page?.unavailable}
    <EmptyState title={page.unavailable} />
    {#if page.unavailable === c('Collision_Not_Loaded')}<Button onclick={tool.load}>{c('Show_Collision')}</Button>{/if}
  {:else if page && !page.maps.length}
    <EmptyState title={c('Cleanup_No_Map')} />
  {:else if page && page.version}
    <div class="top">
      <HelpButton
        title={c('Glossary_Header')}
        texts={glossary.map((term) => c('Glossary_' + term) + ' — ' + c('Glossary_' + term + '_Text'))}
      />
      <Checkbox checked={tool.visible} onchange={tool.show} tip={tip('Show_Collision')}>{c('Show_Collision')}</Checkbox>
      {#if editing}
        <Select
          label={c('Layer_Header')}
          value={layer}
          tip={tip('Layer_Input')}
          options={page.layers.map((value) => ({ value, label: label(value) }))}
          onselect={(value) => tool.update({ layer: value as Layer })}
        />
      {/if}
    </div>
    {#if !tool.visible && page.display.mode !== 'Off'}<p class="warning">{c('Mode_Collision_Hidden')}</p>{/if}
    {#if editing && !page.visible.includes(layer)}
      <p>{c('Layer_Hidden', label(layer))}</p>
      <Button onclick={() => tool.showLayer(layer)} tip={tip('Layer_Display')}>
        {c('Layer_Display', label(layer))}
      </Button>
    {/if}
    {#if page.pending.length}
      <Section title={c('Pending_Header')} bind:open={expanded}>
        <p>{c('Pending_Status', page.pending.length, moved, painted)}</p>
        {#if expanded}
          <div class="items">
            {#each page.pending as file}
              <Button
                plain
                disabled={file.object === null}
                onclick={() => tool.send({ kind: 'Frame', object: file.object! })}
              >
                {c('Pending_File', file.name, file.vertices, file.repainted)}
              </Button>
            {/each}
          </div>
        {/if}
      </Section>
      {#if !expanded}<p>{c('Pending_Status', page.pending.length, moved, painted)}</p>{/if}
      <div class="actions">
        <Button disabled={tool.busy || page.stale} tip={tip('Commit')} onclick={() => tool.send({ kind: 'Commit' })}>
          {c('Commit')}
        </Button>
        <Button disabled={tool.busy} tip={tip('Discard')} onclick={() => tool.send({ kind: 'Discard' })}>
          {c('Discard')}
        </Button>
      </div>
    {/if}
    {#if tool.status}<p role="status" class="result">{tool.status}</p>{/if}
    {#if tool.wrote}<p>{c('Save_Note')}</p>{/if}
    {#if page.warnings.length}
      <Section title={t('MAP_SaveCheck_Show_Warnings') + ' (' + page.warnings.length + ')'} bind:open={warnings}>
        {#if warnings}<div class="items">
            {#each page.warnings as warning}<p class="warning">{warning}</p>{/each}
          </div>{/if}
      </Section>
    {/if}
    {#if tool.busy}<p role="status">{t('KIT_Loading')}</p>{/if}
    <div class="tabs" inert={tool.busy || page.stale}>
      <Tabs
        tabs={entries}
        selected={tab}
        label={c('Header')}
        onselect={(id) => tool.update({ tab: id as Tab, mode: 'Off' })}
      >
        {#snippet end()}
          <HelpButton title={c(tabKey(tab))} texts={help(tab)} />
        {/snippet}
        {#snippet children(active)}
          <div class="body">
            {#if active === 'Edit'}<Edit {page} update={tool.update} />
            {:else if active === 'Material'}<Material {page} update={tool.update} send={tool.send} />
            {:else if active === 'Create'}<Create {page} submit={tool.create} created={tool.created} send={tool.send} />
            {:else if active === 'Merge'}<Merge {page} send={tool.send} />
            {:else if active === 'Subtract'}<Subtract {page} update={tool.update} send={tool.send} />
            {:else if active === 'Cleanup'}<Cleanup {page} send={tool.send} />
            {/if}
          </div>
        {/snippet}
      </Tabs>
    </div>
  {:else if !tool.error}
    <p role="status">{t('KIT_Loading')}</p>
  {/if}
</div>

<style>
  .collision,
  .body,
  .tabs {
    display: flex;
    flex-direction: column;
    gap: 0.38rem;
    min-width: 0;
  }
  .collision {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0.5rem;
  }
  .tabs {
    flex: 1;
    min-height: 13rem;
  }
  .collision :global([role='tablist']) {
    flex-wrap: wrap;
  }
  .body {
    padding: 0.4rem 0.16rem 0.4rem 0;
  }
  .collision :global(p) {
    margin: 0;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .collision :global(.warning) {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  .result {
    color: var(--kit-accent);
  }
  .top,
  .collision :global(.actions) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }
  .top > :global(:last-child) {
    flex: 1;
    min-width: min(7rem, 100%);
  }
  .collision :global(.actions > *) {
    flex: 1;
  }
  .collision :global(.items) {
    max-height: 15rem;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    overflow: auto;
  }
  .collision :global(.points) {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.25rem;
  }
  .collision :global(.surface) {
    display: inline-block;
    width: 0.85rem;
    height: 0.85rem;
    border: 1px solid var(--kit-line);
    vertical-align: middle;
  }
</style>
