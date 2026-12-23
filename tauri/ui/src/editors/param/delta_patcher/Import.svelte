<!-- The patches in the folder, and how one of them is put into the params. -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { callApp, platform, resource, useProject, type Event, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Button,
    Checkbox,
    confirm,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    Progress,
    Select,
    t,
    tooltip,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import type { ImportCounts, ImportMode, PatchPreview } from '../../../bindings/ed-param/delta_patcher'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import { rowHeight, settingsOf } from '../ui_shell_lists/shared'
  import Preview from './Preview.svelte'
  import RenameDialog from './RenameDialog.svelte'
  import { Worker, type Form } from './shared.svelte'

  let { form }: { form: Form } = $props()

  const api = useProject()
  const work = new Worker(api)
  onDestroy(() => work.end())

  const showAll = 'ParamEditor_DeltaPatcher_Import_Display_All_Entries'
  /** `conditional`: "Insert and Overwrite" takes every row for an added one. */
  const options = [
    { key: 'ParamEditor_DeltaPatcher_Import_Added_Rows', text: 'Checkbx_Include_Added' },
    { key: 'ParamEditor_DeltaPatcher_Import_Modified_Rows', text: 'Checkbox_Include_Modified', conditional: true },
    { key: 'ParamEditor_DeltaPatcher_Import_Deleted_Rows', text: 'Checkbox_Include_Deleted' },
    { key: 'ParamEditor_DeltaPatcher_Import_Allow_Row_Overwrite', text: 'Checkbox_Allow_Overwrite' },
    { key: 'ParamEditor_DeltaPatcher_Import_Restrict_Row_Add', text: 'Checkbox_Restrict_Addition' },
    {
      key: 'ParamEditor_DeltaPatcher_Import_Restrict_Row_Modify',
      text: 'Checkbox_Restrict_Modify',
      conditional: true,
    },
  ] as const
  type Option = typeof showAll | (typeof options)[number]['key']
  const settings = settingsOf([showAll, ...options.map((option) => option.key)])
  const set = (key: Option, on: boolean) => {
    const values: Partial<Settings> = { [key]: on }
    return callApp('settings/set', { values })
  }

  const modes: { value: ImportMode; label: string; hint: string }[] = [
    {
      value: 'Overwrite',
      label: 'PARAM_ENUM_DeltaImportMode_Insert_Overwrite',
      hint: 'PARAM_DeltaPatcher_Import_Mode_Overwrite_Hint',
    },
    {
      value: 'Conditional',
      label: 'PARAM_ENUM_DeltaImportMode_Conditional',
      hint: 'PARAM_DeltaPatcher_Import_Mode_Conditional_Hint',
    },
  ]

  const isSelection = (event: Event) =>
    event.kind === 'view-changed' &&
    event.project === api.id &&
    event.editor === 'param' &&
    event.change === 'Selection'
  const answer = resource(() => api.call('param/delta/files/panel'), {
    outdated: (event) => isSelection(event) || event.kind === 'settings-changed',
  })
  const panel = $derived(answer.value)

  let list = $state<ReturnType<typeof VirtualList>>()
  const outdated = (event: Event) => {
    if (event.kind === 'settings-changed') return 'list'
    return isSelection(event) || event.kind === 'locale-changed' ? 'rows' : undefined
  }

  /** What the last import did. */
  let done = $state<string>()
  let isRead = $state(false)
  let edited = $state.raw<ListRow>()

  /** The list as Rust has it now. */
  function update() {
    list?.refresh()
    answer.refresh()
  }

  const read = () =>
    work.attempt(async () => {
      await work.run((options) => api.startTask('param/delta/files/read', null, options))
      isRead = true
      update()
    })
  onMount(() => void read())

  /** Without a file it is for the one that is selected. */
  const preview = (file?: number) =>
    work.attempt(async () => {
      done = undefined
      // The panel can still have the one before
      file ??= (await afterSelecting(() => api.call('param/delta/files/panel'))).selected ?? undefined
      if (file === undefined) return
      const args = { file }
      await work.show((options) => api.startTask('param/delta/preview/import', args, options))
    })

  async function apply({ preview, name }: PatchPreview) {
    const args = { preview, mode: form.mode }
    const counts = await work.run((options) => api.startTask('param/delta/import', args, options))
    done = resultOf(name, counts)
  }

  const resultOf = (name: string, { params, changed, added, deleted }: ImportCounts) =>
    params
      ? t('PARAM_DeltaPatcher_Import_Result', name, params, changed, added, deleted)
      : t('PARAM_DeltaPatcher_Import_Nothing_Changed', name)

  async function rename(file: number, name: string, tag: string) {
    await api.startTask('param/delta/files/rename', { file, name, tag }).done
    update()
  }

  const remove = ({ id, cells }: ListRow) =>
    work.attempt(async () => {
      const title = t('PARAM_DeltaPatcher_ImportContext_Action_Delete')
      const text = t('PARAM_DeltaPatcher_Delete_Question', cells[1])
      if (!(await confirm({ title, text, accept: title, danger: true }))) return
      await api.startTask('param/delta/files/delete', { file: id }).done
      update()
    })

  const openFolder = () => work.attempt(async () => platform.openFolder(await api.startTask('param/delta/folder').done))

  const menu = (row: ListRow | undefined): MenuItem[] =>
    row && !row.heading
      ? [
          { label: `${t('PARAM_DeltaPatcher_Action_Import_Delta')}...`, onselect: () => void preview(row.id) },
          {
            label: `${t('PARAM_DeltaPatcher_ImportContext_Header_Edit')}...`,
            disabled: row.cells[4],
            onselect: () => void (edited = row),
          },
          '-',
          {
            label: `${t('PARAM_DeltaPatcher_ImportContext_Action_Delete')}...`,
            tip: t('PARAM_DeltaPatcher_ImportContext_Action_Delete_TT'),
            danger: true,
            onselect: () => void remove(row),
          },
        ]
      : []

  function toggle({ id }: ListRow, open: boolean) {
    form.closed = open ? form.closed.filter((other) => other !== id) : [...form.closed, id]
  }
</script>

{#snippet patch(row: ListRow)}
  <span class="kit-cut">{row.cells[0]}</span>
  {#if row.cells[3]}
    <span class="game" {@attach tooltip(t('PARAM_DeltaPatcher_Other_Game', row.cells[3]))}>{row.cells[3]}</span>
  {/if}
  {#if row.cells[4]}
    <span class="broken kit-cut" {@attach tooltip(row.cells[4])}>
      <Icon name="ExclamationTriangle" />
      {row.cells[4]}
    </span>
  {/if}
{/snippet}

<div class="import">
  <div class="top">
    <Button icon="Refresh" tip={t('PARAM_DeltaPatcher_Action_Refresh_List_TT')} onclick={() => void read()}>
      {t('PARAM_DeltaPatcher_Action_Refresh_List')}
    </Button>
    <IconButton
      icon="FolderOpen"
      label={t('PARAM_DeltaPatcher_Action_Open_Delta_Folder')}
      tip={t('PARAM_DeltaPatcher_Action_Open_Delta_Folder_TT')}
      onclick={() => void openFolder()}
    />
    <span class="all">
      <Checkbox
        checked={settings.values[showAll] ?? false}
        onchange={(on) => set(showAll, on)}
        tip={t('PARAM_DeltaPatcher_Checkbox_Display_All_TT')}
      >
        {t('PARAM_DeltaPatcher_Checkbox_Display_All')}
      </Checkbox>
    </span>
  </div>

  <div class="list">
    <VirtualList
      bind:this={list}
      source="param/delta/files"
      args={{ closed: form.closed }}
      label={t('PARAM_DeltaPatcher_Header_Entries')}
      row={patch}
      multiple={false}
      active={panel?.selected ?? undefined}
      {rowHeight}
      {outdated}
      onactivate={(row) => void preview(row.id)}
      ontoggle={toggle}
      {menu}
    >
      {#snippet empty()}
        <div class="empty">
          {#if isRead && panel?.hidden}
            <EmptyState
              title={t('PARAM_DeltaPatcher_No_Patches_Of_Game')}
              text={t('PARAM_DeltaPatcher_Hidden_Patches', panel.hidden)}
            >
              <Button onclick={() => void set(showAll, true)}>{t('PARAM_DeltaPatcher_Checkbox_Display_All')}</Button>
            </EmptyState>
          {:else if isRead}
            <EmptyState title={t('PARAM_DeltaPatcher_No_Patches')} text={t('PARAM_DeltaPatcher_No_Patches_Hint')}>
              <Button icon="FolderOpen" onclick={() => void openFolder()}>
                {t('PARAM_DeltaPatcher_Action_Open_Delta_Folder')}
              </Button>
            </EmptyState>
          {/if}
        </div>
      {/snippet}
    </VirtualList>
  </div>

  <div class="how">
    <div class="mode">
      <span {@attach tooltip(t('PARAM_DeltaPatcher_Header_Import_Mode_TT'))}>
        {t('PARAM_DeltaPatcher_Header_Import_Mode')}
      </span>
      <Select
        label={t('PARAM_DeltaPatcher_Header_Import_Mode')}
        value={form.mode}
        options={modes.map(({ value, label }) => ({ value, label: t(label) }))}
        onselect={(mode) => void (form.mode = mode as ImportMode)}
      />
    </div>
    <p class="hint">{t(modes.find((mode) => mode.value === form.mode)!.hint)}</p>
    <div class="options" role="group" aria-label={t('PARAM_DeltaPatcher_Header_Options')}>
      {#each options as option (option.key)}
        <Checkbox
          checked={settings.values[option.key] ?? false}
          onchange={(on) => set(option.key, on)}
          disabled={'conditional' in option && form.mode === 'Overwrite' && t('PARAM_DeltaPatcher_Option_Not_Used')}
          tip={t(`PARAM_DeltaPatcher_${option.text}_TT`)}
        >
          {t(`PARAM_DeltaPatcher_${option.text}`)}
        </Checkbox>
      {/each}
    </div>
    <div class="act">
      <Button
        primary
        icon="Download"
        disabled={panel?.selected == null && t('PARAM_DeltaPatcher_No_Selection')}
        tip={t('PARAM_DeltaPatcher_Action_Import_Delta_TT')}
        onclick={() => void preview()}
      >
        {t('PARAM_DeltaPatcher_Action_Import_Delta')}...
      </Button>
    </div>
    {#if work.progress && !work.shown}
      <Progress
        value={work.progress.progress}
        label={work.progress.title || t('PARAM_DeltaPatcher_Phase_Processing')}
        message={work.progress.message}
        oncancel={work.cancel}
      />
    {/if}
    {#if work.error || answer.error}<ErrorPanel error={work.error ?? answer.error} />{/if}
    {#if done}<p role="status">{done}</p>{/if}
  </div>
</div>

<Preview
  title={t('PARAM_DeltaPatcher_Import_Preview_Modal')}
  accept={t('PARAM_DeltaPatcher_Preview_Action_Import')}
  {work}
  onapply={apply}
/>
<RenameDialog file={edited} {rename} onclose={() => (edited = undefined)} />

<style>
  .import {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .all {
    margin-left: auto;
  }

  .list {
    display: flex;
    flex: 1 0 9rem;
    min-height: 9rem;
  }

  /* The rows of the list are over what it shows without any */
  .empty {
    position: relative;
    z-index: 1;
    height: 100%;
    overflow: auto;
  }

  .how {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem 0.4rem;
    border-top: 1px solid var(--kit-line);
  }

  .mode {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.5rem;
  }

  p {
    margin: 0;
  }

  .hint,
  .game {
    color: var(--kit-muted);
  }

  .options {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(12.5rem, 1fr));
    column-gap: 0.6rem;
  }

  .game {
    flex: none;
    margin-left: auto;
  }

  .broken {
    color: var(--kit-error);
  }
</style>
