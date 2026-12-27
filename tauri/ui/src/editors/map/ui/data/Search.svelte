<!-- The search over the table and the buttons beside it. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { SearchField } from '$lib/kit'

  interface Props {
    search: { text: string; exact: boolean }
    label: string
    onsearch: (text: string, exact: boolean) => void
    /** Enter in the search. */
    onleave: () => void
    children: Snippet
  }
  const { search, label, onsearch, onleave, children }: Props = $props()
</script>

<div class="top">
  <div class="search">
    <SearchField value={search.text} exact={search.exact} onfilter={onsearch} {onleave} {label} />
  </div>
  {@render children()}
</div>

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 6rem;
    min-width: 0;
  }
</style>
