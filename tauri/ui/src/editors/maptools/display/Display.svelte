<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, RangeField, Section, Select, Tabs } from '$lib/kit'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import type { EditSet, Mode, Page, Neighbour } from '../../../bindings/ed-maptools/display'
  import { er, l, labels, numbers, type Send } from './actions'
  import Auto from './Auto.svelte'
  import Grid from './Grid.svelte'
  import Presets from './Presets.svelte'

  const { api, view } = useMaps()
  const answer = resource(() => api.call('map/display/page', view.view), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const page = $derived(answer.value)
  const modes: Mode[] = ['Stored', 'Merged', 'Replaced', 'NoAlternate']
  const tabs = $derived(['View', 'Selection', 'Edit', 'Auto'].map((id) => ({ id, label: l('Tab_' + id) })))
  let tab = $state('View')
  let error = $state.raw<unknown>()
  let working = $state(false)
  let assigning = $state(false)
  const busy = $derived(working || assigning)
  let count = $state(8)
  let agreement = $state(50)
  let display = $state(true)
  let suggestions = $state.raw<Neighbour[]>()
  const send: Send = async (action) => {
    if (!page || busy) return
    working = true
    error = undefined
    try {
      const result = await api.call('map/display/action', { view: view.view, stamp: page.stamp, action })
      suggestions = action.kind === 'Suggest' ? result.suggestions : undefined
    } catch (e) {
      error = e
    } finally {
      working = false
      answer.refresh()
    }
  }
</script>

{#snippet selection(p: Page)}
  {#if p.selected.length}
    <div class="bar">
      <Button disabled={busy} tip={l('Isolate_TT')} onclick={() => send({ kind: 'Selection', replace: true })}>
        {l('Isolate')}
      </Button>
      <Button disabled={busy} tip={l('Show_Selection_TT')} onclick={() => send({ kind: 'Selection', replace: false })}>
        {l('Show_Selection')}
      </Button>
      <Button
        disabled={busy}
        tip={l('View_From_Collision_TT')}
        onclick={() => send({ kind: 'ViewFrom', connect: false })}
      >
        {l('View_From_Collision')}
      </Button>
      {#if p.selected.some((s) => s.connect)}
        <Button
          disabled={busy}
          tip={l('View_From_Connect_TT')}
          onclick={() => send({ kind: 'ViewFrom', connect: true })}
        >
          {l('View_From_Connect')}
        </Button>
      {/if}
    </div>
  {:else}
    <p>{l('Selection_None')}</p>
  {/if}
{/snippet}

{#snippet nearby()}
  <Section title={l('Nearby_Header')} tip={l('Nearby_Header_TT')}>
    <label>
      {l('Nearby_Count', count)}
      <RangeField
        label={l('Nearby_Count', count)}
        value={count}
        bare
        range={{ min: 1, max: 32, step: 1 }}
        onchange={(v) => (count = v)}
      />
    </label>
    <label>
      {l('Nearby_Agreement', agreement + '%')}
      <RangeField
        label={l('Nearby_Agreement', agreement + '%')}
        value={agreement}
        bare
        range={{ min: 10, max: 100, step: 1 }}
        onchange={(v) => (agreement = v)}
      />
    </label>
    <Checkbox checked={display} tip={l('Nearby_Display_TT')} onchange={(v) => (display = v)}>
      {l('Nearby_Display')}
    </Checkbox>
    <Button
      disabled={busy}
      tip={l('Nearby_Assign_TT')}
      onclick={() => send({ kind: 'Suggest', count, agreement: agreement / 100, display })}
    >
      {l('Nearby_Assign')}
    </Button>
    {#if suggestions}
      {const skipped = $derived(suggestions.filter((s) => !s.draw).length)}
      {#each suggestions as s, i (i)}
        {#if s.draw}
          <p>
            {l('Nearby_Result_Draw', s.name, numbers(s.draw.groups), s.draw.count, s.draw.far.toFixed(2))}
            {#if s.display}{l('Nearby_Result_Display', numbers(s.display.groups))}{/if}
          </p>
        {/if}
      {:else}
        <p>{l('Nearby_Result_Unchanged')}</p>
      {/each}
      {#if skipped}<p>{l('Nearby_Result_Skipped', skipped)}</p>{/if}
    {/if}
  </Section>
{/snippet}

{#snippet editor(p: Page)}
  <Section title={l('EditSet_Header')} tip={l('EditSet_TT')}>
    <Select
      label={l('EditSet_Header')}
      value={p.edit}
      disabled={busy}
      options={p.sets.map((value) => ({ value, label: l('EditSet_' + value + (value === 'Main' ? er(p) : '')) }))}
      onselect={(v) => send({ kind: 'Edit', set: v as EditSet })}
    />
    <small>{l('EditSet_' + p.edit + '_TT' + (p.edit === 'Main' ? er(p) : ''))}</small>
    {#if p.columns.some((c) => c.total)}
      <h4>{l('Copy_Header')}</h4>
      <div class="bar">
        {#each labels(p) as label, column (column)}
          {const key = $derived(column ? 'Copy_To_Display' : 'Copy_To_Draw')}
          <Button
            disabled={busy || !p.columns[column]!.total}
            tip={p.edit === 'Main' ? l(key + '_TT' + er(p)) : l('Copy_Header_TT')}
            onclick={() => send({ kind: 'Copy', column })}
          >
            {p.edit === 'Main' ? l(key + er(p)) : label}
          </Button>
        {/each}
      </div>
    {:else}<p>{l('Edit_No_Targets')}</p>{/if}
  </Section>
  <p>{l('Edit_Hint')}</p>
  <Grid page={p} edit={true} {send} {busy} />
{/snippet}

<div class="tool">
  {#if answer.error}<ErrorPanel error={answer.error} onretry={answer.refresh} />{/if}
  {#if error}<ErrorPanel
      {error}
      compact
      onretry={() => {
        error = undefined
        answer.refresh()
      }}
    />{/if}
  {#if page}
    <div class="bar">
      {#each [true, false] as enabled (enabled)}
        {const key = $derived(enabled ? 'Show_All' : 'Hide_All')}
        <Button disabled={busy} tip={l(key + '_TT')} onclick={() => send({ kind: 'ShowAll', enabled })}>
          {l(key)}
        </Button>
      {/each}
      {#if page.loader}
        <Select
          label={l('Preview_Header')}
          value={page.mode}
          disabled={busy}
          options={modes.map((value) => ({ value, label: l('Loader_' + value) }))}
          onselect={(v) => send({ kind: 'Loader', mode: v as Mode })}
        />
      {/if}
    </div>
    {#if page.scope}
      {const scope = $derived(page.scope)}
      <p>
        {scope.connect
          ? l('Connect_View_Status', scope.connect, scope.collision)
          : l('Collision_View_Status', scope.collision)}
      </p>
      <p>{l('Collision_View_Maps', scope.shown.join(', '))}</p>
      {#if scope.navmeshes || scope.extra.length}
        <p>{l('Back_Mask_Status', scope.navmeshes, scope.extra.join(', '))}</p>
        {#if scope.extra.length}
          <Button tip={l('Back_Mask_Select_TT')} disabled={busy} onclick={() => send({ kind: 'Linked' })}>
            {l('Back_Mask_Select')}
          </Button>
        {/if}
      {/if}
      {#if scope.unplaced}<p>{l('Back_Mask_Unplaced', scope.unplaced)}</p>{/if}
      <Button disabled={busy} tip={l('Connect_View_Stop_TT')} onclick={() => send({ kind: 'ClearScope' })}>
        {l('Connect_View_Stop')}
      </Button>
    {/if}
    {#if !page.maps.length}<p>{l('Empty_No_Maps')}</p>{/if}
    <Tabs
      {tabs}
      selected={tab}
      label={l('Header')}
      onselect={(v) => {
        if (!busy) tab = v
      }}
    >
      {#snippet children(id)}
        {#if page}
          {#if id === 'View'}
            <p>{l('Tab_View_Hint')}</p>
            {@render selection(page)}
            <Presets {send} {busy} />
            <Grid {page} edit={false} {send} {busy} />
          {:else if id === 'Selection'}
            {@render selection(page)}
            {#if page.selected.length}
              <Section title={l('Visibility_Header')} tip={l('Visibility_Header_TT')}>
                {#each page.selected as row, i (i)}
                  <article>
                    <p>
                      {!row.draw.some(Boolean)
                        ? l('Visibility_Always', row.name)
                        : l(row.visible ? 'Visibility_Shown' : 'Visibility_Hidden', row.name, numbers(row.draw))}
                    </p>
                    {#if row.inherited}<small>{l('Target_Inherited', row.owner, row.users)}</small>{/if}
                    <div>{l('Column_Target_Draw' + er(page))} · {numbers(row.draw)}</div>
                    <div>{l('Column_Target_Display' + er(page))} · {numbers(row.display)}</div>
                  </article>
                {/each}
              </Section>
              {@render nearby()}
            {/if}
          {:else if id === 'Edit'}
            {@render editor(page)}
          {:else}
            <Auto {page} {busy} working={(v) => (assigning = v)} refresh={answer.refresh} />
          {/if}
        {/if}
      {/snippet}
    </Tabs>
  {/if}
</div>

<style>
  .tool {
    min-height: 0;
    overflow: auto;
    padding: 0.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
  article {
    padding: 0.35rem 0;
    border-bottom: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    overflow-wrap: anywhere;
  }
  p,
  h4 {
    margin: 0.4rem 0;
  }
  label {
    display: grid;
    gap: 0.3rem;
    margin-bottom: 0.4rem;
  }
  small {
    display: block;
    color: var(--kit-muted);
  }
</style>
