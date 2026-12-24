<!-- What is over each list: its options, its search and its buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'
  import type { Search } from '../../../bindings/ed-gparam/ui'

  interface Props {
    /** The name of the list. */
    title: string
    cog: () => MenuItem[]
    search: Search
    onsearch: (text: string, exact: boolean) => unknown
    /** Enter in the search. */
    onleave: () => void
    children?: Snippet
  }

  let { title, cog, search, onsearch, onleave, children }: Props = $props()
</script>

<div class="top">
  <Menu icon="Cogs" label={t('GPARAM_List_Options', title)} items={cog} />
  <div class="search">
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={onsearch}
      {onleave}
      label={t('GPARAM_List_Search', title)}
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
