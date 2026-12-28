<script lang="ts">
  import { untrack } from 'svelte'
  import { Button, Checkbox, RangeField, Section, Select } from '$lib/kit'
  import type { Scope, Search } from '../../../bindings/ed-maptools/nav'
  import { c, tip, type Panel, stitchSearch } from './state.svelte'
  const { page, send }: Panel = $props()
  const search = $state<Search>(untrack(() => ({ ...(page.stitch?.search ?? stitchSearch('All')) })))
  const scopes: Scope[] = ['All', 'Picked', 'Model']
  const limits = [
    ['separation', 'Separation', 0.01, 1],
    ['step', 'Step', 0.05, 3],
    ['overlap', 'Overlap', 0, 0.5],
  ] as const
  const preview = $derived(
    page.stitch && (Object.keys(search) as (keyof Search)[]).every((key) => search[key] === page.stitch?.search[key])
      ? page.stitch
      : null,
  )
  const none = $derived(
    !page.display.shown
      ? c('Stitch_Needs_Overlay')
      : search.scope === 'Picked' && !page.inspector
        ? c('Stitch_No_Pick')
        : search.scope === 'Model' && page.selected === null
          ? c('Stitch_No_Model')
          : false,
  )
  let removeBroken = $state(true)
  let addNew = $state(true)
  let updateGates = $state(true)
  let join = $state(5)
  let list = $state(false)
</script>

<Section title={c('Stitch_Header')} tip={tip('Stitch_Header')}>
  <Select
    label={c('Stitch_Header')}
    value={search.scope}
    options={scopes.map((value) => ({ value, label: c('Stitch_Scope_' + value) }))}
    onselect={(v) => (search.scope = v as Scope)}
  />
  {#if page.roster?.hasNvc}
    <Checkbox checked={search.neighbours} tip={tip('Stitch_Neighbours')} onchange={(v) => (search.neighbours = v)}>
      {c('Stitch_Neighbours')}
    </Checkbox>
    <Checkbox
      checked={search.createNvcs}
      disabled={!search.neighbours}
      tip={tip('Stitch_Create_Nvc')}
      onchange={(v) => (search.createNvcs = v)}
    >
      {c('Stitch_Create_Nvc')}
    </Checkbox>
  {/if}
  <Checkbox checked={search.openOnly} tip={tip('Stitch_Open_Only')} onchange={(v) => (search.openOnly = v)}>
    {c('Stitch_Open_Only')}
  </Checkbox>
  {#each limits as [key, name, min, max]}
    <div class="line">
      <span>{c('Stitch_' + name)}</span>
      <RangeField
        label={c('Stitch_' + name)}
        range={{ min, max, perUnit: 100 }}
        bare
        value={search[key]}
        onchange={(v) => (search[key] = v)}
      />
      <span>m</span>
    </div>
  {/each}
  {#if none}<p>{none}</p>{/if}
  <Button
    primary
    disabled={none}
    tip={tip('Stitch_Find')}
    onclick={() => send({ kind: 'FindStitch', search: { ...search } })}
  >
    {c('Stitch_Find')}
  </Button>
</Section>
{#if preview}
  <p>{c('Stitch_Result', preview.checked, preview.broken, preview.inMap, preview.reverse, preview.cross)}</p>
  {#if page.roster?.hasNvc}
    <p>
      {preview.neighbours.length
        ? c('Stitch_With_Neighbours', preview.neighbours.join(', '))
        : c('Stitch_No_Neighbours')}
    </p>
    {#if preview.created.length}<p>{c('Stitch_New_Nvcs', preview.created.join(', '))}</p>{/if}
  {/if}
  {#if preview.broken || preview.added}
    <Checkbox checked={removeBroken} tip={tip('Stitch_Remove_Broken')} onchange={(v) => (removeBroken = v)}>
      {c('Stitch_Remove_Broken')}
    </Checkbox>
    <Checkbox checked={addNew} tip={tip('Stitch_Add_New')} onchange={(v) => (addNew = v)}>
      {c('Stitch_Add_New')}
    </Checkbox>
    <Checkbox checked={updateGates} tip={tip('Stitch_Update_Gates')} onchange={(v) => (updateGates = v)}>
      {c('Stitch_Update_Gates')}
    </Checkbox>
    {#if updateGates}
      <div class="line">
        <span>{c('Gates_Join')}</span>
        <RangeField
          value={join}
          range={{ min: 0.5, max: 20, perUnit: 10 }}
          bare
          label={c('Gates_Join')}
          onchange={(v) => (join = v)}
        />
      </div>
    {/if}
    <Button
      primary
      tip={tip('Stitch_Apply')}
      disabled={!((removeBroken && preview.broken) || (addNew && preview.added))}
      onclick={() =>
        send({ kind: 'ApplyStitch', apply: { search: { ...search }, removeBroken, addNew, updateGates, join } })}
    >
      {c('Stitch_Apply')}
    </Button>
    <Section title={c('Stitch_List_Header')} tip={tip('Stitch_List_Header')} bind:open={list}>
      {#if list}
        {#each preview.list as line, i (i)}<p>{line}</p>{/each}
        {#if preview.more}<p>{c('Stitch_List_More', 200)}</p>{/if}
      {/if}
    </Section>
  {:else}
    <p>{c('Stitch_Nothing')}</p>
  {/if}
{/if}
