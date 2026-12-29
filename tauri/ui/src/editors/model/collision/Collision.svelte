<script lang="ts">
  import { Button, Checkbox, EmptyState, ErrorPanel, HelpButton, Section, Select, Tabs, t } from '$lib/kit'
  import Brush from '$lib/collision/Brush.svelte'
  import type { Layer } from '../../../bindings/ed-model/collision'
  import { l, label, m, mt, tip, useCollision, type Tab } from './state.svelte'
  import Cursor from './Cursor.svelte'
  import Material from './Material.svelte'
  import Create from './Create.svelte'
  import Remap from './Remap.svelte'

  const tool = useCollision()
  const page = $derived(tool.page)
  const chosen = $derived(page?.layers.find((v) => v.layer === page?.display.layer))
  const dirty = $derived(page?.layers.filter((v) => v.painted || v.moved) ?? [])
  const pending = $derived(
    m(
      'Pending_Status',
      dirty.length,
      dirty.reduce((n, l) => n + l.moved, 0),
      dirty.reduce((n, l) => n + l.painted, 0),
    ),
  )
  const active = $derived(page?.display.mode === 'Edit')
  const tabs: Tab[] = ['Edit', 'Material', 'Create', 'Remap']
  const entries = $derived(
    tabs.map((id) => ({
      id,
      label: id === 'Remap' ? l('Remap_Header') : m('Tab_' + id),
      tip: id === 'Remap' ? tip('Remap_Header') : mt('Tab_' + id),
    })),
  )
  const editable = $derived(!!chosen?.bodies)
</script>

<div class="collision" aria-busy={tool.busy}>
  {#if tool.error}<ErrorPanel error={tool.error} onretry={tool.retry} />{/if}
  {#if page && chosen}
    <div class="row">
      <HelpButton title={l('Header')} texts={[l('Description')]} />
      <Checkbox checked={tool.showing} onchange={tool.show} tip={mt('Show_Collision')}>{m('Show_Collision')}</Checkbox>
      {#if page.layers.length > 1}
        <Select
          disabled={tool.busy}
          label={m('Layer_Header')}
          value={chosen.layer}
          options={page.layers.map((v) => ({ value: v.layer, label: label(v.layer) }))}
          tip={tip('Layer_Input')}
          onselect={(value) => tool.update({ layer: value as Layer, mode: 'Off', hidden: [] })}
        />
      {/if}
    </div>
    {#if chosen.error}<p role="alert">{chosen.error}</p>
    {:else if !chosen.exists}<p>{l(page.layers.length === 1 ? 'Create_No_File' : 'Layer_None', chosen.name)}</p>
    {:else if !editable}<p>{l('Layer_Unsupported', chosen.name)}</p>
    {:else}<p>{l('Layer_File', chosen.name, chosen.triangles, chosen.path ?? tool.model?.name ?? '')}</p>{/if}
    {#if !tool.showing && page.display.mode !== 'Off'}<p class="warning">{m('Mode_Collision_Hidden')}</p>{/if}
    {#if page.changed}
      <Section title={m('Pending_Header')}>
        <p class="warning">{pending}</p>
        {#each dirty as file}<p>{m('Pending_File', file.name, file.moved, file.painted)}</p>{/each}
        <div class="row">
          <Button disabled={tool.busy} tip={tip('Commit')} onclick={() => tool.send({ kind: 'Commit' })}>
            {m('Commit')}
          </Button>
          <Button disabled={tool.busy} tip={mt('Discard')} onclick={() => tool.send({ kind: 'Discard' })}>
            {m('Discard')}
          </Button>
        </div>
      </Section>
    {/if}
    {#if tool.message}<p role="status">{tool.message}</p>
    {:else if page.layers.some((v) => v.dirty)}<p role="status">{l('Unsaved')}</p>{/if}
    {#if tool.busy}<p role="status">{t('KIT_Loading')}</p>{/if}
    <div class="tabs" inert={tool.busy}>
      <Tabs tabs={entries} bind:selected={() => tool.tab, (id) => tool.choose(id as Tab)} label={l('Header')}>
        {#snippet end()}
          {#if tool.tab !== 'Remap'}<HelpButton title={m('Tab_' + tool.tab)} texts={[l('Help_' + tool.tab)]} />{/if}
        {/snippet}
        {#snippet children(tab)}
          {const panel = $derived({ page, busy: tool.busy, send: tool.send, update: tool.update })}
          <div class="body">
            {#if tab === 'Edit'}
              <p>{l('Edit_Description')}</p>
              <Button
                disabled={!editable}
                tip={mt(active ? 'Stop' : 'Start')}
                onclick={() => tool.update({ mode: active ? 'Off' : 'Edit' })}
              >
                {m(active ? 'Stop' : 'Start')}
              </Button>
              <Cursor {page} />
              <Brush />
            {:else if tab === 'Material'}
              <Material {...panel} />
            {:else if tab === 'Create'}
              <Create {...panel} />
            {:else if tab === 'Remap'}
              <Remap {...panel} />
            {/if}
          </div>
        {/snippet}
      </Tabs>
    </div>
  {:else if !tool.model}<EmptyState title={l('No_Model')} />
  {:else if !tool.error}<p role="status">{t('KIT_Loading')}</p>{/if}
</div>

<style>
  .collision,
  .body {
    display: flex;
    flex-direction: column;
    gap: 0.42rem;
    min-width: 0;
  }
  .row,
  .body :global(.row) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .collision :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .collision {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0.5rem;
  }
  .tabs {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 13rem;
    min-width: 0;
  }
  .collision :global([role='tablist']) {
    flex-wrap: wrap;
  }
  .warning,
  .collision :global(.warning) {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  .body {
    padding: 0.42rem 0.16rem 0.42rem 0;
  }
  .body :global(.items) {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.2rem;
    max-height: 16rem;
    overflow: auto;
  }
  .body :global(.surface) {
    display: inline-block;
    width: 0.85em;
    height: 0.85em;
    border-radius: 0.15em;
  }
  .body :global(.actions) {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
