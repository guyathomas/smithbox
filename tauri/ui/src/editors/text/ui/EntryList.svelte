<!-- The entries of the file that this view shows, each with its ID and its text. -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import {
    Button,
    confirm,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, keyText, openTool } from '$lib/shell'
  import DuplicateDialog from './DuplicateDialog.svelte'
  import EditDialog from './EditDialog.svelte'
  import FindDialog from './FindDialog.svelte'
  import Header from './Header.svelte'
  import { transferMenu } from '../tools/menus'
  import { entryCog, entryMenu, entryMenubar, settingKeys, type CanDo, type EntryActions } from './menus'
  import { copyText, listOutdated, onSelected, run, settingsOf, useText } from './shared.svelte'

  const text = useText()
  const { api, view, answer } = text
  const panel = $derived(text.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof VirtualList>>()
  let header = $state<ReturnType<typeof Header>>()

  // Other views and projects copy too, and nothing says so
  let copied = $state(0)
  const countCopied = () => run(api.call('text/copied').then((count) => (copied = count)))
  $effect(() => {
    if (view.active) countCopied()
  })

  let duplicating = $state(false)
  let editing = $state(false)
  let finding = $state(false)
  const of = $derived({ view: view.view })

  async function remove() {
    const now = await api.call('text/view', of)
    if (!now.selected || now.deleted) return
    if (now.selected > 1) {
      const others = await api.call('text/selection/associated', of)
      const question = others
        ? t('TEXT_DeleteConfirm_Message_Associated', now.selected, others)
        : t('TEXT_DeleteConfirm_Message', now.selected)
      const yes = await confirm({
        title: t('TEXT_DeleteConfirm_Title'),
        text: `${question}\n\n${t('TEXT_DeleteConfirm_Undo_Hint', keyText('Undo') ?? '')}`,
        accept: t('TEXT_DeleteConfirm_Action_Delete'),
        cancel: t('TEXT_DeleteConfirm_Action_Cancel'),
        danger: true,
      })
      if (!yes) return
    }
    await api.call('text/selection/delete', of)
  }

  const actions: EntryActions = {
    create: () => void openTool('text/creator'),
    duplicate: () => onSelected(() => api.call('text/selection/duplicate', of)),
    duplicateBy: () => onSelected(async () => (duplicating = true)),
    remove: () => onSelected(remove),
    copyText: () => onSelected(async () => copyText(await api.call('text/selection/text', of))),
    copy: () =>
      onSelected(async () => {
        const { count, text } = await api.call('text/selection/copy', of)
        if (!count) return
        copied = count
        copyText(text)
      }),
    paste: () => run(api.call('text/paste', { ...of, as_new: false })),
    pasteAsNew: () => run(api.call('text/paste', { ...of, as_new: true })),
    edit: () => onSelected(async () => (editing = true)),
    revert: () => onSelected(() => api.call('text/selection/revert', of)),
    restore: (all) => onSelected(() => api.call('text/deleted/restore', { ...of, all })),
    showSelection: () =>
      onSelected(async () => {
        const row = panel?.active
        if (row != null) await list?.reveal(row)
      }),
    selectAll: () => {
      list?.focus()
      list?.pressKey('a', true)
    },
  }
  const can = $derived<CanDo>({
    selected: !!panel?.selected && !panel.deleted,
    file: !!panel?.file,
    paste: copied > 0,
    compare: panel?.isCompared ?? false,
  })

  const context = 'text/entries'
  const withFile = (act: () => void) => () => (panel?.file && !isDialogOpen() ? act() : false)
  const withEntries = (act: () => void) => () => (panel?.deleted ? false : withFile(act)())
  defineShortcuts([
    { id: 'TextEditor_Focus_Searchbar', context: 'text', run: () => (header ? header.focus() : false) },
    { id: 'Find', context: 'text', run: withFile(() => (finding = true)) },
    { id: 'TextEditor_Create_New_Entry', context, run: withEntries(actions.create) },
    { id: 'TextEditor_Configurable_Duplicate', context, run: withEntries(actions.duplicateBy) },
    { id: 'Duplicate', context, run: withEntries(actions.duplicate) },
    { id: 'Delete', context, run: withEntries(actions.remove) },
    { id: 'Copy', context, run: withEntries(actions.copy) },
    { id: 'TextEditor_Paste_As_New_Entries', context, run: withFile(actions.pasteAsNew) },
    { id: 'Paste', context, run: withFile(actions.paste) },
    { id: 'Jump', context, run: withFile(actions.showSelection) },
  ])
  defineMenus({ editor: 'text', edit: () => entryMenubar(can, actions) })

  const onsearch = (search: string, exact: boolean) => text.search('Entries', search, exact)
</script>

{#snippet entry(row: ListRow)}
  <span class="id">{row.cells[0]}</span>
  <span class={['kit-cut', panel?.deleted && 'gone']} dir="auto">
    {#if row.cells[2] !== undefined}
      <VanillaMark status={row.vanilla}>
        <span {@attach tooltip({ text: t('TEXT_Vanilla_Tooltip', row.cells[2]), wide: true })}>{row.cells[1]}</span>
      </VanillaMark>
    {:else}
      <VanillaMark status={row.vanilla}>{row.cells[1]}</VanillaMark>
    {/if}
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.file}
  <EmptyState title={t('TEXT_EntryList_Select_FMG_First')} />
{:else if panel}
  <div class="panel">
    <Header
      bind:this={header}
      title={t('TEXT_Window_Text_Entries')}
      cog={() => entryCog(settings.values, settings.set, panel.searches.entries, onsearch, actions)}
      search={panel.searches.entries}
      {onsearch}
      tip={t('TEXT_EntryList_Filter_Commands_TT')}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="LocationArrow"
        label={t('TEXT_CogMenu_Focus_Selection')}
        shortcut={keyText('Jump')}
        disabled={panel.active === null}
        onclick={actions.showSelection}
      />
      <IconButton
        icon="Search"
        label={t('TEXT_Find_Title')}
        shortcut={keyText('Find')}
        onclick={() => (finding = true)}
      />
    </Header>
    {#if panel.deleted?.count}
      <div class="deleted">
        <span>{t('TEXT_Vanilla_Deleted_Row_TT')}</span>
        <Button onclick={() => actions.restore(true)}>{t('TEXT_Vanilla_Restore_All', panel.deleted.count)}</Button>
      </div>
    {/if}
    <div class="header">
      <span class="id">{t('TEXT_EntryList_Column_Header_ID')}</span>
      <span>{t('TEXT_EntryList_Column_Header_Name')}</span>
    </div>
    <div class="list">
      <VirtualList
        bind:this={list}
        source="text/view-entries"
        args={of}
        label={t('TEXT_Window_Text_Entries')}
        row={entry}
        active={panel.active ?? undefined}
        outdated={listOutdated(api.id, () => view.view)}
        menu={(row) => {
          countCopied()
          const items = entryMenu(row, panel.deleted, can, actions)
          return row && !panel.deleted ? [...items, ...transferMenu(api, view.view, 'Entries')] : items
        }}
      >
        {#snippet empty()}
          {#if panel.deleted}
            <EmptyState
              title={t(panel.isCompared ? 'TEXT_Vanilla_No_Deleted_Entries' : 'TEXT_Vanilla_Cache_Disabled')}
            />
          {:else}
            <EmptyState title={t(panel.file?.entryCount ? 'TEXT_List_No_Match' : 'TEXT_Entries_None')} />
          {/if}
        {/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<DuplicateDialog bind:open={duplicating} {api} view={view.view} />
<EditDialog bind:open={editing} {api} view={view.view} selected={panel?.selected ?? 0} />
<FindDialog bind:open={finding} {api} view={view.view} />

<style>
  .panel,
  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .panel {
    height: 100%;
  }

  .list {
    flex: 1;
  }

  .id {
    flex: 0 0 6rem;
  }

  .header {
    display: flex;
    padding: 0.2rem 0.6rem;
    border-bottom: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }

  .gone {
    color: var(--kit-muted);
  }

  .deleted {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    padding: 0 0.6rem 0.3rem;
    color: var(--kit-muted);
  }
</style>
