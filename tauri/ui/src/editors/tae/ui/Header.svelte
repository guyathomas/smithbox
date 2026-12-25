<!-- What is over each list: its options, its search and its buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Menu, SearchField, t, type MenuItem } from '$lib/kit'

  interface Props {
    /** The name of the list. */
    title: string
    cog: () => MenuItem[]
    filter: { text: string; exact: boolean }
    /** Enter in the search. */
    onleave: () => void
    children?: Snippet
  }

  let { title, cog, filter = $bindable(), onleave, children }: Props = $props()
</script>

<div class="top">
  <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={cog} />
  <div class="search">
    <SearchField
      value={filter.text}
      exact={filter.exact}
      onfilter={(text, exact) => void (filter = { text, exact })}
      {onleave}
      label={title}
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
