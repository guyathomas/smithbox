<!-- The settings, by tab and section. What they are is in `definitions`. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { EmptyState, ErrorPanel, SearchField, Tabs, t } from '$lib/kit'
  import { changesSettings, liveSettings } from '$lib/settings'
  import Section from '../project_ui/Section.svelte'
  import { pages } from './definitions'
  import { own, type Item, type Page, type Section as PreferenceSection } from './definitions/define'
  import SoapstoneStatus from './SoapstoneStatus.svelte'
  import { keepScroll, type Places } from './scroll'
  import Setting from './Setting.svelte'
  import { isOfGame, isShown, matches } from './store.svelte'

  const store = liveSettings()
  const theme = resource(() => callApp('settings/theme'), { outdated: changesSettings })
  const error = $derived(store.error ?? theme.error)

  let search = $state('')
  let selected = $state('system')
  /** The sections that were closed, by tab, title and search. So each search begins with all of them open. */
  let closed = $state<Record<string, boolean>>({})

  const places: Places = {}

  const shown = $derived(pages.filter(isShown))
  const tabs = $derived(shown.map(({ id, title }) => ({ id, label: t(title) })))

  // Local service consent lives in Startup.json, outside the imported
  // preference definitions. It participates in the same section search.
  const local: PreferenceSection = {
    title: 'PREF_Category_Soapstone',
    items: [own('PREF_Soapstone_Access', SoapstoneStatus)],
  }
  const found = (page: Page | undefined) =>
    (page?.id === 'system' ? [...page.sections, local] : (page?.sections ?? []))
      .map(({ title, items }) => ({ title, items: items.filter((item) => isOfGame(item) && matches(item, search)) }))
      .filter(({ items }) => items.length > 0)

  /** The heading that begins with this setting. */
  const heading = (items: Item[], at: number) =>
    items[at]!.under !== items[at - 1]?.under ? items[at]!.under : undefined
</script>

<div class="page">
  <div class="search">
    <SearchField
      value={search}
      placeholder={t('PREF_Search_Filter_Hint')}
      label={t('PREF_Search_Filter_Hint')}
      tip=""
      onfilter={(text) => (search = text)}
    />
  </div>
  {#if store.value && theme.value}
    {const current = $derived(store.value)}
    {const colors = $derived(theme.value)}
    <Tabs {tabs} bind:selected label={t('PREF_Window_Preferences')}>
      {#snippet children(id)}
        <div class="sections" {@attach keepScroll(places, id)}>
          {#each found(shown.find((page) => page.id === id)) as { title, items } (title)}
            {const key = $derived(`${id}/${title}/${search.trim()}`)}
            <Section title={t(title)} bind:open={() => !closed[key], (open) => (closed[key] = !open)}>
              {#each items as item, at (item)}
                {const above = $derived(heading(items, at))}
                {#if above}
                  <div>
                    <h4>{t(above)}</h4>
                    {#if t(`${above}_TT`)}<p>{t(`${above}_TT`)}</p>{/if}
                  </div>
                {/if}
                <Setting {item} settings={current} change={store.change} theme={colors} />
              {/each}
            </Section>
          {:else}
            <EmptyState title={t('KIT_No_Matches')} />
          {/each}
        </div>
      {/snippet}
    </Tabs>
  {:else if error}
    <ErrorPanel {error} />
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 100%;
    padding: 0.4rem;
  }

  .search {
    display: flex;
  }

  .sections {
    display: flex;
    flex-direction: column;
    flex: 1;
    gap: 0.6rem;
    min-height: 0;
    padding: 0.5rem 0.2rem;
    overflow: auto;
  }

  h4 {
    margin: 0.5rem 0 0;
    font: inherit;
    font-weight: 600;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
