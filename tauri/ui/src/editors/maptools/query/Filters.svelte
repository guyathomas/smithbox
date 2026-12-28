<script lang="ts">
  import { Checkbox, Select, TextField } from '$lib/kit'
  import type {
    MapQuery as Query,
    MassScope,
    MapQueryCategory as QueryCategory,
  } from '../../../bindings/ed-maptools/query'
  import { categories, scopes, scopeLabel, searchText as s } from './shared.svelte'
  let {
    scope,
    query,
    change,
    onScope,
    mass = false,
    global = false,
  }: {
    scope: MassScope
    query: Query
    change: (patch: Partial<Query>) => void
    onScope: (scope: MassScope) => void
    mass?: boolean
    global?: boolean
  } = $props()
</script>

<div class="fields">
  {#if !global}
    <span>{s('Scope')}</span>
    <Select
      label={s('Scope')}
      value={scope}
      options={(mass ? scopes : scopes.slice(1, 3)).map((value) => ({ value, label: scopeLabel(value) }))}
      onselect={(value) => onScope(value as MassScope)}
    />
  {/if}
  {#if global || scope === 'AllMaps'}
    <span>{s('Map')}</span>
    <TextField label={s('Map')} value={query.map} oncommit={(map) => change({ map })} />
  {/if}
  <span>{s('Category')}</span>
  <Select
    value={query.category}
    label={s('Category')}
    options={categories.map((value) => ({ value, label: s('Category_' + value) }))}
    onselect={(value) => change({ category: value as QueryCategory })}
  />
  <span>{s('Type')}</span>
  <TextField label={s('Type')} value={query.type} oncommit={(type) => change({ type })} />
  <span>{s('Name')}</span>
  <TextField label={s('Name')} value={query.name} oncommit={(name) => change({ name })} />
</div>
<div class="checks">
  <Checkbox checked={query.exact} onchange={(exact) => change({ exact })}>{s('Exact')}</Checkbox>
  <Checkbox checked={query.ignoreDummies} onchange={(ignoreDummies) => change({ ignoreDummies })}>
    {s('Ignore_Dummies')}
  </Checkbox>
</div>

<style>
  .fields {
    display: grid;
    grid-template-columns: minmax(0, auto) minmax(5rem, 1fr);
    gap: 0.3rem 0.5rem;
    align-items: center;
  }
  .checks {
    display: flex;
    gap: 0.2rem 1rem;
    flex-wrap: wrap;
  }
</style>
