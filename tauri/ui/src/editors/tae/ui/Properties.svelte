<!-- The time act, the animation and the events that the view has selected, to be edited (`TimeActPropertiesWindow.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { platform, resource, type PropertyRow } from '$lib/api'
  import { Checkbox, ErrorPanel, Menu, SearchField, t, Tabs, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate, settingsOf } from '$lib/shell'
  import type { NoLayout, TimeActProperties } from '../../../bindings/ed-tae/ui'
  import ForceLayout from './ForceLayout.svelte'
  import Links from './Links.svelte'
  import { propertiesCog, settingKeys } from './menus'
  import { panelOutdated, run, useTimeActs } from './shared.svelte'
  import { useTransport } from '../viewport/transport.svelte'

  const timeActs = useTimeActs()
  const { api, view } = timeActs
  const settings = settingsOf(settingKeys)
  const transport = useTransport()
  const outdated = panelOutdated(api.id, () => view.view)
  const answer = resource(() => api.call('tae/properties', { view: view.view }), {
    outdated: (event, value) => event.kind === 'settings-changed' || outdated(event, value),
  })
  const shown = $derived(answer.value)
  const hasLinks = $derived(settings.values.TimeActEditor_Display_Reverse_Links ?? true)
  let sameTimes = $state(false)

  // The page of what was selected last. A time act brings its first animation, so the outermost change is the one that was picked
  type Page = 'time-act' | 'animation' | 'event'
  let page = $state<Page>('time-act')
  let last: { timeAct: number | null; animation: number | null; event: number | null } | undefined
  function follow({ timeAct, animation, events }: TimeActProperties) {
    const event = events[0] ?? null
    if (!last) page = event !== null ? 'event' : animation !== null ? 'animation' : 'time-act'
    else if (timeAct !== null && timeAct !== last.timeAct) page = 'time-act'
    else if (animation !== null && animation !== last.animation) page = 'animation'
    else if (event !== null && event !== last.event) page = 'event'
    last = { timeAct, animation, event }
  }
  $effect(() => {
    if (shown) untrack(() => follow(shown))
  })

  const objects = $derived.by(() => {
    if (!shown) return []
    const { timeAct, animation, events } = shown
    if (page === 'event') return events
    const one = page === 'time-act' ? timeAct : animation
    return one === null ? [] : [one]
  })
  const target = $derived({ source: `tae/${page}`, objects, view: view.view })

  const tabs = [
    { id: 'time-act', label: t('TAE_PropertiesWindow_Tab_TimeAct') },
    { id: 'animation', label: t('TAE_PropertiesWindow_Tab_Animation') },
    { id: 'event', label: t('TAE_PropertiesWindow_Tab_Event') },
  ]

  /** Every row can copy the name of the file. This is the one that is shown. */
  const menu = ({ label, name }: PropertyRow): MenuItem[] =>
    label === name || !label
      ? []
      : [
          {
            label: t('TAE_PropertiesWindow_Field_Copy_Annotation_Name'),
            onselect: () => run(platform.writeClipboard(label)),
          },
        ]

  const forceLayout = (event: number | undefined) => {
    if (event !== undefined) run(api.call('tae/event/force-layout', { view: view.view, event }))
  }
</script>

{#snippet bytes({ eventType, reason, isEmpty, forced }: NoLayout, event: number | undefined)}
  {#if isEmpty}
    <p>{t('TAE_PropertiesWindow_Raw_Empty')}</p>
  {:else}
    <p>{t('TAE_PropertiesWindow_No_Template', eventType)}</p>
  {/if}
  {#if reason}<p class="reason">{reason}</p>{/if}
  {#if forced}<ForceLayout {forced} onapply={() => forceLayout(event)} />{/if}
{/snippet}

{#snippet content(shown: TimeActProperties)}
  {#if !objects.length}
    <p>
      {t(
        page === 'time-act'
          ? 'TAE_PropertiesWindow_No_TimeAct_Selected'
          : page === 'animation'
            ? 'TAE_PropertiesWindow_No_Animation_Selected'
            : 'TAE_PropertiesWindow_No_Event_Selected',
      )}
    </p>
  {:else}
    {#if page === 'time-act'}
      <h3>{t('TAE_PropertiesWindow_TimeAct_Header', shown.timeActName)}</h3>
    {:else if page === 'animation'}
      <h3>{t('TAE_PropertiesWindow_Animation_Header', shown.animationName)}</h3>
    {:else if shown.selected > 1}
      <p>
        {t(
          shown.sameType
            ? 'TAE_PropertiesWindow_Multiple_Events_Same_Type'
            : 'TAE_PropertiesWindow_Multiple_Events_Different_Type',
          shown.selected,
        )}
      </p>
    {/if}
    <div class="grid">
      <PropertyGrid
        {target}
        history={view.history}
        {menu}
        onnavigate={(command) => run(navigate(command, api.id))}
        onclose={answer.refresh}
        label={tabs.find(({ id }) => id === page)?.label}
      />
    </div>
    {#if page === 'event' && shown.events.length === 1}
      {const caption = $derived(transport.active?.picture?.captions.find((c) => c.id === shown.events[0]))}
      {#if caption?.text}<p class="resolution">{caption.text}</p>{/if}
    {/if}
    {#if (page === 'event' && shown.noLayout) || (page !== 'time-act' && hasLinks)}
      <div class="more">
        {#if page === 'event' && shown.noLayout}{@render bytes(shown.noLayout, shown.events[0])}{/if}
        {#if hasLinks && page === 'animation'}
          <Links
            {timeActs}
            docs={shown.docs}
            title={t('TAE_PropertiesWindow_Imported_By')}
            tip={t('TAE_PropertiesWindow_Imported_By_TT')}
            links={() => api.call('tae/properties/imported-by', { animation: objects[0]! })}
          />
        {:else if hasLinks && page === 'event'}
          <Links
            {timeActs}
            docs={shown.docs}
            title={t('TAE_PropertiesWindow_Identical_Events')}
            tip={t('TAE_PropertiesWindow_Identical_Events_TT')}
            links={() => api.call('tae/properties/identical-events', { event: objects[0]!, sameTimes })}
          >
            {#snippet options()}
              <Checkbox
                checked={sameTimes}
                onchange={(on) => void (sameTimes = on)}
                tip={t('TAE_PropertiesWindow_Identical_Events_Same_Times_TT')}
              >
                {t('TAE_PropertiesWindow_Identical_Events_Same_Times')}
              </Checkbox>
            {/snippet}
          </Links>
        {/if}
      </div>
    {/if}
  {/if}
{/snippet}

{#if answer.error && !shown}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if shown}
  <div class="panel">
    <div class="top">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={() => propertiesCog(settings)} />
      <div class="search">
        <SearchField
          value={shown.filter}
          exact={shown.exact}
          onfilter={(text, exact) => api.call('tae/properties/filter', { view: view.view, text, exact })}
          label={t('TAE_PropertiesWindow_List_Header')}
        />
      </div>
    </div>
    <Tabs {tabs} bind:selected={() => page, (id) => (page = id as Page)} label={t('TAE_PropertiesWindow_List_Header')}>
      {#snippet children()}<div class="page">{@render content(shown)}</div>{/snippet}
    </Tabs>
  </div>
{/if}

<style>
  .resolution {
    margin: 0.25rem 0;
    max-height: 6rem;
    overflow: auto;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
  .panel,
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1;
    min-width: 0;
  }

  .grid {
    flex: 1 1 60%;
    min-height: 6rem;
    overflow: auto;
  }

  .more {
    flex: 0 1 auto;
    min-height: 2rem;
    overflow: auto;
  }

  h3,
  p {
    margin: 0.3rem;
    font-size: inherit;
    overflow-wrap: anywhere;
  }

  .reason {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
