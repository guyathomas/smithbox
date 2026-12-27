<!-- What both tools ask of an object: its map, list, type and name. -->
<script lang="ts">
  import { Checkbox, Select, t, TextField, tooltip } from '$lib/kit'
  import type { MapQueryCategory } from '../../../bindings/ed-maptools/query'
  import type { MassEditForm, SearchForm } from './state.svelte'
  import { categories, optionsOf } from './texts'

  interface Props {
    form: SearchForm | MassEditForm
    /** After one of them was left with another text. */
    oncommit?: () => void
    onlist?: () => void
  }
  let { form, oncommit, onlist }: Props = $props()
</script>

{#snippet label(key: string)}
  <span class="kit-cut" {@attach tooltip({ text: t(`${key}_TT`), wide: true })}>{t(key)}</span>
{/snippet}

{#snippet text(key: 'map' | 'type' | 'name', name: string)}
  {@render label(name)}
  <TextField
    value={form[key]}
    oncommit={(typed) => {
      form[key] = typed
      oncommit?.()
    }}
    label={t(name)}
    {@attach tooltip({ text: t(`${name}_TT`), wide: true })}
  />
{/snippet}

<div class="names">
  {#if form.scope === 'AllMaps'}{@render text('map', 'MAP_SearchTool_Map')}{/if}
  {@render label('MAP_SearchTool_Category')}
  <Select
    value={form.category}
    options={optionsOf(categories)}
    onselect={(category) => {
      form.category = category as MapQueryCategory
      onlist?.()
    }}
    label={t('MAP_SearchTool_Category')}
    tip={t('MAP_SearchTool_Category_TT')}
  />
  {@render text('type', 'MAP_SearchTool_Type')}
  {@render text('name', 'MAP_SearchTool_Name')}
</div>
<div class="options">
  <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('MAP_SearchTool_Exact_TT')}>
    {t('MAP_SearchTool_Exact')}
  </Checkbox>
  <Checkbox
    checked={form.ignoreDummies}
    onchange={(on) => void (form.ignoreDummies = on)}
    tip={t('MAP_SearchTool_Ignore_Dummies_TT')}
  >
    {t('MAP_SearchTool_Ignore_Dummies')}
  </Checkbox>
</div>

<style>
  .names {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .options {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 1rem;
  }
</style>
