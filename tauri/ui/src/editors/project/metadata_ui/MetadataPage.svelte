<!-- Both pages: the lists on the left, the entries of the shown one on the right, and the menus above. -->
<script lang="ts" module>
  /** The source of Smithbox that a developer has chosen. As in the C# program it's asked for once in a session. */
  let repo: string | undefined

  const settingKeys = [
    'Developer_Enable_Tools',
    'Project_Alias_Editor_Use_Base_Source',
    'Project_Alias_Editor_Use_Project_Source',
    'Project_Alias_Editor_Save_Applies_To_Base',
    'Project_Alias_Editor_Add_Insert_At_Top',
    'Project_Alias_Editor_Export_Ignore_Empty',
    'Project_Alias_Export_Delimiter',
    'Project_Enum_Editor_Save_Applies_To_Base',
    'Project_Enum_Editor_Add_Insert_At_Top',
  ] as const
  type Setting = (typeof settingKeys)[number]
</script>

<script lang="ts">
  import { untrack } from 'svelte'
  import { ApiError, callApp, platform, resource, useProject, type Event, type SaveReport } from '$lib/api'
  import {
    afterSelecting,
    confirm,
    EmptyState,
    ErrorPanel,
    finishEdits,
    MenuBar,
    SearchField,
    Splitter,
    t,
    Toolbar,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { defineShortcuts, keyText, report } from '$lib/shell'
  import type { Page } from '../../../bindings/ed-project/metadata_ui'
  import Delimiter from './Delimiter.svelte'
  import Entries from './Entries.svelte'
  import { kept } from './kept.svelte'
  import { keys } from './texts'

  let { page }: { page: Page } = $props()

  const api = useProject()
  const words = $derived(keys[page])
  const isAliases = $derived(page === 'Aliases')
  const history = untrack(() => ({ editor: 'project', view: page === 'Aliases' ? 1 : 2 }))

  const isMine = (event: Event) => 'project' in event && event.project === api.id
  const ofPage = (event: Event) =>
    event.kind === 'view-changed' && isMine(event) && event.view === history.view && event.editor === history.editor

  const info = resource(() => api.call('project/metadata', page), {
    outdated: (event, value) =>
      event.kind === 'doc-changed'
        ? isMine(event) && !!value && event.docs.some((doc) => value.docs.includes(doc))
        : ['settings-changed', 'locale-changed'].includes(event.kind) ||
          (event.kind === 'files-changed' && isMine(event)) ||
          ofPage(event),
  })
  const settings = resource(() => callApp('settings/get', { keys: [...settingKeys] }), {
    outdated: (event) => event.kind === 'settings-changed',
  })
  const steps = resource(() => api.call('edit/steps', history), {
    outdated: (event) =>
      event.kind === 'doc-changed'
        ? isMine(event) && (event.cause.kind === 'Replace' || event.cause.history.view === history.view)
        : ofPage(event) && 'change' in event && event.change === 'History',
  })

  const mine = $derived(kept[page])
  /** Of the last save. */
  let failed = $state.raw<SaveReport['failed']>([])
  let failedInBase = $state(false)
  let askDelimiter = $state(false)
  let lists = $state<ReturnType<typeof VirtualList>>()

  const shown = $derived(info.value?.shown ?? undefined)
  const canEdit = $derived(!mine.readOnly && !!shown && shown.protected === null)
  const isDeveloper = $derived(!!settings.value?.Developer_Enable_Tools)
  const toBase = $derived(
    isAliases ? 'Project_Alias_Editor_Save_Applies_To_Base' : 'Project_Enum_Editor_Save_Applies_To_Base',
  )
  const atTop = $derived(isAliases ? 'Project_Alias_Editor_Add_Insert_At_Top' : 'Project_Enum_Editor_Add_Insert_At_Top')

  // What failed may have been saved another way since. It may also fail with nothing unsaved: C# always writes the shown type
  let wasUnsaved = false
  $effect(() => {
    if (!info.value) return
    if (wasUnsaved && !info.value.isUnsaved && !untrack(() => failedInBase)) failed = []
    wasUnsaved = info.value.isUnsaved
  })

  const run = (work: Promise<unknown>) => void work.catch(report)
  const set = (key: Setting, value: boolean | string) => callApp('settings/set', { values: { [key]: value } })

  async function save(base: boolean) {
    // What is being typed belongs to the file
    finishEdits()
    failed = []
    const done = await (base
      ? saveBase()
      : api.startTask('files/save', { editor: 'project', scope: { kind: 'Current', view: history.view } }).done)
    failed = done?.failed ?? []
    failedInBase = base
  }

  async function saveBase() {
    const title = t('DEV_Folder_Pick_Log', t('DEV_Folder_Smithbox_Repo'))
    const folder = repo ?? (await platform.pickFolder({ title, place: 'smithbox-source' }))
    if (!folder) return undefined
    try {
      const done = await api.startTask('project/save-base', { page, folder }).done
      repo = folder
      return done
    } catch (error) {
      // It isn't the source, so ask again the next time
      if (ApiError.from(error).code === 'Invalid') repo = undefined
      throw error
    }
  }
  const saveByKey = () => save(isDeveloper && !!settings.value?.[toBase])

  /** Turns a source of the aliases on or off, and reads them again. */
  async function setSource(key: Setting, on: boolean) {
    finishEdits()
    const discard = !!info.value?.isUnsaved
    if (discard) {
      const text = `${t('META_Unsaved_Aliases')}\n\n${t('META_Reload_Anyway')}`
      if (!(await confirm({ title: t('META_AliasMenu_Menu_Data_Source'), text, danger: true }))) return
    }
    await set(key, on)
    await api.startTask('project/reload-aliases', { discard }).done
  }

  async function regenerate() {
    finishEdits()
    const text = `${t('META_AliasMenu_Dialog_Delete_Current_Alias')}\n\n${t('META_AliasMenu_Menu_Regenerate_Project_Source_TT')}`
    const title = t('META_AliasMenu_Menu_Regenerate_Project_Source')
    if (!(await confirm({ title, text, accept: title, danger: true }))) return
    await api.startTask('project/regenerate-aliases', { discard: true }).done
  }

  async function copy(list: number, table: boolean) {
    await platform.writeClipboard(await api.call('project/entries-text', { list, table }))
  }

  const undo = () => api.call('edit/undo', history)
  const redo = () => api.call('edit/redo', history)
  async function undoAll() {
    const first = steps.value?.undo.at(-1)
    if (first) await api.call('edit/undo-to', { ...history, step: first.id })
  }

  const ofShown = () => (canEdit && shown ? { list: shown.list, filter: mine.filter } : undefined)
  const duplicate = () => {
    const args = ofShown()
    return args ? afterSelecting(() => api.call('project/duplicate-entries', args)) : false
  }
  const remove = () => {
    const args = ofShown()
    return args ? afterSelecting(() => api.call('project/delete-entries', args)) : false
  }

  const context = untrack(() => `project/${page.toLowerCase()}`)
  defineShortcuts([
    { id: 'Save', context, whileTyping: true, run: saveByKey },
    { id: 'Undo', context, run: undo },
    { id: 'Redo', context, run: redo },
    { id: 'Undo_Repeat', context, repeat: true, run: undo },
    { id: 'Redo_Repeat', context, repeat: true, run: redo },
    { id: 'Duplicate', context, run: duplicate },
    { id: 'Delete', context, run: remove },
  ])

  const toggle = (label: string, tip: string, key: Setting): MenuItem => ({
    label: t(label),
    tip: t(tip),
    checked: !!settings.value?.[key],
    onselect: () => run(set(key, !settings.value?.[key])),
  })

  const file = (): MenuItem[] => {
    const byKey = isDeveloper && !!settings.value?.[toBase]
    const local = {
      label: t(words.saveLocal),
      tip: t(words.saveLocalTip, info.value?.folder ?? ''),
      icon: 'FloppyO' as const,
      ...(byKey ? {} : { shortcut: keyText('Save') }),
      disabled: isAliases && !shown ? t(words.choose) : false,
      onselect: () => run(save(false)),
    }
    if (!isDeveloper) return [local]
    const base = { ...local, label: t(words.saveBase), tip: undefined, shortcut: byKey ? keyText('Save') : undefined }
    return [local, { ...base, onselect: () => run(save(true)) }]
  }

  const edit = (): MenuItem[] => {
    const [back, forth, refused] = [steps.value?.undo[0], steps.value?.redo[0], steps.value?.refused]
    const label = (key: string, name: string | undefined) => (name ? `${t(key)}: ${name}` : t(key))
    return [
      {
        label: label('META_AliasMenu_Menu_Undo', back?.name),
        icon: 'Undo',
        shortcut: keyText('Undo'),
        disabled: refused ?? !back,
        onselect: () => run(undo()),
      },
      { label: t('META_AliasMenu_Menu_Undo_All'), disabled: refused ?? !back, onselect: () => run(undoAll()) },
      {
        label: label('META_AliasMenu_Menu_Redo', forth?.name),
        icon: 'Repeat',
        shortcut: keyText('Redo'),
        disabled: refused ?? !forth,
        onselect: () => run(redo()),
      },
    ]
  }

  const source = (): MenuItem[] =>
    (['Base', 'Project'] as const).map((of) => {
      const key = `Project_Alias_Editor_Use_${of}_Source` as const
      return {
        label: t(`META_AliasMenu_Menu_${of}_Source`),
        tip: t(`META_AliasMenu_Menu_${of}_Source_TT`),
        checked: !!settings.value?.[key],
        onselect: () => run(setSource(key, !settings.value?.[key])),
      }
    })

  const options = (): MenuItem[] => [
    ...(isDeveloper ? [{ heading: t('META_AliasMenu_Menu_Save') }, toggle(words.toBase, words.toBaseTip, toBase)] : []),
    { heading: t('META_AliasMenu_Menu_Add') },
    toggle(words.atTop, words.atTopTip, atTop),
    ...(isAliases
      ? [
          { heading: t('META_AliasMenu_Menu_List_Copy') },
          {
            label: `${t('META_AliasMenu_Header_Export_Delimiter')}...`,
            tip: t('META_AliasMenu_Header_Export_Delimiter_TT'),
            onselect: () => (askDelimiter = true),
          },
          toggle(
            'META_AliasMenu_Checkbox_Ignore_Empty_On_Export',
            'META_AliasMenu_Checkbox_Ignore_Empty_On_Export_TT',
            'Project_Alias_Editor_Export_Ignore_Empty',
          ),
          '-' as const,
          {
            label: `${t('META_AliasMenu_Menu_Regenerate_Project_Source')}...`,
            tip: t('META_AliasMenu_Menu_Regenerate_Project_Source_TT'),
            danger: true,
            onselect: () => run(regenerate()),
          },
        ]
      : []),
  ]

  const menus = $derived([
    { label: t('META_AliasMenu_Menu_File'), items: file },
    { label: t('META_AliasMenu_Menu_Edit'), items: edit },
    ...(isAliases ? [{ label: t('META_AliasMenu_Menu_Data_Source'), items: source }] : []),
    { label: t('META_AliasMenu_Menu_Options'), items: options },
  ])

  const listMenu = (list: number): MenuItem[] => [
    { label: t('META_AliasMenu_Action_Copy_Entries_As_Text'), icon: 'FilesO', onselect: () => run(copy(list, false)) },
    ...(isDeveloper
      ? [{ label: t('META_AliasMenu_Action_Copy_Entries_As_Table'), onselect: () => run(copy(list, true)) }]
      : []),
  ]

  const sources = $derived.by(() => {
    if (!isAliases || !settings.value) return undefined
    const { Project_Alias_Editor_Use_Base_Source: base, Project_Alias_Editor_Use_Project_Source: own } = settings.value
    const names = [base && t('META_AliasMenu_Source_Base'), own && t('META_AliasMenu_Source_Project')].filter(Boolean)
    return t('META_AliasMenu_Sources', names.join(', ') || t('META_AliasMenu_Source_None'))
  })
</script>

<div class="page">
  <MenuBar {menus} label={t(words.lists)} />
  {#each failed as { name, error }, at (at)}<ErrorPanel error={ApiError.from(error)} title={name} />{/each}
  {#if info.error && !info.value}
    <ErrorPanel error={info.error} onretry={info.refresh} />
  {:else if info.value?.isLoaded}
    <Splitter size={0.22} min={10} label={t('META_List_Width')}>
      {#snippet first()}
        <Toolbar label={t(words.lists)}>
          <SearchField
            value={mine.listFilter}
            label={t(words.listFilter)}
            placeholder={t(words.listFilter)}
            onfilter={(text) => void (mine.listFilter = text)}
            onleave={() => lists?.focus()}
          />
        </Toolbar>
        <!-- The params were loaded again, with other enums -->
        {#key info.value?.docs.join()}
          <VirtualList
            bind:this={lists}
            source="project/entry-lists"
            args={{ page, filter: mine.listFilter }}
            label={t(words.lists)}
            multiple={false}
            active={shown?.list}
            menu={isAliases ? (row) => (row ? listMenu(row.id) : []) : undefined}
            outdated={(event, docs) => {
              if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
              if (event.kind === 'doc-changed')
                return isMine(event) && event.docs.some((doc) => docs.includes(doc)) ? 'rows' : undefined
              return ofPage(event) || (event.kind === 'files-changed' && isMine(event)) ? 'rows' : undefined
            }}
          >
            {#snippet row(row)}
              <span class="kit-cut">{row.cells[0]}</span>
              <span class="count">({row.cells[1]})</span>
              {#if row.cells[2]}<span role="img" aria-label={row.cells[2]}>*</span>{/if}
            {/snippet}
            {#snippet empty()}<EmptyState title={t('KIT_No_Matches')} />{/snippet}
          </VirtualList>
        {/key}
      {/snippet}
      {#snippet second()}
        {#if shown}
          {#key shown.list}
            <Entries
              {page}
              list={shown}
              {canEdit}
              {sources}
              {duplicate}
              {remove}
              bind:filter={mine.filter}
              bind:readOnly={mine.readOnly}
            />
          {/key}
        {:else}
          <EmptyState title={t(words.choose)} text={words.chooseBody && t(words.chooseBody)} />
        {/if}
      {/snippet}
    </Splitter>
  {:else if info.value}
    <EmptyState title={t('PROJECT_Tab_No_Data_Title')} text={t('PROJECT_Tab_No_Data_Body')} />
  {/if}
</div>
{#if askDelimiter}
  <Delimiter
    bind:open={askDelimiter}
    value={settings.value?.Project_Alias_Export_Delimiter ?? ''}
    onapply={(text) => set('Project_Alias_Export_Delimiter', text)}
  />
{/if}

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .count {
    color: var(--kit-muted);
  }
</style>
