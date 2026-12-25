<!-- What is over the lists and the properties: options, a search and buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'
  import type { PropertySearch } from '../../../bindings/ed-material/edit'

  interface Props {
    title: string
    cog?: () => MenuItem[]
    search: PropertySearch
    onsearch: (text: string, exact: boolean) => unknown
    /** Enter in the search. */
    onleave?: () => void
    children?: Snippet
  }
  let { title, cog, search, onsearch, onleave, children }: Props = $props()
</script>

<div class="top">
  {#if cog}<Menu icon="Cogs" label={t('MAT_List_Options', title)} items={cog} />{/if}
  <div class="search">
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={onsearch}
      {onleave}
      label={t('MAT_List_Search', title)}
    />
  </div>
  {@render children?.()}
</div>

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 6rem;
    min-width: 0;
  }
</style>
