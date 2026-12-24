<!-- What is over each list: its options, its search and its buttons. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { IconButton, Menu, SearchField, t, type MenuItem } from '$lib/kit'
  import type { EmevdSearch } from '../../../bindings/ed-emevd/ui'

  interface Props {
    /** The name of the list. */
    title: string
    cog: () => MenuItem[]
    search: EmevdSearch
    onsearch: (text: string, exact: boolean) => unknown
    /** Enter in the search. */
    onleave: () => void
    children?: Snippet
  }

  let { title, cog, search, onsearch, onleave, children }: Props = $props()

  const isModified = $derived(search.text.trim().toLowerCase() === 'modified')
</script>

<div class="top">
  <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={cog} />
  <div class="search">
    <SearchField value={search.text} exact={search.exact} onfilter={onsearch} {onleave} label={title} />
  </div>
  <IconButton
    icon="Filter"
    label={t('EMEVD_Filter_Modified')}
    pressed={isModified}
    onclick={() => onsearch(isModified ? '' : 'modified', search.exact)}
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
