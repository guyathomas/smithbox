<!-- What is over a list: options, a search and buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'

  interface Props {
    title: string
    cog: () => MenuItem[]
    onsearch: (text: string, exact: boolean) => void
    /** Enter in the search. */
    onleave?: () => void
    children?: Snippet
  }
  let { title, cog, onsearch, onleave, children }: Props = $props()
</script>

<div class="top">
  <Menu icon="Cogs" label={t('FILE_List_Options', title)} items={cog} />
  <div class="search">
    <SearchField value="" onfilter={onsearch} {onleave} label={t('FILE_List_Search', title)} />
  </div>
  {@render children?.()}
</div>

<style>
  .top {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 7rem;
    min-width: 0;
  }
</style>
