<!-- The entries of the map that the view shows as a table, by category and type (`MapDataView.cs`, `MsbCategoryView.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, SearchField, t } from '$lib/kit'
  import type { MapDataCategory, MapDataChoice } from '../../../../bindings/ed-map/page'
  import { isOf, useMaps, useSettings } from '../shared.svelte'
  import Entries from './Entries.svelte'
  import Overview from './Overview.svelte'

  const { api, view } = useMaps()
  const settings = useSettings()

  /** What the user chose, which is only for that map. */
  let chosen = $state.raw<{ map: number; choice: MapDataChoice }>()
  let search = $state.raw({ text: '', exact: false })
  let typeSearch = $state.raw({ text: '', exact: false })

  const args = $derived({
    view: view.view,
    category: chosen?.choice.category ?? null,
    ...search,
    typeText: typeSearch.text,
    typeExact: typeSearch.exact,
  })
  const answer = resource(() => api.call('map/data/categories', args), {
    outdated: (event, value) =>
      (isOf(event, api.id, view.view) && event.kind === 'view-changed' && event.change !== 'Selection') ||
      event.kind === 'settings-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.map)),
  })
  const info = $derived(answer.value ?? undefined)
  const choice = $derived(chosen && chosen.map === info?.map ? chosen.choice : undefined)

  function choose(category: string, name: string | null = null) {
    if (!info) return
    if (category !== choice?.category) typeSearch = { text: '', exact: false }
    chosen = { map: info.map, choice: { category, name } }
  }

  // An object that is selected elsewhere is shown here, once
  const place = resource(() => api.call('map/data/place', view.view), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  let followed: number | undefined
  let wanted = $state<number>()
  $effect(() => {
    const now = place.value
    if (!settings.values.MapDataEditor_EntryView_Follow_Selection || !now || now.object === followed) return
    followed = now.object
    chosen = { map: now.map, choice: now.choice }
    // They could hide the category
    search = { text: '', exact: false }
    typeSearch = { text: '', exact: false }
    wanted = now.object
  })

  /** Whether a type is chosen: a category with only one has no list. */
  const isTable = $derived(!!choice && (choice.name !== null || info?.types === null))

  type Key =
    | 'MapDataEditor_CategoryView_Display_Empty_Base_Categories'
    | 'MapDataEditor_CategoryView_Display_Empty_Sub_Categories'
  function empty(key: Key, text: string) {
    const isShown = settings.values[key] ?? true
    return {
      icon: 'Book' as const,
      label: t(isShown ? `${text}_Show` : `${text}_Hide`),
      tip: t(`${text}_TT`, t(isShown ? `${text}_Show` : `${text}_Hide`)),
      pressed: isShown,
      onclick: () => settings.set({ [key]: !isShown }),
    }
  }

  /** Up and down go through the list, as in the others. */
  function keys(event: KeyboardEvent) {
    const by = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (!by) return
    event.preventDefault()
    const buttons = [...(event.currentTarget as HTMLElement).querySelectorAll('button')]
    const next = buttons[buttons.indexOf(document.activeElement as HTMLButtonElement) + by]
    next?.focus()
    next?.click()
  }
</script>

{#snippet list(
  label: string,
  all: MapDataCategory[],
  selected: string | null | undefined,
  onselect: (name: string) => void,
)}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul aria-label={label} onkeydown={keys}>
    {#each all as { name, count } (name)}
      <li>
        <button
          type="button"
          class={{ selected: selected === name }}
          aria-pressed={selected === name}
          onclick={() => onselect(name)}
        >
          <span class="kit-cut">{name}</span>
          <span class="count">{count.toLocaleString('en-US')}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value === null}
  <EmptyState title={t('MAPDAT_No_Map')} />
{:else if info}
  <div class="panel">
    <div class="page">
      <div class="lists">
        <p class="map kit-cut">{t('MAPDAT_Current_Map', info.name)}</p>
        <div class="top">
          <div class="search">
            <SearchField
              value={search.text}
              exact={search.exact}
              onfilter={(text, exact) => (search = { text, exact })}
              label={t('MAPDAT_Search_Categories')}
              placeholder={t('MAPDAT_Categories')}
            />
          </div>
          <IconButton
            {...empty('MapDataEditor_CategoryView_Display_Empty_Base_Categories', 'MAPDAT_CategoryView_Toggle_Empty')}
          />
        </div>
        {@render list(t('MAPDAT_Categories'), info.categories, choice?.category, choose)}
        <div class="top">
          <div class="search">
            <SearchField
              value={typeSearch.text}
              exact={typeSearch.exact}
              onfilter={(text, exact) => (typeSearch = { text, exact })}
              label={t('MAPDAT_Search_Types')}
              placeholder={t('MAPDAT_Types')}
            />
          </div>
          <IconButton
            {...empty(
              'MapDataEditor_CategoryView_Display_Empty_Sub_Categories',
              'MAPDAT_CategoryView_Toggle_Empty_Sub',
            )}
          />
        </div>
        {#if choice && info.types}
          {@render list(t('MAPDAT_Types'), info.types, choice.name, (name) => choose(choice.category, name))}
        {:else}
          <p class="muted">{t(choice ? 'MAPDAT_One_Type' : 'MAPDAT_No_Category')}</p>
        {/if}
      </div>
      <div class="entries">
        {#if choice && isTable}
          <Entries {choice} {wanted} />
        {:else}
          <Overview />
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .panel {
    height: 100%;
    min-height: 0;
    container-type: inline-size;
  }

  .page {
    display: grid;
    grid-template-columns: minmax(10rem, 3fr) minmax(0, 7fr);
    height: 100%;
    min-height: 0;
  }

  /* One below the other in a narrow panel */
  @container (width < 34rem) {
    .page {
      grid-template-rows: minmax(0, 2fr) minmax(0, 3fr);
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .lists,
  .entries {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .lists {
    border-right: 1px solid var(--kit-line);
  }

  .top {
    display: flex;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1;
    min-width: 0;
  }

  .map,
  .muted {
    margin: 0;
    padding: 0.3rem 0.4rem 0;
  }

  .muted {
    flex: 1;
    color: var(--kit-muted);
  }

  ul {
    flex: 1;
    min-height: 3rem;
    margin: 0;
    padding: 0;
    border-block: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
    overflow: auto;
    list-style: none;
  }

  li button {
    display: flex;
    justify-content: space-between;
    gap: 0.4rem;
    width: 100%;
    padding: 0.1rem 0.4rem;
    border: 0;
    background: none;
    color: var(--kit-text);
    font: inherit;
    text-align: left;
  }

  li button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  li button.selected {
    background: var(--ImGui_Selection);
  }

  .count {
    color: var(--kit-muted);
  }
</style>
