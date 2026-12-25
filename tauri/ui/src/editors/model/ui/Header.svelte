<!-- What is over the lists: options, a search and buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, tooltip, type MenuItem } from '$lib/kit'

  interface Props {
    title: string
    cog: () => MenuItem[]
    /** What can be searched for. */
    tip?: string
    onsearch: (text: string, exact: boolean) => void
    /** Enter in the search. */
    onleave: () => void
    children?: Snippet
  }
  let { title, cog, tip, onsearch, onleave, children }: Props = $props()
</script>

<div class="top">
  <Menu icon="Cogs" label={t('MODEL_List_Options', title)} items={cog} />
  <div class="search" {@attach tooltip(tip && { text: tip, wide: true })}>
    <SearchField value="" onfilter={onsearch} {onleave} label={t('MODEL_List_Search', title)} />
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
