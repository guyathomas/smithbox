<!-- The settings, by tab and section. What they are is in `definitions`. -->
<script lang="ts">
  import { callApp, resource, type Event } from '$lib/api'
  import { EmptyState, ErrorPanel, SearchField, Tabs, t } from '$lib/kit'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import Section from '../project_ui/Section.svelte'
  import { pages } from './definitions'
  import type { Change, Item, Page } from './definitions/define'
  import Setting from './Setting.svelte'
  import { isOfGame, isShown, matches } from './store.svelte'

  const outdated = (event: Event) => event.kind === 'settings-changed'
  const answer = resource(() => callApp('settings/get', {}) as Promise<Settings>, { outdated })
  const theme = resource(() => callApp('settings/theme'), { outdated })
  const error = $derived(answer.error ?? theme.error)

  /** What is changed counts at once: the next change may come before the program has answered, and builds on it. */
  let settings = $derived(answer.value)
  async function change(values: Change) {
    settings = { ...settings!, ...values }
    try {
      await callApp('settings/set', { values })
    } catch (error) {
      settings = answer.value
      throw error
    }
  }

  let search = $state('')
  let selected = $state('system')
  /** The sections that were closed, by tab and title. While something is searched, all are open. */
  let closed = $state<Record<string, boolean>>({})

  const shown = $derived(pages.filter(isShown))
  const tabs = $derived(shown.map(({ id, title }) => ({ id, label: t(title) })))

  const found = (page: Page | undefined) =>
    (page?.sections ?? [])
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
  {#if settings && theme.value}
    {const current = $derived(settings)}
    {const colors = $derived(theme.value)}
    <Tabs {tabs} bind:selected label={t('PREF_Window_Preferences')}>
      {#snippet children(id)}
        <div class="sections">
          {#each found(shown.find((page) => page.id === id)) as { title, items } (title)}
            {const key = $derived(`${id}/${title}`)}
            <Section
              title={t(title)}
              bind:open={() => !!search.trim() || !closed[key], (open) => (closed[key] = !open)}
            >
              {#each items as item, at (item)}
                {const above = $derived(heading(items, at))}
                {#if above}
                  <div>
                    <h4>{t(above)}</h4>
                    {#if t(`${above}_TT`)}<p>{t(`${above}_TT`)}</p>{/if}
                  </div>
                {/if}
                <Setting {item} settings={current} {change} theme={colors} />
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
    gap: 0.6rem;
    padding: 0.5rem 0.2rem;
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
