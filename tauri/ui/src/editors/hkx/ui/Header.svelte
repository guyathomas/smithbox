<!-- What is over the lists: options, a search and buttons. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'

  interface Props {
    title: string
    /** What is searched for when the panel opens. */
    start?: { text: string; exact: boolean }
    cog?: () => MenuItem[]
    onsearch: (text: string, exact: boolean) => void
    /** Enter in the search. */
    onleave?: () => void
    children?: Snippet
  }
  let { title, start = { text: '', exact: false }, cog, onsearch, onleave, children }: Props = $props()
  let search = $state.raw(untrack(() => start))
</script>

<div class="top">
  {#if cog}<Menu icon="Cogs" label={t('HAVOK_UI_Options', title)} items={cog} />{/if}
  <div class="search">
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={(text, exact) => {
        search = { text, exact }
        onsearch(text, exact)
      }}
      {onleave}
      label={t('HAVOK_UI_Search', title)}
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
