<!-- What is over the lists: options, a search and buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'
  import type { Search } from './search'

  interface Props {
    title: string
    cog: () => MenuItem[]
    search: Search
    onsearch: (search: Search) => void
    /** Enter in the search. */
    onleave?: () => void
    children?: Snippet
  }
  let { title, cog, search, onsearch, onleave, children }: Props = $props()
</script>

<div class="top">
  <Menu icon="Cogs" label={t('TEXVIEW_List_Options', title)} items={cog} />
  <div class="search">
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={(text, exact) => onsearch({ text, exact })}
      {onleave}
      label={t('TEXVIEW_List_Search', title)}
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
