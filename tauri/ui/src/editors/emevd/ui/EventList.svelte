<!-- The events of the file that this view shows, by ID. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    EmptyState,
    ErrorPanel,
    IconButton,
    Progress,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, settingsOf } from '$lib/shell'
  import AliasField from './AliasField.svelte'
  import ChangeId from './ChangeId.svelte'
  import Header from './Header.svelte'
  import { aliasOf, eventItems, listCog, settingKeys, type EventActions } from './menus'
  import NewEvent from './NewEvent.svelte'
  import { listOutdated, run, useEmevd } from './shared.svelte'

  const emevd = useEmevd()
  const { api, view, answer } = emevd
  const panel = $derived(emevd.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof VirtualList>>()

  /** What a dialog is about, as it was when it opened. */
  let adding = $state.raw<{ file: number; name: string; after: number | null }>()
  let renumbering = $state.raw<{ file: number; name: string; event: number }>()

  /** With what the view shows once a click has arrived. */
  const onShown = (act: (event: number, file: { file: number; name: string }) => unknown) =>
    run(
      afterSelecting(async () => {
        const { event, file } = await api.call('emevd/view', { view: view.view })
        if (event !== null && file) await act(event, file)
      }),
    )
  const actions: EventActions = {
    create: () =>
      run(
        afterSelecting(async () => {
          const { event, file } = await api.call('emevd/view', { view: view.view })
          if (file?.read) adding = { file: file.file, name: file.name, after: event }
        }),
      ),
    duplicate: () => onShown((event) => api.call('emevd/event/duplicate', { view: view.view, event })),
    changeId: () => onShown((event, { file, name }) => (renumbering = { event, file, name })),
    remove: () => onShown((event) => api.call('emevd/event/delete', { view: view.view, event })),
  }
  const has = $derived({ file: !!panel?.file?.read, event: panel?.event != null })
  const jump = $derived.by(() => {
    const event = panel?.event
    return event == null ? undefined : () => run(list!.reveal(event))
  })
  defineMenus({ editor: 'emevd', edit: () => [{ label: t('EMEVD_Event_Menu'), items: eventItems(has, actions) }] })

  let named = $state.raw<ListRow>()
  const menu = (row: ListRow | undefined) => {
    named = row
    if (!row) return eventItems(has, actions)
    return [
      // The menu can open before the panel follows the click
      ...eventItems({ file: true, event: true }, actions),
      '-' as const,
      { label: t('EMEVD_Alias_Menu'), tip: t('EMEVD_Alias_Menu_Event_TT'), items: [{ fields: alias }] },
    ]
  }
</script>

{#snippet event(row: ListRow)}
  {const [id, name = '', count, comment] = $derived(row.cells)}
  <span class="id" {@attach tooltip(comment || undefined)}>
    <VanillaMark status={row.vanilla}>{id}</VanillaMark>
  </span>
  {#if settings.values.EmevdEditor_Event_List_Display_Aliases}
    <Alias text={name} mode={settings.values.EmevdEditor_Event_List_Truncate_Aliases ? 'cut' : 'full'} />
  {/if}
  {#if settings.values.EmevdEditor_Event_List_Display_Line_Count}<span class="count">{count}</span>{/if}
{/snippet}

{#snippet alias()}
  {#if named}
    {const [, name = '', , , , given = ''] = $derived(named.cells)}
    <!-- It begins with the game's name, to adjust that -->
    <AliasField {api} item={named.id} value={name} {given} />
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.file}
  <EmptyState title={t('EMEVD_EventList_No_File')} />
{:else if panel?.file && panel.file.problem !== null}
  <EmptyState title={t('EMEVD_EventList_Not_Loaded')} text={panel.file.problem} />
{:else if panel?.file && !panel.file.read}
  <Progress value={null} label={panel.file.name} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('EMEVD_EventList_Header')}
      cog={() => [...eventItems(has, actions), ...listCog('Event', settings, jump)]}
      search={panel.eventSearch}
      onsearch={(text, exact) => emevd.search('Events', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton icon="Plus" label={t('EMEVD_Event_New')} tip={t('EMEVD_Event_New_TT')} onclick={actions.create} />
      <IconButton
        icon="Clone"
        label={t('EMEVD_Event_Duplicate')}
        tip={t('EMEVD_Event_Duplicate_TT')}
        disabled={!has.event}
        onclick={actions.duplicate}
      />
      <IconButton icon="Crosshairs" label={t('EMEVD_EventList_Jump_TT')} disabled={!jump} onclick={jump} />
    </Header>
    <VirtualList
      bind:this={list}
      source="emevd/view-events"
      args={{ view: view.view }}
      label={t('EMEVD_EventList_Header')}
      row={event}
      multiple={false}
      active={panel.event ?? undefined}
      outdated={listOutdated(api.id, () => view.view)}
      {menu}
    >
      {#snippet empty()}
        <EmptyState title={t(panel.eventSearch.text ? 'EMEVD_List_No_Match' : 'EMEVD_EventList_Empty')} />
      {/snippet}
    </VirtualList>
  </div>
{/if}

{#if adding}<NewEvent {api} view={view.view} {...adding} onclose={() => (adding = undefined)} />{/if}
{#if renumbering}<ChangeId {api} view={view.view} {...renumbering} onclose={() => (renumbering = undefined)} />{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .id,
  .count {
    flex: none;
  }

  .count {
    color: var(--kit-muted);
  }
</style>
