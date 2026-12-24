<!-- What is over each list: its options, its search and its buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { IconButton, Menu, SearchField, t, type MenuItem } from '$lib/kit'
  import type { TextSearch } from '../../../bindings/ed-text/ui'
  import { isSearched, toggled } from './menus'

  interface Props {
    /** The name of the list. */
    title: string
    cog: () => MenuItem[]
    search: TextSearch
    onsearch: (text: string, exact: boolean) => unknown
    /** Enter in the search. */
    onleave: () => void
    /** Another text than the one about `+`, `|` and `!`. */
    tip?: string
    children?: Snippet
  }

  let { title, cog, search, onsearch, onleave, tip, children }: Props = $props()

  let field = $state<ReturnType<typeof SearchField>>()
  export function focus() {
    field?.focus()
  }
</script>

<div class="top">
  <Menu icon="Cogs" label={t('TEXT_CogMenu_TT')} items={cog} />
  <div class="search">
    <SearchField
      bind:this={field}
      value={search.text}
      exact={search.exact}
      onfilter={onsearch}
      {onleave}
      {tip}
      label={title}
    />
  </div>
  <IconButton
    icon="Filter"
    label={t('TEXT_CogMenu_Filter_Modified')}
    tip={t('TEXT_CogMenu_Filter_Modified_TT')}
    pressed={isSearched(search, 'modified')}
    onclick={() => onsearch(toggled(search, 'modified'), search.exact)}
  />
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
