<!-- The settings, by tab and section. What they are is in `definitions`. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { callApp, resource, type Event } from '$lib/api'
  import { EmptyState, ErrorPanel, SearchField, Tabs, t } from '$lib/kit'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import Section from '../project_ui/Section.svelte'
  import { pages } from './definitions'
  import type { Change, Item, Page } from './definitions/define'
  import { keepScroll, type Places } from './scroll'
  import Setting from './Setting.svelte'
  import { isOfGame, isShown, matches } from './store.svelte'

  const outdated = (event: Event) => event.kind === 'settings-changed'
  /** What was changed here counts at once: the next change may come before the program has answered, and builds on it. */
  let made = $state.raw<Change[]>([])
  const answer = resource(
    async () => {
      // A question waits for the changes before it, so its answer holds them
      const held = untrack(() => made)
      return { settings: (await callApp('settings/get', {})) as Settings, held }
    },
    { outdated },
  )
  const theme = resource(() => callApp('settings/theme'), { outdated })
  const error = $derived(answer.error ?? theme.error)

  const isNew = (values: Change) => !answer.value?.held.includes(values)
  const settings = $derived(
    answer.value && (Object.assign({}, answer.value.settings, ...made.filter(isNew)) as Settings),
  )
  async function change(values: Change) {
    made = [...made.filter(isNew), values]
    try {
      await callApp('settings/set', { values })
    } catch (error) {
      made = made.filter((other) => other !== values)
      throw error
    }
  }

  let search = $state('')
  let selected = $state('system')
  /** The sections that were closed, by tab, title and search. So each search begins with all of them open. */
  let closed = $state<Record<string, boolean>>({})

  const places: Places = {}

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
