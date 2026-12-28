<!-- The binders and loose files with ESDs, by what they script. The view reads one when it is selected for the first time. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    t,
    tooltip,
    Tree,
    VanillaMark,
    type MenuItem,
  } from '$lib/kit'
  import { mergeFromFile } from '$lib/merge/from-file'
  import { defineMenus, settingsOf } from '$lib/shell'
  import type { Named } from '../../../bindings/ed-esd/esd_core'
  import type { EsdNameFor, EsdViewPanel } from '../../../bindings/ed-esd/ui'
  import AliasField from './AliasField.svelte'
  import Header from './Header.svelte'
  import { fileCog, item, settingKeys } from './menus'
  import NameFile from './NameFile.svelte'
  import { listOutdated, openContainer, run, useEsd } from './shared.svelte'

  const esd = useEsd()
  const { api, view, answer } = esd
  defineMenus({
    editor: 'esd',
    file: () => [
      mergeFromFile(api, view, 'esd', 'EsdEditor', 'ESD_Merge_From_File_Action', [
        'esd',
        'talkesdbnd',
        'chresdbnd',
        'menuesdbnd',
        'dcx',
      ]),
    ],
  })
  const panel = $derived(esd.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof Tree>>()

  $effect(() => view.describe(panel?.file?.name ?? panel?.container?.name ?? ''))
  /** The row of what is shown: that of an ESD only when it is in a binder. */
  const active = $derived(panel?.container?.isBinder && panel.file ? panel.file.file : panel?.container?.container)
  const jump = $derived(active === undefined ? undefined : () => run(list!.reveal(active)))

  let naming = $state.raw<EsdNameFor>()

  type About = Required<Pick<EsdViewPanel, 'container' | 'file'>>
  /** With what the view shows once a click has arrived. */
  const onShown = (act: (about: About) => unknown) =>
    run(afterSelecting(async () => act(await api.call('esd/view', { view: view.view }))))
  const askName = (of: (about: About) => EsdNameFor | undefined) => () => onShown((about) => (naming = of(about)))

  const openOf = (container: NonNullable<About['container']>) => container.container
  function fileItems(row: ListRow): MenuItem[] {
    // Until the click has arrived nothing is known, and then Rust says why not
    const file = panel?.file?.file === row.id ? panel.file : undefined
    const disabled = !!row.cells[3]
    const refusal = file?.deleteRefusal
    return [
      item(
        'ESD_File_Duplicate',
        askName(({ file }) => (file ? { kind: 'DuplicateFile', file: file.file } : undefined)),
        {
          disabled,
        },
      ),
      item(
        'ESD_File_Rename',
        askName(({ file }) => (file ? { kind: 'RenameFile', file: file.file } : undefined)),
        {
          disabled,
        },
      ),
      item('ESD_File_Delete', () => run(api.call('esd/file/delete', { view: view.view, file: row.id })), {
        danger: true,
        ...(refusal ? { disabled: refusal } : {}),
      }),
      '-',
    ]
  }
  function containerItems(isBinder: boolean): MenuItem[] {
    const container = panel?.container
    const kind = isBinder ? 'Binder' : 'Loose'
    const of = (kind: 'NewFile' | 'DuplicateContainer' | 'NewBinder') =>
      askName(({ container }) => (container ? { kind, container: openOf(container) } : undefined))
    const remove = () =>
      onShown(({ container }) => {
        if (!container) return undefined
        return api.startTask('esd/container/delete', { view: view.view, container: openOf(container) }).done
      })
    return [
      ...(isBinder ? [item('ESD_File_New_Esd', of('NewFile'))] : []),
      item(`ESD_File_Duplicate_${kind}`, of('DuplicateContainer')),
      ...(isBinder ? [item('ESD_File_New_Binder', of('NewBinder'))] : []),
      {
        label: t(`ESD_File_Delete_${kind}`),
        tip: container?.deleteTip,
        disabled: container?.deleteRefusal ?? false,
        danger: true,
        onselect: remove,
      },
    ]
  }

  let named = $state.raw<{ of: Named; value: string }>()
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row || row.heading) return []
    const isFile = row.depth === 2
    named = {
      of: isFile ? { kind: 'File', file: row.id } : { kind: 'Container', container: row.id },
      value: row.cells[1] ?? '',
    }
    return [
      { label: t('ESD_Alias_Menu'), tip: t('ESD_Alias_Menu_File_TT'), items: [{ fields: alias }] },
      '-',
      ...(isFile ? fileItems(row) : []),
      ...containerItems(isFile || row.open !== null),
    ]
  }

  function toggle(row: ListRow, open: boolean) {
    run(api.call('esd/view/unfold', { view: view.view, row: row.id, open }))
    if (open && !row.heading) openContainer(api, row.id)
  }
</script>

{#snippet file(row: ListRow)}
  {const [name = '', alias = '', count, problem, unsaved, note, tip] = $derived(row.cells)}
  {#if row.heading}
    <span {@attach tooltip(tip)}>{name}</span>
  {:else}
    <span class="name" {@attach tooltip(note || undefined)}>
      <VanillaMark status={row.vanilla}>{name}{unsaved}</VanillaMark>
    </span>
    {#if settings.values.EsdEditor_File_List_Display_Aliases}
      <Alias text={alias} mode={settings.values.EsdEditor_File_List_Truncate_Aliases ? 'cut' : 'full'} />
    {/if}
    {#if problem}
      <span class="problem" {@attach tooltip(problem)}><Icon name="ExclamationTriangle" /></span>
    {:else if settings.values.EsdEditor_File_List_Display_Counts}
      <span class="count">{count}</span>
    {/if}
  {/if}
{/snippet}

{#snippet alias()}{#if named}<AliasField {api} {...named} />{/if}{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('ESD_FileList_Header')}
      cog={() => fileCog(settings, jump)}
      search={panel.fileSearch}
      onsearch={(text, exact) => esd.search('Files', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton icon="Crosshairs" label={t('ESD_FileList_Jump_TT')} disabled={!jump} onclick={jump} />
    </Header>
    <Tree
      bind:this={list}
      source="esd/view-files"
      args={{ view: view.view }}
      label={t('ESD_FileList_Header')}
      row={file}
      multiple={false}
      {active}
      outdated={listOutdated(api.id, () => view.view)}
      ontoggle={toggle}
      {menu}
    >
      {#snippet empty()}
        <EmptyState title={t(panel.fileSearch.text ? 'ESD_List_No_Match' : 'ESD_FileList_No_Files')} />
      {/snippet}
    </Tree>
  </div>
{/if}

{#if naming}<NameFile {api} view={view.view} of={naming} onclose={() => (naming = undefined)} />{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name,
  .count {
    flex: none;
  }

  .count {
    color: var(--kit-muted);
  }

  .problem {
    flex: none;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
