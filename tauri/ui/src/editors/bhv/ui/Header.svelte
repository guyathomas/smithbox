<!-- What is over the lists: options, a search and buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'

  interface Props {
    title: string
    cog?: () => MenuItem[]
    search?: { text: string; exact: boolean }
    /** What the search is for. */
    tip?: string
    /** Enter in the search. */
    onleave?: () => void
    children?: Snippet
  }
  let { title, cog, search = $bindable(), tip, onleave, children }: Props = $props()
</script>

<div class="top">
  {#if cog}<Menu icon="Cogs" label={t('HAVOK_UI_Options', title)} items={cog} />{/if}
  {#if search}
    <div class="search">
      <SearchField
        value={search.text}
        exact={search.exact}
        onfilter={(text, exact) => (search = { text, exact })}
        {onleave}
        {tip}
        label={t('HAVOK_UI_Search', title)}
      />
    </div>
  {/if}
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
    flex: 1 1 6rem;
    min-width: 0;
  }
</style>
