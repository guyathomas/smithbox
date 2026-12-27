<!-- What is over the two lists: options, a search and buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'

  interface Props {
    title: string
    search: { text: string; exact: boolean }
    cog: () => MenuItem[]
    exactTip?: string
    onsearch: (text: string, exact: boolean) => void
    /** Enter in the search. */
    onleave?: () => void
    children?: Snippet
  }
  let { title, search, cog, exactTip, onsearch, onleave = () => {}, children }: Props = $props()
</script>

<div class="top">
  <Menu icon="Cogs" label={t('MAP_List_Options', title)} items={cog} />
  <div class="search">
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={onsearch}
      {exactTip}
      {onleave}
      label={t('MAP_List_Search', title)}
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
